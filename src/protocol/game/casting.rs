use super::*;
use std::collections::BTreeSet;

mod payments;
pub(super) use payments::retain_mill;

pub(super) fn priority(game: &Game, actor: Seat, sorcery: bool) -> Result<()> {
    if !game.live(actor) || !game.same_side(game.priority, actor) {
        return Err(illegal("117.1", "priority"));
    }
    if sorcery
        && (!game.active_player(actor)
            || !matches!(game.step, Step::PrecombatMain | Step::PostcombatMain)
            || !game.stack.is_empty())
    {
        return Err(illegal("117.1a", "timing"));
    }
    Ok(())
}

fn controlled(game: &Game, actor: Seat, id: Id) -> Result<Object> {
    layers::evaluate(game)?
        .into_iter()
        .find(|o| o.id == id && o.controller == Some(actor))
        .ok_or_else(|| illegal("602.2", "notControlled"))
}

pub(super) fn check_tap(source: &Object) -> Result<()> {
    if source.status.tapped {
        return Err(illegal("107.5", "alreadyTapped"));
    }
    if source.status.sick
        && source.front.types.contains(&Kind::Creature)
        && !source.front.keywords.contains(&Keyword::Haste)
    {
        return Err(illegal("302.6", "summoningSickness"));
    }
    Ok(())
}

fn tap(tx: &mut Tx, source: &Object) -> Result<()> {
    check_tap(source)?;
    effects::set_tapped(tx, source, true)
}

pub(super) fn mana(tx: &mut Tx, actor: Seat, source: Id) -> Result<()> {
    priority(&tx.game, actor, false)?;
    payment_mana(tx, actor, source)
}

pub(super) fn payment_mana(tx: &mut Tx, actor: Seat, source: Id) -> Result<()> {
    let permanent = controlled(&tx.game, actor, source)?;
    status22::can_activate(&permanent)?;
    if permanent
        .front
        .keywords
        .contains(&Keyword::SacrificeForColor)
    {
        if permanent.front.mana_lane.is_some() {
            return Err(unsupported("605.3a", "multipleManaAbilities"));
        }
        tap(tx, &permanent)?;
        zones::sacrifice(tx, source)?;
        let lane = tx.choose(actor, "111.10a", (0..5).map(|i| json!(i)).collect())?;
        let pool = &mut tx.game.player_mut(actor)?.mana;
        pool[lane] =
            crate::judge_keywords::colored_credit(lane, pool[lane]).ok_or_else(capacity)?;
        tx.emit(
            &["111.10a", "701.21a", "605.3b"],
            "manaAbility",
            json!({"actor":actor,"source":source,"lane":lane}),
        );
        // Only independent tap-only activations can be retained by ID.
        return Ok(());
    }
    let lane = permanent
        .front
        .mana_lane
        .filter(|&i| i < 6)
        .ok_or_else(|| illegal("605.1a", "noManaAbility"))?;
    tap(tx, &permanent)?;
    let amount = &mut tx.game.player_mut(actor)?.mana[usize::from(lane)];
    *amount = amount.checked_add(1).ok_or_else(capacity)?;
    tx.emit(
        &["605.3b"],
        "manaAbility",
        json!({"actor":actor,"source":source,"lane":lane}),
    );
    tx.mana_log.push(source);
    Ok(())
}

