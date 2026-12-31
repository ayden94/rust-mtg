use super::*;
use std::collections::HashSet;

fn invalid(reason: &'static str) -> Stop {
    Stop::InvalidState { reason }
}

// Only announcement can bind a division, and it always binds it at the
// frame root. A conditional branch cannot carry a second copy of a share.
pub(super) fn contains_division(program: &[Effect]) -> bool {
    program
        .iter()
        .any(|effect| matches!(effect, Effect::GroupDistribution { .. }) || nested_division(effect))
}

fn nested_division(effect: &Effect) -> bool {
    match effect {
        Effect::Optional { effects } => contains_division(effects),
        Effect::Choices22 { instruction } => instruction.contains_division(),
        Effect::Perform { instruction } => match instruction.as_ref() {
            mechanics::Instruction::PayBlight { effects, .. } => contains_division(effects),
            _ => false,
        },
        Effect::Random { instruction } => instruction.contains_division(),
        _ => false,
    }
}

impl Frame {
    pub(super) fn validate_division(
        &self,
        first: usize,
        amount: u64,
        shares: &[u64],
    ) -> Result<()> {
        if shares.len() > usize::from(u8::MAX)
            || self.target_group_ids.len() != self.targets.len()
            || !crate::judge_casting::entire_group(&self.target_group_ids, first, shares.len())
            || !crate::judge_casting::exact_division(amount, shares)
        {
            return Err(invalid("groupDivision"));
        }
        Ok(())
    }
}

pub(super) fn validate_face(face: &Face) -> Result<()> {
    if face.hexproof_from.iter().any(|q| {
        matches!(q, attachments::Quality::Color(c) if *c >= 5)
            || matches!(q, attachments::Quality::Subtype(s) if s.trim().is_empty())
    }) {
        return Err(invalid("hexproofQuality"));
    }
    if face.cast23.iter().any(|k| {
        matches!(
            k,
            cast23::KeywordAbility::Ripple(_) | cast23::KeywordAbility::Paradigm
        )
    }) && face.name.is_empty()
    {
        return Err(invalid("keywordNeedsName"));
    }
    counter23::validate(face)?;
    if face.spell.as_ref().is_some_and(|a| a.battle23.is_some()) {
        return Err(invalid("combatActivationOnSpell"));
    }
    if face.battle23.len() > 1024 {
        return Err(capacity());
    }
    if face.spell.as_ref().is_some_and(|a| a.active23.is_some()) {
        return Err(invalid("activatedKeywordOnSpell"));
    }
    if face.lights.as_ref().is_some_and(|lights| {
        lights.iter().any(|d| !(1..=6).contains(d))
            || lights.iter().collect::<HashSet<_>>().len() != lights.len()
    }) {
        return Err(invalid("attractionLights"));
    }
    if face
        .spell
        .as_ref()
        .is_some_and(|a| a.loyalty_debit.is_some())
    {
        return Err(invalid("spellLoyaltyAbility"));
    }
    if face.mana_lane.is_some_and(|n| n >= 6) || face.colors.iter().any(|&c| c >= 5) {
        return Err(invalid("color"));
    }
    for ability in face.spell.iter().chain(&face.abilities) {
        if ability.min_targets > ability.max_targets
            || (ability.divide.is_some() && ability.max_targets == 0)
        {
            return Err(invalid("targetBounds"));
        }
    }
    Ok(())
}

impl Game {
    fn validate_profiles(&self) -> Result<()> {
        if self.teams26.is_some() && (self.seats26.is_some() || self.range.is_some()) {
            return Err(unsupported("801.2", "sharedTeamRange"));
        }
        formats26::validate_profile(self)
    }

    pub(super) fn admit(&mut self) -> Result<()> {
        self.validate_profiles()?;
        seats26::prepare(self)?;
        self.validate_checkpoint()
    }

