use super::*;
use std::collections::BTreeSet;

mod payments;
pub(super) use payments::retain_mill;

fn priority(game: &Game, actor: Seat, sorcery: bool) -> Result<()> {
    if !game.live(actor) || game.priority != actor {
        return Err(illegal("117.1", "priority"));
    }
    if sorcery
        && (game.active != actor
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
    let permanent = controlled(&tx.game, actor, source)?;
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
        pending_target: None,
        battle_trigger: false,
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

fn add_cost(sum: &mut Cost, other: &Cost) -> Result<()> {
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
    cost.generic = crate::judge_casting::generic(crate::judge_casting::Price {
        base: cost.generic,
        variable: p.x,
        increase: a.increase,
        command_tax: tax,
        reduction: a.reduction,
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
    pub must_remain: bool,
}

impl<'a> From<&'a Frame> for Payer<'a> {
    fn from(frame: &'a Frame) -> Self {
        Self {
            actor: frame.controller,
            source: frame.source,
            face: frame.last_known.as_deref(),
            must_remain: false,
        }
    }
}

pub(super) fn pay(tx: &mut Tx, payer: Payer<'_>, cost: &Cost, p: &Proposal) -> Result<()> {
    let actor = payer.actor;
    let plan = payments::plan(tx, cost, p)?;
    if payer.must_remain {
        let sacrifices: Vec<_> = plan
            .iter()
            .filter_map(|part| match part {
                payments::Component::Sacrifice => Some(payer.source),
                payments::Component::Selected(SpecialCost::Sacrifice { .. }, id) => Some(*id),
                _ => None,
            })
            .collect();
        if !crate::judge_turnup21::preserves_source(payer.source, &sacrifices) {
            return Err(illegal("702.37e", "sacrificedMorphSource"));
        }
    }
    if !p.mana_sources.is_empty() && cost.generic == 0 && cost.required == [0; 6] {
        return Err(illegal("601.2g", "noManaPayment"));
    }
    let mut activated = BTreeSet::new();
    for &id in &p.mana_sources {
        tx.spend()?;
        if !activated.insert(id) {
            return Err(illegal("601.2g", "duplicateManaSource"));
        }
        mana(tx, actor, id)?;
    }
    if p.discard.len() != usize::from(cost.discard) {
        return Err(illegal("601.2h", "discardCount"));
    }
    for component in plan {
        payments::apply(tx, &payer, cost, p, component)?;
    }
    tx.emit(
        &["601.2h"],
        "costPaid",
        json!({"actor":actor,"mana":p.payment}),
    );
    Ok(())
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
    let mut card = tx.game.object(id)?.clone();
    objects21::select(&mut card, proposal.half)?;
    let command =
        card.zone == Zone::Command && card.commander && tx.game.variant == Variant::Commander;
    let flash = modes::casting_window(tx, actor, &card, &proposal, command)?;
    let player = tx.game.player(actor)?;
    if card.front.types.contains(&Kind::Land) {
        return Err(illegal("305.9", "landSpell"));
    }
    let a = card.front.spell.as_ref().cloned().unwrap_or_default();
    if a.selection.is_some() && proposal.alternative.is_some() && a.variable && proposal.x != 0 {
        return Err(illegal("107.3b", "alternativeWithoutX"));
    }
    let a = if proposal.mutate {
        objects21::mutation(&card, a, &proposal)?
    } else {
        a
    };
    let instant = flash
        || card.front.types.contains(&Kind::Instant)
        || card.front.keywords.contains(&Keyword::Flash);
    priority(&tx.game, actor, !instant || a.sorcery_only)?;
    let count = player.commander_casts.get(&card.card).copied().unwrap_or(0);
    let tax = if command {
        count.checked_mul(2).ok_or_else(capacity)?
    } else {
        0
    };
    let source = move_card(tx, id, Zone::Stack, actor)?;
    tx.game.object_mut(source)?.status.mutating = proposal.mutate;
    if let Some(half) = proposal.half {
        tx.game.object_mut(source)?.status.half = Some(half);
        tx.emit(
            &["709.3", "709.3a", "709.3b"],
            "splitCast",
            json!({"source":source,"half":half}),
        );
    }
    let (f, costs) = frame(tx, actor, source, &card, Some(tax), &a, &proposal)?;
    if proposal.mutate && objects21::host(&tx.game, &f)?.is_none() {
        return Err(illegal("702.140a", "mutateTarget"));
    }
    attachments::aura_cast(&tx.game, &card.front, &f)?;
    tx.game.stack.insert(0, f.clone());
    let cost = lock(tx, &a, &proposal, tax, &costs)?;
    pay(tx, (&f).into(), &cost, &proposal)?;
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
    if proposal.mutate {
        return Err(illegal("702.140a", "notCasting"));
    }
    if proposal.half.is_some() {
        return Err(illegal("709.3", "notCasting"));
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
                && o.front
                    .abilities
                    .get(index)
                    .is_some_and(|a| a.selection.is_some()) =>
        {
            o.clone()
        }
        _ => controlled(&tx.game, actor, source)?,
    };
    let a = origin
        .front
        .abilities
        .get(index)
        .ok_or_else(|| illegal("602.2a", "missingAbility"))?;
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
    priority(&tx.game, actor, a.sorcery_only || equip)?;
    modes::activation_zone(tx, &origin, a)?;
    let (f, costs) = frame(tx, actor, source, &origin, None, a, &proposal)?;
    tx.game.stack.insert(0, f.clone());
    let cost = lock(tx, a, &proposal, 0, &costs)?;
    pay(tx, (&f).into(), &cost, &proposal)?;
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
    let resolves = check_targets(&tx.game, &f)?;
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
        effects::resolve(tx, &f)?;
    }
    if f.spell {
        // An instruction on the resolving spell can move that spell itself.
        if let Some(card) = tx
            .game
            .objects
            .iter()
            .find(|o| o.id == f.source && o.zone == Zone::Stack)
        {
            let permanent = !card.front.types.contains(&Kind::Instant)
                && !card.front.types.contains(&Kind::Sorcery);
            let (zone, player) = if resolves && permanent {
                (Zone::Battlefield, f.controller)
            } else {
                (Zone::Graveyard, card.owner)
            };
            if zone == Zone::Battlefield && card.front.enchant.is_some() {
                let [target] = f.targets.as_slice() else {
                    return Err(unsupported("608.3c", "auraTarget"));
                };
                tx.aura_target = Some(target.into());
            }
            move_card(tx, f.source, zone, player)?;
        }
    }
    tx.emit(
        if resolves { &["608.1"] } else { &["608.2b"] },
        "resolveStack",
        json!({"source":f.source,"resolved":resolves}),
    );
    Ok(())
}