fn frame(
    tx: &mut Tx,
    actor: Seat,
    source: Id,
    origin: &Object,
    spell_tax: Option<u64>,
    a: &Ability,
    p: &Proposal,
) -> Result<(Frame, Vec<Cost>)> {
    let spell = spell_tax.is_some();
    let mut frame = Frame {
        counter23: None,
        battle23: None,
        pending_target: None,
        cast23: None,
        battle_trigger: false,
        resources: Vec::new(),
        announced_x: a.variable.then_some(p.x),
        ward_key: None,
        revealed: Vec::new(),
        transform_epoch: (!spell).then_some(origin.status.transforms),
        condition: None,
        resolved_targets: None,
        source,
        controller: actor,
        spell,
        effects: Vec::new(),
        target_groups: Vec::new(),
        target_group_ids: Vec::new(),
        targets: p.targets.clone(),
        target_kind: a.target_kind,
        distribution: p.distribution.clone(),
        related: None,
        related_components: Vec::new(),
        last_known: Some(Box::new(if spell {
            definitions::inspect(&tx.game, source)?
        } else {
            origin.front.clone()
        })),
        last_controller: Some(actor),
        last_monstrous_x: origin.status.monstrous_count,
    };
    let announcement = modes::announce(tx, &frame, origin.zone, spell_tax.unwrap_or(0), a, p)?;
    frame.effects = announcement.effects;
    frame.target_groups = announcement.kinds;
    frame.target_group_ids = announcement.group_ids;
    let n = p.targets.len();
    match a.divide {
        Some(amount) if p.distribution.len() == n => {
            for _ in &p.distribution {
                tx.spend()?;
            }
            if !crate::judge_casting::exact_division(amount, &p.distribution) {
                return Err(illegal("601.2d", "division"));
            }
        }
        None if p.distribution.is_empty() => {}
        _ => return Err(illegal("601.2d", "division")),
    }
    for effect in &frame.effects {
        if let Effect::Identity22 { instruction } = effect {
            instruction.targeting(&frame)?;
        }
        if let Effect::Perform { instruction } = effect {
            if let mechanics::Instruction::Support { count } = instruction.as_ref() {
                mechanics::validate_support(&frame, *count)?;
            }
        }
    }
    for (i, target) in frame.targets.iter().enumerate() {
        tx.spend()?;
        if (a.selection.is_none() && frame.targets[..i].contains(target))
            || (spell && *target == Target::Object(source))
            || effects::subject(&tx.game, &frame, &Subject::Target(i))?.is_none()
        {
            return Err(illegal("601.2c", "illegalTarget"));
        }
    }
    Ok((frame, announcement.costs))
}

pub(super) fn add_cost(sum: &mut Cost, other: &Cost) -> Result<()> {
    if (sum.tap && other.tap) || (sum.sacrifice && other.sacrifice) {
        return Err(illegal("118.10", "sourceUsedTwice"));
    }
    sum.tap |= other.tap;
    sum.sacrifice |= other.sacrifice;
    sum.special.extend_from_slice(&other.special);
    sum.discard = sum
        .discard
        .checked_add(other.discard)
        .ok_or_else(capacity)?;
    sum.life = sum.life.checked_add(other.life).ok_or_else(capacity)?;
    sum.generic = sum
        .generic
        .checked_add(other.generic)
        .ok_or_else(capacity)?;
    for (lane, additional) in sum.required.iter_mut().zip(other.required) {
        *lane = lane.checked_add(additional).ok_or_else(capacity)?;
    }
    Ok(())
}

pub(super) fn price(
    tx: &mut Tx,
    a: &Ability,
    p: &Proposal,
    tax: u64,
    mode_costs: &[Cost],
) -> Result<Cost> {
    let mut cost = match p.alternative {
        Some(i) => a
            .alternatives
            .get(i)
            .ok_or_else(|| illegal("601.2b", "alternative"))?,
        None => a.cost.as_ref().ok_or_else(|| illegal("118.6", "noCost"))?,
    }
    .clone();
    if p.x != 0 && !a.variable {
        return Err(illegal("601.2b", "unexpectedX"));
    }
    for extra in a.mandatory.iter().chain(mode_costs) {
        tx.spend()?;
        add_cost(&mut cost, extra)?;
    }
    let mut selected = BTreeSet::new();
    for &i in &p.additional {
        tx.spend()?;
        if !selected.insert(i) {
            return Err(illegal("601.2b", "duplicateAdditional"));
        }
        add_cost(
            &mut cost,
            a.additional
                .get(i)
                .ok_or_else(|| illegal("601.2b", "additional"))?,
        )?;
    }
    resource22::include_mana(&mut cost)?;
    let reduction = price23::offering(&mut cost, a)?;
    cost.generic = crate::judge_casting::generic(crate::judge_casting::Price {
        base: cost.generic,
        variable: p.x,
        increase: a.increase,
        command_tax: tax,
        reduction,
        minimum: a.minimum,
        required: cost.required,
    })
    .ok_or_else(capacity)?;
    Ok(cost)
}