    pub fn validate(&self) -> Result<()> {
        self.validate_profiles()?;
        self.validate_checkpoint()
    }

    fn validate_checkpoint(&self) -> Result<()> {
        if self.players.iter().any(|p| {
            p.traits23.as_ref().is_some_and(|s| {
                s.speed > 4
                    || s.speed_trigger_turn
                        .is_some_and(|t| t == 0 || t > self.turn)
            })
        }) {
            return Err(invalid("speedHistory"));
        }
        let limit = if self.seats26.is_some() || self.teams26.is_some() {
            MAX_SEATS
        } else {
            8
        };
        if !(2..=limit).contains(&self.players.len()) || self.turn == 0 || self.next_id == 0 {
            return Err(invalid("playersOrTurn"));
        }
        if self.objects.len() > 4096
            || seats26::all_stacks(self).count() + self.waiting.len() > 1024
            || self.layers.len() > 128
            || self.replacements.len() > 128
        {
            return Err(capacity());
        }
        if self.variant == Variant::Teams && self.players.iter().any(|p| p.team.is_none()) {
            return Err(invalid("missingTeam"));
        }
        let mut pending = HashSet::new();
        for &id in &self.pending_commanders {
            if self.variant != Variant::Commander
                || !pending.insert(id)
                || !self.objects.iter().any(|o| {
                    o.id == id && o.commander && matches!(o.zone, Zone::Graveyard | Zone::Exile)
                })
            {
                return Err(invalid("pendingCommander"));
            }
        }
        self.player(self.active)?;
        self.player(self.priority)?;
        teams26::validate(self)?;
        seats26::validate(self)?;
        if let Some(anchor) = self.resume_after {
            self.player(anchor)?;
        }
        for &seat in &self.extra_turns {
            self.player(seat)?;
        }
        if self.outcome.is_none() && !self.live(self.priority) {
            return Err(invalid("departedPriority"));
        }
        let mut passed = HashSet::new();
        if self
            .passed
            .iter()
            .any(|&p| !self.live(p) || p == self.priority || !passed.insert(p))
        {
            return Err(invalid("passHistory"));
        }
        let mut expected = self.priority;
        for &seat in self.passed.iter().rev() {
            if self.next_priority(seat)? != expected {
                return Err(invalid("passHistory"));
            }
            expected = seat;
        }
        let mut objects = HashSet::new();
        let mut cards = HashSet::new();
        let mut spells = HashSet::new();
        for object in &self.objects {
            if object.id == 0
                || object.id >= self.next_id
                || !objects.insert(object.id)
                || !cards.insert(object.card)
            {
                return Err(invalid("objectIdentity"));
            }
            self.player(object.owner)?;
            links23::validate(self, object)?;
            if let Some(super::attachments::Host::Player { player }) = object.status.attached_to {
                self.player(player)?;
            }
            if let Some(seat) = object.status.protector {
                self.player(seat)?;
            }
            if let Some(ids) = &object.status.exempt_attachments {
                if ids.len() > 4096
                    || object.status.attached_to.is_none()
                    || ids.iter().any(|&id| id == 0 || id >= self.next_id)
                    || ids.iter().collect::<HashSet<_>>().len() != ids.len()
                {
                    return Err(invalid("protectionHistory"));
                }
            }
            if object.zone != Zone::Battlefield
                && (object.status.attached_to.is_some()
                    || object.status.protector.is_some()
                    || object.status.exempt_attachments.is_some())
            {
                return Err(invalid("permanentLink"));
            }
            if object.zone != Zone::Battlefield
                && (object.status.harnessed || !object.status.exerted_by.is_empty())
            {
                return Err(invalid("permanentDesignation"));
            }
            let mut exertions = HashSet::new();
            for &seat in &object.status.exerted_by {
                self.player(seat)?;
                if !exertions.insert(seat) {
                    return Err(invalid("duplicateExertion"));
                }
            }
            if object.status.spell_copy
                && (object.zone != Zone::Stack
                    || object.commander
                    || object.token
                    || object.status.face_down
                    || object.status.transformed
                    || object.status.copy.is_some())
            {
                return Err(invalid("frontSpellCopy"));
            }
            if object.status.airbent && (object.token || object.zone != Zone::Exile)
                || (!object.status.earthbent.is_empty() || !object.status.assimilated.is_empty())
                    && object.zone != Zone::Battlefield
                || object.status.earthbent.iter().any(|(source, seat)| {
                    *source >= self.next_id || usize::from(*seat) >= self.players.len()
                })
                || object
                    .status
                    .assimilated
                    .iter()
                    .any(|(source, _)| *source == 0 || *source >= self.next_id)
                || object.meld.is_some() && (object.back.is_some() || object.status.transformed)
            {
                return Err(invalid("identity22Status"));
            }
            if let Some(face) = object.meld.as_ref().and_then(|m| m.combined.as_ref()) {
                validate_face(face)?;
            }
            if let Some(mate) = &object.status.melded {
                if object.zone != Zone::Battlefield
                    || object.token
                    || object.commander && mate.commander
                    || object.status.merged.is_some()
                    || object.status.face_down
                    || mate.zone != Zone::Exile
                    || mate.owner != object.owner
                    || mate.token
                    || mate.status.merged.is_some()
                    || mate.back.is_some()
                    || mate.status.melded.is_some()
                    || mate.controller.is_some()
                    || !cards.insert(mate.card)
                    || mate.id == 0
                    || mate.id >= self.next_id
                    || !objects.insert(mate.id)
                    || !object
                        .meld
                        .as_ref()
                        .zip(mate.meld.as_ref())
                        .is_some_and(|(a, b)| {
                            a.combined.is_some() && b.combined.is_none() && a.pair == b.pair
                        })
                {
                    return Err(invalid("meldIdentity"));
                }
                validate_face(&mate.front)?;
            }
            if object.status.concealed.is_some()
                && (object.zone != Zone::Battlefield || !object.status.face_down || object.token)
            {
                return Err(invalid("concealedOrigin"));
            }
            if object.status.time > 0 && !matches!(object.zone, Zone::Battlefield | Zone::Exile)
                || object
                    .status
                    .loyalty_turn
                    .is_some_and(|n| n == 0 || n > self.turn || object.zone != Zone::Battlefield)
            {
                return Err(invalid("timeOrLoyalty"));
            }
            let conspiracy = object.front.types.contains(&Kind::Conspiracy);
            if conspiracy
                && (object.zone != Zone::Command || object.controller != Some(object.owner))
            {
                return Err(invalid("conspiracyZoneOrController"));
            }
            let controlled = conspiracy || matches!(object.zone, Zone::Battlefield | Zone::Stack);
            let history = &object.status.counter23;
            if (!controlled && !history.empty())
                || history.colors > 5
                || history
                    .entered
                    .is_some_and(|turn| turn == 0 || turn > self.turn)
            {
                return Err(invalid("keywordHistory"));
            }
            if object.controller.is_some() != controlled
                || object.controller.is_some_and(|seat| !self.live(seat))
                || (object.status.transformed && object.back.is_none())
                || (object.modal && object.back.is_none())
            {
                return Err(invalid("controllerOrFace"));
            }
            validate_face(&object.front)?;
            if let Some(link) = &object.status.exile_link {
                if object.zone != Zone::Exile || link.source == 0 || link.source >= self.next_id {
                    return Err(invalid("exileLink"));
                }
            }
            if let Some(merge) = &object.status.merged {
                objects21::validate_merge(object, merge)?;
                for component in &merge.under {
                    if !cards.insert(component.card) {
                        return Err(invalid("objectIdentity"));
                    }
                    validate_face(&component.front)?;
                }
            }
            if object.status.mutating {
                objects21::validate_spell(object)?;
            }
            if let Some(right) = &object.split {
                validate_face(right)?;
                objects21::validate_split(object, right)?;
            } else if object.status.half.is_some() {
                return Err(invalid("unexpectedHalf"));
            }
            status22::validate(self, object)?;
            origin23::validate(object, self.turn)?;
            object.status.active23.validate(self, object)?;
            if let Some(back) = &object.back {
                validate_face(back)?;
            }
            if let Some(copy) = &object.status.copy {
                validate_face(copy)?;
            }
            if object.zone == Zone::Stack {
                spells.insert(object.id);
            }
        }
        if seats26::all_stacks(self).any(|f| f.pending_target.is_some())
            || self
                .waiting
                .iter()
                .any(|f| f.pending_target.is_some() && !f.targets.is_empty())
        {
            return Err(invalid("pendingTarget"));
        }
        for outside in self.outside_cards.iter().flatten() {
            self.player(outside.owner)?;
            if outside.card == 0
                || !cards.insert(outside.card)
                || self.players.iter().any(|p| {
                    p.commander_damage.contains_key(&outside.card)
                        || p.commander_casts.contains_key(&outside.card)
                })
            {
                return Err(invalid("outsideCardIdentity"));
            }
            validate_face(&outside.front)?;
            definitions::validate(&outside.front)?;
        }
        if cards.len() > 4096 {
            return Err(capacity());
        }
        for frame in seats26::all_stacks(self).chain(&self.waiting) {
            if (frame.cast23.is_some() || frame.counter23.is_some())
                && (frame.spell
                    || frame.source == 0
                    || frame.source >= self.next_id
                    || frame.battle23.is_some())
                || frame.cast23.is_some()
                    && (frame.counter23.is_some()
                        || !frame.targets.is_empty()
                        || frame.pending_target.is_some()
                        || !frame.effects.is_empty())
            {
                return Err(invalid("keywordTriggerFrame"));
            }
            if !frame.related_components.is_empty() {
                let mut previous = frame.related.ok_or_else(|| invalid("relatedIdentity"))?;
                for &id in &frame.related_components {
                    if previous == 0 || previous >= id || id >= self.next_id {
                        return Err(invalid("relatedIdentity"));
                    }
                    previous = id;
                }
            }
            if frame.battle_trigger && frame.spell {
                return Err(invalid("battleTrigger"));
            }
            if frame.ward_key.is_some_and(|id| {
                frame.spell || id == 0 || id >= self.next_id || !objects.insert(id)
            }) {
                return Err(invalid("wardAbilityIdentity"));
            }
            if frame
                .revealed
                .iter()
                .any(|&id| id == 0 || id >= self.next_id)
            {
                return Err(invalid("revealedIdentity"));
            }
            if !frame.target_groups.is_empty() && frame.target_groups.len() != frame.targets.len() {
                return Err(invalid("targetGroups"));
            }
            if !frame.distribution.is_empty() && frame.distribution.len() != frame.targets.len() {
                return Err(invalid("distribution"));
            }
            let ids = &frame.target_group_ids;
            if !ids.is_empty()
                && (ids.len() != frame.target_groups.len()
                    || ids[0] != 0
                    || ids.windows(2).enumerate().any(|(i, pair)| {
                        if pair[0] == pair[1] {
                            frame.target_groups[i] != frame.target_groups[i + 1]
                        } else {
                            pair[0].checked_add(1) != Some(pair[1])
                        }
                    }))
            {
                return Err(invalid("targetGroupIds"));
            }
            // Older grouped snapshots lack boundaries. They may still resolve,
            // but cannot safely be reselected by guessing from target kinds.
            if frame.target_groups.is_empty() || !ids.is_empty() {
                let mut seen = HashSet::new();
                for (i, target) in frame.targets.iter().enumerate() {
                    if !seen.insert((ids.get(i).copied(), target)) {
                        return Err(invalid("duplicateGroupTarget"));
                    }
                }
            }
            let mut divided = HashSet::new();
            for effect in &frame.effects {
                if nested_division(effect) {
                    return Err(invalid("nestedGroupDivision"));
                }
                if let Effect::GroupDistribution {
                    first,
                    amount,
                    shares,
                    ..
                } = effect
                {
                    if !divided.insert(*first) {
                        return Err(invalid("duplicateGroupDivision"));
                    }
                    frame.validate_division(*first, *amount, shares)?;
                }
            }
            if let Some(seat) = frame.last_controller {
                self.player(seat)?;
            }
            if !self.live(frame.controller) {
                return Err(invalid("frameController"));
            }
        }
        for frame in seats26::all_stacks(self).filter(|f| f.spell) {
            if !spells.remove(&frame.source)
                || self.object(frame.source)?.controller != Some(frame.controller)
            {
                return Err(invalid("stackIdentity"));
            }
            if self.object(frame.source)?.status.mutating
                && (!matches!(frame.targets.as_slice(), [Target::Object(_)])
                    || frame.target_kind != TargetKind::Creature
                    || !frame.target_groups.is_empty()
                    || !frame.effects.is_empty())
            {
                return Err(invalid("mutateFrame"));
            }
        }
        if !spells.is_empty() || self.waiting.iter().any(|f| f.spell) {
            return Err(invalid("orphanSpell"));
        }
        let mut ids = HashSet::new();
        for layer in &self.layers {
            if !ids.insert(layer.id) || layer.changes.is_empty() {
                return Err(invalid("layer"));
            }
            for change in &layer.changes {
                match change {
                    Modification::Control(seat) => {
                        self.player(*seat)?;
                    }
                    Modification::Copy(face) | Modification::ReplaceText(face) => {
                        validate_face(face)?;
                    }
                    Modification::ReplaceSubtype { from, to }
                        if from.trim().is_empty() || to.trim().is_empty() =>
                    {
                        return Err(invalid("subtypeReplacement"));
                    }
                    _ => {}
                }
            }
        }
        ids.clear();
        for r in &self.replacements {
            if matches!(r.rewrite, Rewrite::DoubleDamageFrom(_)) && self.range.is_some() {
                return Err(unsupported("801.13a", "doubleDamageRange"));
            }
            if matches!(r.rewrite, Rewrite::DoubleDamageFrom(id) if id == 0 || id >= self.next_id || r.kind != Change::Damage)
            {
                return Err(invalid("damageSourceReplacement"));
            }
        }
        if self.replacements.iter().any(|r| !ids.insert(r.id)) {
            return Err(invalid("replacementIdentity"));
        }
        if self
            .replacements
            .iter()
            .any(|r| r.until_end && r.duration.is_some())
        {
            return Err(invalid("replacementDuration"));
        }
        range::validate(self)?;
        for listener in &self.delayed {
            listener.validate(self)?;
        }
        shields::validate(self)?;
        defenders::validate(self)?;
        battle23::validate(self)?;
        entry::validate(self)?;
        identity22::validate_replacements(self)?;
        formats26::validate(self, &mut objects, &mut cards)?;
        variant22::validate(self)?;
        Ok(())
    }

    pub fn waiting_for_turn_action(&self) -> bool {
        waiting(self.step, &self.combat, self.cleanup_priority)
    }
}

pub(super) fn waiting(step: Step, combat: &Combat, cleanup_priority: bool) -> bool {
    match step {
        Step::DeclareAttackers | Step::DeclareBlockers => !combat.declared,
        Step::FirstDamage | Step::CombatDamage => !combat.assigned,
        Step::Cleanup => !cleanup_priority,
        Step::Untap => true,
        Step::Upkeep
        | Step::Draw
        | Step::PrecombatMain
        | Step::BeginningCombat
        | Step::EndCombat
        | Step::PostcombatMain
        | Step::End => false,
    }
}
