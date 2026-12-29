use super::*;
use std::collections::BTreeSet;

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

fn tap(tx: &mut Tx, source: &Object) -> Result<()> {
    if source.status.tapped {
        return Err(illegal("107.5", "alreadyTapped"));
    }
    if source.status.sick
        && source.front.types.contains(&Kind::Creature)
        && !source.front.keywords.contains(&Keyword::Haste)
    {
        return Err(illegal("302.6", "summoningSickness"));
    }
    tx.game.object_mut(source.id)?.status.tapped = true;
    Ok(())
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
    spell: bool,
    a: &Ability,
    p: &Proposal,
) -> Result<(Frame, Vec<Cost>)> {
    let announcement = modes::announce(tx, actor, origin.zone, a, p)?;
    let n = p.targets.len();
    match a.divide {
        Some(mut remaining) if p.distribution.len() == n => {
            for &share in &p.distribution {
                tx.spend()?;
                remaining = crate::judge_casting::allocate_share(remaining, share)
                    .ok_or_else(|| illegal("601.2d", "division"))?;
            }
            if remaining != 0 {
                return Err(illegal("601.2d", "division"));
            }
        }
        None if p.distribution.is_empty() => {}
        _ => return Err(illegal("601.2d", "division")),
    }
    let frame = Frame {
        transform_epoch: (!spell).then_some(origin.status.transforms),
        condition: None,
        resolved_targets: None,
        source,
        controller: actor,
        spell,
        effects: announcement.effects,
        target_groups: announcement.kinds,
        targets: p.targets.clone(),
        target_kind: a.target_kind,
        distribution: p.distribution.clone(),
        related: None,
        last_known: Some(Box::new(if spell {
            definitions::inspect(&tx.game, source)?
        } else {
            origin.front.clone()
        })),
        last_controller: Some(actor),
    };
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

fn lock(tx: &mut Tx, a: &Ability, p: &Proposal, tax: u64, mode_costs: &[Cost]) -> Result<Cost> {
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
    tx.emit(&["601.2b", "601.2f"], "costLocked", json!({"cost": cost}));
    Ok(cost)
}

fn pay(tx: &mut Tx, f: &Frame, cost: &Cost, p: &Proposal) -> Result<()> {
    let actor = f.controller;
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
    let player = tx.game.player_mut(actor)?;
    use crate::judge_casting::{debit, Debit, Settlement};
    player.mana = match debit(Settlement {
        required: cost.required,
        generic: cost.generic,
        pool: player.mana,
        paid: p.payment,
        life: player.life,
        life_cost: cost.life,
    }) {
        Debit::Paid(remaining) => remaining,
        Debit::Mana => return Err(illegal("601.2h", "manaPayment")),
        Debit::Life => return Err(illegal("119.4", "lifePayment")),
    };
    if cost.life > 0 {
        changes::apply(
            tx,
            Adjustment {
                source: Some(f.source),
                face: f.last_known.as_deref().cloned(),
                controller: actor,
                target: Target::Player(actor),
                kind: Change::LoseLife,
                amount: cost.life,
                combat: false,
            },
        )?;
    }
    if cost.tap || cost.sacrifice {
        let permanent = controlled(&tx.game, actor, f.source)?;
        if cost.tap {
            tap(tx, &permanent)?;
        }
        if cost.sacrifice {
            move_card(tx, permanent.id, Zone::Graveyard, permanent.owner)?;
        }
    }
    if p.discard.len() != usize::from(cost.discard) {
        return Err(illegal("601.2h", "discardCount"));
    }
    let mut discarded = BTreeSet::new();
    for &id in &p.discard {
        tx.spend()?;
        let card = tx.game.object(id)?;
        if !discarded.insert(id) || card.zone != Zone::Hand || card.owner != actor {
            return Err(illegal("601.2h", "discardCard"));
        }
        move_card(tx, id, Zone::Graveyard, actor)?;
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
    let card = tx.game.object(id)?.clone();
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
    let (f, costs) = frame(tx, actor, source, &card, true, &a, &proposal)?;
    attachments::aura_cast(&tx.game, &card.front, &f)?;
    tx.game.stack.insert(0, f.clone());
    let cost = lock(tx, &a, &proposal, tax, &costs)?;
    pay(tx, &f, &cost, &proposal)?;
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
    let origin = match tx.game.objects.iter().find(|o| o.id == source) {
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
    let (f, costs) = frame(tx, actor, source, &origin, false, a, &proposal)?;
    tx.game.stack.insert(0, f.clone());
    let cost = lock(tx, a, &proposal, 0, &costs)?;
    pay(tx, &f, &cost, &proposal)?;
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
                let [Target::Object(target)] = f.targets.as_slice() else {
                    return Err(unsupported("608.3c", "auraTarget"));
                };
                tx.aura_target = Some(*target);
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