fn lock(tx: &mut Tx, a: &Ability, p: &Proposal, tax: u64, mode_costs: &[Cost]) -> Result<Cost> {
    let cost = price(tx, a, p, tax, mode_costs)?;
    tx.emit(&["601.2b", "601.2f"], "costLocked", json!({"cost": cost}));
    Ok(cost)
}

pub(super) struct Payer<'a> {
    pub actor: Seat,
    pub source: Id,
    pub face: Option<&'a Face>,
    pub turn_up: Option<faces::Route>,
}

impl<'a> From<&'a Frame> for Payer<'a> {
    fn from(frame: &'a Frame) -> Self {
        Self {
            actor: frame.controller,
            source: frame.source,
            face: frame.last_known.as_deref(),
            turn_up: None,
        }
    }
}

pub(super) fn pay(tx: &mut Tx, payer: Payer<'_>, cost: &Cost, p: &Proposal) -> Result<Mana> {
    let actor = payer.actor;
    let plan = payments::plan(tx, cost, p)?;
    if let Some(route) = payer.turn_up {
        let sacrifices: Vec<_> = plan
            .iter()
            .filter_map(|part| match part {
                payments::Component::Sacrifice => Some(payer.source),
                payments::Component::Selected(index, id)
                    if matches!(cost.special[*index], SpecialCost::Sacrifice { .. }) =>
                {
                    Some(*id)
                }
                _ => None,
            })
            .collect();
        if !crate::judge_turnup21::preserves_source(payer.source, &sacrifices) {
            return Err(match route {
                faces::Route::Disguise => illegal("702.168d", "sacrificedDisguiseSource"),
                _ => illegal("702.37e", "sacrificedMorphSource"),
            });
        }
    }
    if !p.mana_sources.is_empty() && cost.generic == 0 && cost.required == [0; 6] {
        return Err(illegal("601.2g", "noManaPayment"));
    }
    let mut activated = BTreeSet::new();
    let accepted = price23::assist(tx, actor, (cost, p))?;
    for &id in &p.mana_sources {
        tx.spend()?;
        if !activated.insert(id) {
            return Err(illegal("601.2g", "duplicateManaSource"));
        }
        payment_mana(tx, actor, id)?;
    }
    if p.discard.len() != usize::from(cost.discard) {
        return Err(illegal("601.2h", "discardCount"));
    }
    let (balance, mut spent) = price23::settle_cost(tx, &payer, (cost, p, accepted))?;
    let cost = balance.as_ref().unwrap_or(cost);
    // A Waterbend component and the common mana debit can occur in
    // either order. Observe payment only once both have succeeded.
    let mut debited = false;
    let mut pending = 0usize;
    for component in plan {
        payments::apply(tx, &payer, cost, p, component)?;
        match component {
            payments::Component::Mana => debited = true,
            payments::Component::Resource(i, _)
                if matches!(
                    &cost.special[i], SpecialCost::Resource22 { instruction }
                        if matches!(instruction.as_ref(), resource22::Payment::Waterbend { .. })
                ) =>
            {
                pending += 1
            }
            _ => {}
        }
        if debited {
            for _ in 0..pending {
                resource22::signal(tx, actor)?;
            }
            pending = 0;
        }
    }
    tx.emit(
        &["601.2h"],
        "costPaid",
        json!({"actor":actor,"mana":p.payment}),
    );
    for (lane, paid) in spent.iter_mut().zip(p.payment) {
        *lane = lane.checked_add(paid).ok_or_else(capacity)?;
    }
    Ok(spent)
}

fn move_card(tx: &mut Tx, id: Id, zone: Zone, player: Seat) -> Result<Id> {
    zones::relocate(
        tx,
        Movement {
            id,
            zone,
            player,
            bottom: false,
        },
    )
}

pub(super) fn cast(tx: &mut Tx, actor: Seat, id: Id, proposal: Proposal) -> Result<()> {
    cast_in_window(tx, actor, id, proposal, Window::Priority)
}

#[derive(Clone, Copy)]
pub(super) enum Window {
    Origin23(origin23::Instruction),
    Priority,
    Discover(u64),
    Instruction(priority::Instruction),
}

pub(super) fn cast_in_window(
    tx: &mut Tx,
    actor: Seat,
    id: Id,
    mut proposal: Proposal,
    window: Window,
) -> Result<()> {
    let mut card = tx.game.object(id)?.clone();
    if cast23::split_second(&tx.game)? {
        return if matches!(window, Window::Instruction(_)) {
            Ok(())
        } else {
            Err(illegal("702.61a", "splitSecond"))
        };
    }
    let free = match window {
        Window::Priority | Window::Origin23(_) => false,
        Window::Discover(_) => true,
        Window::Instruction(order) => order.free,
    };
    if !crate::judge_stage22::compatible_costs(
        proposal.alternative.is_some(),
        free,
        proposal.airbend,
        proposal.mutate,
    ) {
        return Err(illegal("118.9a", "multipleAlternativeCosts"));
    }
    let origin = origin23::announce(tx, &mut card, (actor, &proposal, window))?;
    let alternative =
        free || origin.alternative || proposal.alternative.is_some() || proposal.airbend;
    let beam = matches!(proposal.active23, Some(active23::Choice::Beam(_)));
    if (beam || proposal.battle23.is_some()) && origin.alternative {
        return Err(illegal("118.9a", "multipleAlternativeCosts"));
    }
    let alternative = alternative || beam || proposal.battle23.is_some();
    if proposal.back_face {
        card.front = card
            .back
            .as_ref()
            .filter(|_| card.modal)
            .ok_or_else(|| illegal("712.8b", "notModalBack"))?
            .clone();
    }
    let command =
        card.zone == Zone::Command && card.commander && tx.game.variant == Variant::Commander;
    let bestow = if proposal.bestow {
        if proposal.mutate || alternative {
            return Err(illegal("118.9a", "multipleAlternativeCosts"));
        }
        let mut costs = card.front.links23.iter().filter_map(|p| {
            if let links23::Profile::Bestow { cost } = p {
                Some(cost.clone())
            } else {
                None
            }
        });
        let cost = costs
            .next()
            .ok_or_else(|| illegal("702.103a", "noBestow"))?;
        if costs.next().is_some() {
            return Err(unsupported("702.103a", "multipleBestowCosts"));
        }
        links23::bestow_face(&mut card.front);
        Some(cost)
    } else {
        None
    };
    let flash = match modes::casting_window(
        tx,
        actor,
        &card,
        &proposal,
        command || origin.access,
        window,
    ) {
        Err(Stop::Illegal {
            reason: "cannotCast",
            ..
        }) if matches!(window, Window::Instruction(_)) => return Ok(()),
        decision => decision?,
    };
    if card.front.types.contains(&Kind::Land) {
        return Err(illegal("305.9", "landSpell"));
    }
    if card.front.types.contains(&Kind::Conspiracy) {
        return Err(illegal("315.3", "conspiracyNotCast"));
    }
    let mut a = card.front.spell.as_ref().cloned().unwrap_or_default();
    let teamwork = if proposal.teamwork.is_some() {
        let p = card
            .front
            .traits23
            .as_ref()
            .filter(|p| p.teamwork.is_some())
            .ok_or_else(|| illegal("702.194a", "missingTeamwork"))?;
        a.effects.extend_from_slice(&p.teamwork_effects);
        if let Some(target) = p.teamwork_target {
            if a.max_targets != 0 || a.selection.is_some() {
                return Err(unsupported("702.194c", "mixedTeamworkTargetGroups"));
            }
            a.min_targets = 1;
            a.max_targets = 1;
            a.target_kind = target;
        }
        p.teamwork
    } else {
        None
    };
    if a.cost.is_none() {
        a.cost = card.front.mana_cost.as_ref().map(|cost| Cost {
            required: cost.required,
            generic: cost.generic,
            ..Cost::default()
        });
    }
    let beamed = active23::beam(&card, &proposal, &mut a)?;
    if proposal.airbend {
        if a.selection.is_some() {
            return Err(unsupported("601.2b", "airbendConditionalCosts"));
        }
        a.cost = Some(Cost {
            generic: 2,
            ..Cost::default()
        });
    }
    if a.selection.is_some() && proposal.alternative.is_some() && a.variable && proposal.x != 0 {
        return Err(illegal("107.3b", "alternativeWithoutX"));
    }
    if proposal.mutate {
        a = objects21::mutation(&card, a, &proposal)?;
    }
    if let Some(cost) = bestow {
        if a.selection.is_some() || a.max_targets != 0 || !a.modes.is_empty() {
            return Err(unsupported("702.103b", "bestowCompoundTargets"));
        }
        a.cost = Some(cost);
        a.target_kind = TargetKind::Creature;
        a.min_targets = 1;
        a.max_targets = 1;
    }
    let mut plan = price23::Plan::default();
    if proposal.battle23.is_some() {
        if !matches!(window, Window::Priority)
            || proposal.alternative.is_some()
            || proposal.airbend
            || proposal.mutate
        {
            return Err(illegal("118.9a", "sneakAlternative"));
        }
        a.cost = Some(battle23::sneak(&tx.game, &card, actor)?);
    }
    let instant = flash
        || price23::offers_flash(&a, &proposal)
        || proposal.battle23.is_some()
        || card.front.types.contains(&Kind::Instant)
        || card.front.keywords.contains(&Keyword::Flash);
    match window {
        Window::Origin23(_) => {
            if a.sorcery_only {
                return Err(illegal("608.2g", "sorceryRestriction"));
            }
        }
        Window::Priority => priority(&tx.game, actor, !instant || a.sorcery_only)?,
        Window::Discover(_) => {
            if card.zone != Zone::Exile || card.owner != actor || proposal.x != 0 || a.sorcery_only
            {
                return Err(illegal("701.57a", "discoverCastWindow"));
            }
        }
        Window::Instruction(order) => {
            if a.sorcery_only {
                return Ok(());
            }
            if order.optional
                && tx.choose(actor, "608.2d", vec![json!("decline"), json!({"cast":id})])? == 0
            {
                return Ok(());
            }
            if free && proposal.x != 0 {
                return Err(illegal("107.3b", "alternativeWithoutX"));
            }
            tx.emit(
                &["701.18b", "608.2g"],
                "play",
                json!({"card":id,"land":false}),
            );
        }
    }
    if free {
        a.cost = Some(Cost::default());
    }
    let player = tx.game.player(actor)?;
    let count = player.commander_casts.get(&card.card).copied().unwrap_or(0);
    let tax = if command {
        count.checked_mul(2).ok_or_else(capacity)?
    } else {
        0
    };
    let source = move_card(tx, id, Zone::Stack, actor)?;
    tx.game.object_mut(source)?.status.active23.beamed = beamed;
    tx.game.object_mut(source)?.status.mutating = proposal.mutate;
    tx.game.object_mut(source)?.status.bestowed = proposal.bestow;
    if proposal.bestow {
        tx.emit(
            &["702.103a", "702.103b"],
            "castBestowed",
            json!({"source":source}),
        );
    }
    if let Some(half) = proposal.half {
        tx.game.object_mut(source)?.status.half = Some(half);
        tx.emit(
            &["709.3", "709.3a", "709.3b"],
            "splitCast",
            json!({"source":source,"half":half}),
        );
    }
    tx.game.object_mut(source)?.status.transformed = proposal.back_face;
    origin.install(tx.game.object_mut(source)?);
    if let Window::Discover(limit) = window {
        let face = definitions::inspect(&tx.game, source)?;
        if !crate::judge_hidden22::discover_hit(
            face.types.contains(&Kind::Land),
            face.mana_value,
            limit,
        ) {
            return Err(illegal("701.57a", "resultingSpellValue"));
        }
    }
    plan.announce(
        tx,
        (actor, source, alternative || proposal.bestow),
        (&mut a, &proposal),
    )?;
    let extra = plan.split_targets(&mut proposal)?;
    let (mut f, mut costs) = frame(tx, actor, source, &card, Some(tax), &a, &proposal)?;
    cast23::costs(tx, &f, &proposal, &mut costs)?;
    plan.bind(tx, &mut f, extra)?;
    if proposal.mutate && objects21::host(&tx.game, &f)?.is_none() {
        return Err(illegal("702.140a", "mutateTarget"));
    }
    attachments::aura_cast(&tx.game, &card.front, &f)?;
    hidden22::ward_targets(tx, &mut f, &[])?;
    tx.game.stack.insert(0, f.clone());
    let cost = lock(tx, &a, &proposal, tax, &costs)?;
    let spent = pay(tx, (&f).into(), &cost, &proposal)?;
    if let (Some(ids), Some(n)) = (&proposal.teamwork, teamwork) {
        traits23::pay_teamwork(tx, actor, ids, n)?;
    }
    if tx.game.active_player(actor) {
        let cycle = tx.game.traits23.get_or_insert_with(Default::default);
        if tx.game.teams26.is_some() {
            // CR 502.2a counts the most casts by any one member, not their sum.
            let count = cycle.member_spells.entry(actor).or_default();
            *count = count.checked_add(1).ok_or_else(capacity)?;
            cycle.active_spells = cycle.active_spells.max(*count);
        } else {
            cycle.active_spells = cycle.active_spells.checked_add(1).ok_or_else(capacity)?;
        }
    }
    counter23::cast(tx, &f, (&spent, proposal.alternative))?;
    tx.game
        .player_mut(actor)?
        .price23
        .get_or_insert_default()
        .cast = true;
    if let Some(id) = proposal.battle23 {
        battle23::return_cost(tx, &f, id)?;
    }
    if command {
        tx.game
            .player_mut(actor)?
            .commander_casts
            .insert(card.card, count.checked_add(1).ok_or_else(capacity)?);
    }
    tx.emit(
        &["601.2i"],
        "cast",
        json!({"actor":actor,"source":source,"tax":tax}),
    );
    let field = layers::evaluate(&tx.game)?;
    cast23::cast(tx, &f, &proposal, &field)?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event: Signal::Cast,
            actor,
            object: Some(source),
            related: Some(source),
        },
    )
}

pub(super) fn activate(
    tx: &mut Tx,
    actor: Seat,
    source: Id,
    index: usize,
    proposal: Proposal,
) -> Result<()> {
    if proposal.teamwork.is_some() {
        return Err(illegal("702.194a", "notCasting"));
    }
    if proposal.bestow {
        return Err(illegal("702.103a", "notCasting"));
    }
    if cast23::split_second(&tx.game)? {
        return Err(illegal("702.61a", "splitSecond"));
    }
    if !proposal.cast23.is_empty() {
        return Err(illegal("601.2b", "notCasting"));
    }
    if proposal.price23.is_some() {
        return Err(illegal("601.2b", "spellChoicesOnActivation"));
    }
    if proposal.origin23.is_some() {
        return Err(illegal("602.2", "notCasting"));
    }
    if proposal.mutate {
        return Err(illegal("702.140a", "notCasting"));
    }
    if proposal.half.is_some() {
        return Err(illegal("709.3", "notCasting"));
    }
    if proposal.airbend {
        return Err(illegal("701.65a", "notCasting"));
    }
    if proposal.back_face {
        return Err(illegal("712.8b", "backFaceNotCast"));
    }
    let origin = match tx.game.objects.iter().find(|o| o.id == source) {
        Some(o) if o.split.is_some() && o.owner == actor && o.controller.is_none() => {
            let mut origin = o.clone();
            origin.front = objects21::printed(o)?.into_owned();
            origin
        }
        Some(o)
            if o.controller.is_none()
                && o.owner == actor
                && o.front.abilities.get(index).is_some_and(|a| {
                    a.selection.is_some() || a.battle23.is_some() || a.active23.is_some()
                }) =>
        {
            o.clone()
        }
        _ => controlled(&tx.game, actor, source)?,
    };
    status22::can_activate(&origin)?;
    let a = origin
        .front
        .abilities
        .get(index)
        .ok_or_else(|| illegal("602.2a", "missingAbility"))?;
    let compiled;
    let a = if let Some(profile) = &a.active23 {
        if a.battle23.is_some() || proposal.battle23.is_some() {
            return Err(illegal("602.2a", "mixedKeywordActivation"));
        }
        compiled = profile.announce(
            tx,
            active23::Activation {
                actor,
                origin: &origin,
                index,
                proposal: &proposal,
            },
        )?;
        &compiled
    } else {
        if proposal.active23.is_some() {
            return Err(illegal("602.2a", "unexpectedKeywordChoice"));
        }
        a
    };
    let equip = matches!(a.effects.as_slice(), [Effect::Equip { .. }]);
    if equip
        && (!attachments::equipment(&origin.front)
            || a.target_kind != TargetKind::Creature
            || a.min_targets != 1
            || a.max_targets != 1
            || a.selection.is_some()
            || !a.modes.is_empty())
    {
        return Err(unsupported("702.6a", "equipProfile"));
    }
    priority(
        &tx.game,
        actor,
        a.sorcery_only || equip || a.loyalty_debit.is_some(),
    )?;
    if a.active23.is_none() {
        battle23::activate(tx, &origin, (index, a, &proposal))?;
    }
    let (mut f, costs) = frame(tx, actor, source, &origin, None, a, &proposal)?;
    hidden22::ward_targets(tx, &mut f, &[])?;
    tx.game.stack.insert(0, f.clone());
    if matches!(origin.zone, Zone::Hand | Zone::Library) {
        choices22::disclose(tx, actor, source, None)?;
        tx.game.stack[0].revealed.push(source);
    }
    let mut cost = price(tx, a, &proposal, 0, &costs)?;
    traits23::power_price(tx, &origin, index, &mut cost)?;
    if origin
        .front
        .traits23
        .as_ref()
        .is_some_and(|p| p.power_up.contains(&index))
    {
        let fixed = cost.required.iter().map(|n| u128::from(*n)).sum::<u128>();
        let floor =
            u64::try_from(u128::from(a.minimum).saturating_sub(fixed)).map_err(|_| capacity())?;
        cost.generic = cost.generic.max(floor);
    }
    tx.emit(&["601.2b", "601.2f"], "costLocked", json!({"cost":cost}));
    if let Some(debit) = a.loyalty_debit {
        if origin.zone != Zone::Battlefield {
            return Err(illegal("606.3", "loyaltyPermanent"));
        }
        let turn = tx.game.turn;
        let status = &mut tx.game.object_mut(source)?.status;
        let used = status.loyalty_turn == Some(turn);
        status.loyalty = crate::judge_choices22::pay_loyalty(status.loyalty, debit, used)
            .ok_or_else(|| {
                if used {
                    illegal("606.3", "loyaltyAlreadyActivated")
                } else {
                    illegal("606.6", "insufficientLoyalty")
                }
            })?;
        status.loyalty_turn = Some(turn);
    }
    pay(tx, (&f).into(), &cost, &proposal)?;
    if let Some(id) = proposal.battle23 {
        battle23::return_cost(tx, &f, id)?;
    }
    if matches!(a.battle23, Some(battle23::Activation::Boast)) {
        tx.emit(
            &["702.142a", "702.142b"],
            "boasted",
            json!({"source":source,"ability":index}),
        );
        mechanics::completed(tx, Signal::Boasted, actor, Some(source))?;
    }
    tx.emit(
        &["602.2b"],
        "activate",
        json!({"actor":actor,"source":source,"ability":index}),
    );
    Ok(())
}

pub(super) fn check_targets(game: &Game, f: &Frame) -> Result<bool> {
    for i in 0..f.targets.len() {
        if effects::subject(game, f, &Subject::Target(i))?.is_some() {
            return Ok(true);
        }
    }
    Ok(f.targets.is_empty())
}

pub(super) fn resolve_top(tx: &mut Tx) -> Result<()> {
    let mut f = tx
        .game
        .stack
        .first()
        .cloned()
        .ok_or_else(|| illegal("608.1", "emptyStack"))?;
    for _ in &f.targets {
        tx.spend()?;
    }
    if f.spell {
        // A characteristic-defining ability can change while on the stack.
        // Resolve targets and damage from the same current spell snapshot.
        f.last_known = Some(Box::new(definitions::inspect(&tx.game, f.source)?));
    }
    let mut resolves = check_targets(&tx.game, &f)?;
    if !resolves && f.spell && tx.game.object(f.source)?.status.bestowed {
        tx.game.object_mut(f.source)?.status.bestowed = false;
        f.targets.clear();
        f.last_known = Some(Box::new(definitions::inspect(&tx.game, f.source)?));
        resolves = true;
        tx.emit(&["702.103e"], "ceasedBestow", json!({"source":f.source}));
    }
    tx.game.stack.remove(0);
    if f.spell && tx.game.object(f.source)?.status.mutating {
        return objects21::resolve(tx, &f, resolves);
    }
    if f.spell && tx.game.object(f.source)?.status.face_down {
        if !f.targets.is_empty() || !f.effects.is_empty() {
            return Err(unsupported("708.4", "nonMorphFaceDownSpell"));
        }
        return faces::resolve(tx, f.source, f.controller);
    }
    if resolves {
        if f.spell
            && f.last_known.as_ref().is_some_and(|face| {
                face.traits23.as_ref().is_some_and(|p| p.ascend)
                    && (face.types.contains(&Kind::Instant) || face.types.contains(&Kind::Sorcery))
            })
        {
            let count = layers::evaluate(&tx.game)?
                .iter()
                .filter(|o| o.controller == Some(f.controller))
                .count();
            traits23::ascend(tx, f.controller, count)?;
        }
        let mark = tx.disclosures.len();
        tx.disclosures
            .extend(f.revealed.iter().map(|&id| (id, None)));
        effects::resolve(tx, &f)?;
        if f.spell {
            cast23::resolved(tx, &f)?;
        }
        tx.disclosures.truncate(mark);
    }
    if f.spell {
        // An instruction on the resolving spell can move that spell itself.
        if let Some(card) = tx
            .game
            .objects
            .iter()
            .find(|o| o.id == f.source && o.zone == Zone::Stack)
        {
            let bestowed = card.status.bestowed;
            let face = card.stack_face();
            let permanent =
                !face.types.contains(&Kind::Instant) && !face.types.contains(&Kind::Sorcery);
            let (zone, player) = if (resolves || bestowed) && permanent {
                (Zone::Battlefield, f.controller)
            } else {
                (Zone::Graveyard, card.owner)
            };
            if zone == Zone::Battlefield && (face.enchant.is_some() || bestowed && resolves) {
                let [target] = f.targets.as_slice() else {
                    return Err(unsupported("608.3c", "auraTarget"));
                };
                tx.aura_target = Some(target.into());
            }
            if let (Zone::Battlefield, Some(battle23::Pending::Sneak(defender))) =
                (zone, &f.battle23)
            {
                battle23::enter(tx, &f, defender)?;
            } else {
                origin23::finish(tx, &f, (zone, player, resolves))?;
            }
        }
    }
    tx.emit(
        if resolves { &["608.1"] } else { &["608.2b"] },
        "resolveStack",
        json!({"source":f.source,"resolved":resolves}),
    );
    Ok(())
}
