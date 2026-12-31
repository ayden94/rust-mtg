use super::*;
use crate::judge_turns;
use std::collections::BTreeSet;

fn begin_turn(tx: &mut Tx) -> Result<()> {
    let active = next_player(tx)?;
    start_player(tx, active)
}

pub(super) fn start_player(tx: &mut Tx, active: Seat) -> Result<()> {
    tx.game.turn = judge_turns::next_turn(tx.game.turn).ok_or_else(capacity)?;
    tx.game.active = active;
    if let Some(c) = &mut tx.game.traits23 {
        c.previous_spells = std::mem::take(&mut c.active_spells);
        c.member_spells.clear();
    }
    tx.game.cast23.casts = 0;
    tx.game.cast23.graves = 0;
    for seat in tx.game.active_members() {
        expire_designations(&mut tx.game, seat);
    }
    if tx.game.teams26.is_some() {
        tx.emit(
            &["805.4", "805.4a"],
            "teamTurn",
            json!({"members":tx.game.active_members()}),
        );
    }
    if tx.game.range.is_some() {
        tx.game.range_seats = tx.game.apnap();
    }
    tx.game.priority = active;
    for index in seats26::turn_participants(&tx.game) {
        let player = &mut tx.game.players[index];
        player.price23 = None;
        player.draws = 0;
        player.counter23 = 0;
        player.lands_played = 0;
    }
    // Continuous control is measured from the turn boundary, even when
    // the untap step itself is skipped.
    for permanent in layers::evaluate(&tx.game)? {
        tx.spend()?;
        if permanent
            .controller
            .is_some_and(|p| tx.game.active_player(p))
        {
            tx.game.object_mut(permanent.id)?.status.sick = false;
        }
    }
    tx.emit(
        &["500.1", "302.6", "305.2"],
        "turnBegan",
        json!({"active":active,"turn":tx.game.turn}),
    );
    Ok(())
}

fn untap(tx: &mut Tx) -> Result<()> {
    traits23::phase(tx)?;
    if let Some(c) = &mut tx.game.traits23 {
        c.night = match (c.night, c.previous_spells) {
            (Some(false), 0) => Some(true),
            (Some(true), 2..) => Some(false),
            (current, _) => current,
        };
    }
    traits23::day_check(tx, &layers::evaluate(&tx.game)?)?;
    let mut untapped = Vec::new();
    let members = tx.game.active_members();
    for permanent in layers::evaluate(&tx.game)? {
        tx.spend()?;
        let mut exerted = false;
        for active in permanent
            .status
            .exerted_by
            .iter()
            .copied()
            .filter(|s| members.contains(s))
        {
            exerted = true;
            tx.game
                .object_mut(permanent.id)?
                .status
                .exerted_by
                .retain(|&seat| seat != active);
            tx.emit(
                &["701.43a", "701.43b"],
                "exertExpired",
                json!({"object":permanent.id,"player":active}),
            );
        }
        if !exerted
            && permanent.controller.is_some_and(|s| members.contains(&s))
            && permanent.status.tapped
        {
            effects::set_tapped(tx, &permanent, false)?;
            untapped.push(permanent.id);
        }
    }
    tx.emit(&["502.3", "502.4"], "untapped", json!({"objects":untapped}));
    Ok(())
}

fn observe_step(tx: &mut Tx, event: Signal) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let actor = tx.game.active;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event,
            actor,
            object: None,
            related: None,
        },
    )
}

fn draw(tx: &mut Tx, actor: Seat) -> Result<()> {
    if tx.game.teams26.is_some() {
        tx.emit(&["805.4b", "805.6a"], "teamDraw", json!({"player":actor}));
    }
    tx.emit(&["504.1"], "turnDraw", json!({"player":actor}));
    changes::apply(
        tx,
        Adjustment {
            source: None,
            face: None,
            controller: actor,
            target: Target::Player(actor),
            kind: Change::Draw,
            amount: 1,
            combat: false,
        },
    )
}

fn end_step(tx: &mut Tx) -> Result<()> {
    shields::expire(&mut tx.game, shields::Duration::EndOfStep);
    tx.emit(
        &["500.2", "500.3"],
        "stepEnded",
        json!({"step":tx.game.step}),
    );
    for i in seats26::turn_participants(&tx.game) {
        tx.spend()?;
        let player = &mut tx.game.players[i];
        let mut mana = std::mem::take(&mut player.mana);
        let combat = matches!(
            tx.game.step,
            Step::DeclareAttackers | Step::DeclareBlockers | Step::FirstDamage | Step::CombatDamage
        );
        (player.battle23, mana[3]) = crate::judge_battle23::carry(mana[3], player.battle23, combat);
        player.mana[3] = player.battle23;
        if mana != [0; 6] {
            tx.emit(
                &["106.4", "500.5", "703.4q"],
                "manaEmptied",
                json!({"player":i,"mana":mana}),
            );
        }
    }
    tx.game.cleanup_priority = false;
    Ok(())
}

fn damage_step(tx: &mut Tx) -> Result<Step> {
    let combat = &tx.game.combat;
    let participants: BTreeSet<_> = combat
        .attacks
        .iter()
        .map(|a| a.attacker)
        .chain(combat.blocks.iter().map(|b| b.blocker))
        .collect();
    let mut first = Vec::new();
    for permanent in layers::evaluate(&tx.game)? {
        tx.spend()?;
        let face = &permanent.front;
        if participants.contains(&permanent.id)
            && face.types.contains(&Kind::Creature)
            && (face.keywords.contains(&Keyword::FirstStrike)
                || face.keywords.contains(&Keyword::DoubleStrike))
        {
            first.push(permanent.id);
        }
    }
    if first.is_empty() {
        tx.game.combat.first_strikers.clear();
        Ok(Step::CombatDamage)
    } else {
        tx.game.combat.first_strikers = first;
        Ok(Step::FirstDamage)
    }
}

fn following(tx: &mut Tx, step: Step) -> Result<Step> {
    Ok(match step {
        Step::Untap => Step::Upkeep,
        Step::Upkeep => Step::Draw,
        Step::Draw => Step::PrecombatMain,
        Step::PrecombatMain => Step::BeginningCombat,
        Step::BeginningCombat => Step::DeclareAttackers,
        Step::DeclareAttackers => {
            let combat = &mut tx.game.combat;
            combat.had_attackers |= !combat.attacks.is_empty();
            if combat.had_attackers {
                Step::DeclareBlockers
            } else {
                tx.emit(&["506.1", "508.8"], "emptyCombat", json!({}));
                Step::EndCombat
            }
        }
        Step::DeclareBlockers => damage_step(tx)?,
        Step::FirstDamage => Step::CombatDamage,
        Step::CombatDamage => Step::EndCombat,
        Step::EndCombat => {
            // A skipped end-of-combat step has no end_step call of its own.
            for player in &mut tx.game.players {
                player.mana[3] =
                    player.mana[3].saturating_sub(std::mem::take(&mut player.battle23));
            }
            shields::expire(&mut tx.game, shields::Duration::EndOfCombat);
            tx.game.combat = Combat::default();
            tx.emit(&["511.3"], "combatEnded", json!({}));
            Step::PostcombatMain
        }
        Step::PostcombatMain if teams26::extra_combat(&mut tx.game) => {
            tx.emit(
                &["500.8", "805.8"],
                "additionalCombat",
                json!({"active":tx.game.active}),
            );
            Step::BeginningCombat
        }
        Step::PostcombatMain => Step::End,
        Step::End => Step::Cleanup,
        Step::Cleanup => {
            begin_turn(tx)?;
            Step::Untap
        }
    })
}

fn expire_designations(game: &mut Game, seat: Seat) {
    for o in &mut game.objects {
        o.status.detained_by.retain(|s| *s != seat);
        o.status.goaded_by.retain(|s| *s != seat);
    }
}

fn next_player(tx: &mut Tx) -> Result<Seat> {
    // Extra turns can themselves create turns. Keep the original regular
    // seat, not its successor, since the successor may leave in between.
    let anchor = tx.game.resume_after.unwrap_or(tx.game.active);
    tx.game.player(anchor)?;
    while !tx.game.extra_turns.is_empty() {
        tx.spend()?;
        let requested = tx.game.extra_turns.remove(0);
        let seat = tx.game.representative(requested);
        if tx.game.player(seat)?.lost {
            expire_designations(&mut tx.game, seat);
            tx.emit(&["800.4k"], "turnSkipped", json!({"player":seat}));
            continue;
        }
        if teams26::consume_turn(&mut tx.game, seat) {
            tx.emit(
                &["500.11", "805.8"],
                "turnSkipped",
                json!({"player":seat,"extra":true}),
            );
            continue;
        }
        tx.game.resume_after = Some(anchor);
        tx.emit(&["500.7"], "extraTurn", json!({"player":seat}));
        return Ok(seat);
    }
    tx.game.resume_after = None;
    let mut next = tx.game.next_priority(anchor)?;
    while teams26::consume_turn(&mut tx.game, next) {
        tx.spend()?;
        tx.emit(&["500.11", "805.8"], "turnSkipped", json!({"player":next}));
        next = tx.game.next_priority(next)?;
    }
    // 800.4m: count the regular turns that would begin for departed players.
    let seats = tx.game.players.len();
    for offset in 1..=seats {
        let seat = ((usize::from(anchor) + offset) % seats) as Seat;
        if seat == next {
            break;
        }
        if !tx.game.live(seat) {
            expire_designations(&mut tx.game, seat);
        }
    }
    Ok(next)
}

fn skipped(tx: &mut Tx, step: Step) -> bool {
    if step == Step::Draw && tx.game.turn == 1 && tx.game.giant() {
        tx.emit(&["103.8b", "810.6"], "stepSkipped", json!({"step":step}));
        return true;
    }
    if step == Step::Draw && tx.game.turn == 1 && tx.game.players.len() == 2 {
        tx.emit(&["103.8a"], "stepSkipped", json!({"step":step}));
        return true;
    }
    if teams26::consume_step(&mut tx.game, step) {
        tx.emit(&["500.11", "805.8"], "stepSkipped", json!({"step":step}));
        return true;
    }
    if let Some(i) = tx.game.skip_steps.iter().position(|&s| s == step) {
        tx.game.skip_steps.remove(i);
        tx.emit(
            &["500.11", "614.10", "614.10a"],
            "stepSkipped",
            json!({"step":step}),
        );
        return true;
    }
    false
}

fn enter(tx: &mut Tx, step: Step) -> Result<()> {
    tx.game.step = step;
    let active = tx.game.active;
    let live = tx.game.live(active);
    tx.game.priority = if live {
        active
    } else {
        tx.game.next_priority(active)?
    };
    let rule = match step {
        Step::Untap => "502.3",
        Step::Upkeep => "503.1",
        Step::Draw => "504.1",
        Step::PrecombatMain | Step::PostcombatMain => "505.1",
        Step::BeginningCombat => "507.2",
        Step::DeclareAttackers => "508.1",
        Step::DeclareBlockers => "509.1",
        Step::FirstDamage | Step::CombatDamage => "510.4",
        Step::EndCombat => "511.1",
        Step::End => "513.1",
        Step::Cleanup => "514.1",
    };
    tx.emit(&["500.1", rule], "stepBegan", json!({"step":step}));
    if live {
        cast23::step(tx, step)?;
    }
    if !live {
        tx.emit(
            &["800.4j"],
            "noActivePlayer",
            json!({"next":tx.game.priority}),
        );
    }
    match step {
        Step::Untap => untap(tx)?,
        Step::Upkeep => {
            origin23::upkeep(tx)?;
            observe_step(tx, Signal::Upkeep)?;
        }
        Step::Draw => {
            observe_step(tx, Signal::DrawStep)?;
            let mut members = tx.game.active_members();
            while let Some(player) = tx.next_decision(&mut members, "805.6a")? {
                draw(tx, player)?;
            }
        }
        Step::PrecombatMain => {
            formats26::begin_main(tx, active)?;
            counter23::main_phase(tx)?;
            for player in tx.game.active_members() {
                variant22::turn_visit(tx, player)?;
            }
        }
        Step::BeginningCombat => {
            tx.game.combat = Combat::default();
            observe_step(tx, Signal::BeginningCombat)?;
        }
        Step::DeclareAttackers => tx.game.combat.declared = !live,
        Step::DeclareBlockers => {
            tx.game.combat.declared = !live;
            tx.game.combat.block_seats.clear();
        }
        Step::FirstDamage | Step::CombatDamage => tx.game.combat.assigned = !live,
        Step::End => observe_step(tx, Signal::EndStep)?,
        Step::Cleanup => tx.game.cleanup_priority = false,
        Step::EndCombat => observe_step(tx, Signal::EndCombat)?,
        Step::PostcombatMain => {}
    }
    Ok(())
}

pub(super) fn resume_untap(tx: &mut Tx) -> Result<()> {
    if seats26::melee(&tx.game) && skipped(tx, Step::Untap) {
        return advance_from(tx, Step::Upkeep);
    }
    enter(tx, Step::Untap)?;
    advance(tx)
}

pub(super) fn advance(tx: &mut Tx) -> Result<()> {
    let repeat_cleanup = tx.game.step == Step::Cleanup && tx.game.cleanup_priority;
    end_step(tx)?;
    if seats26::melee(&tx.game) && tx.game.step == Step::Cleanup && !repeat_cleanup {
        return seats26::finish_turn(tx);
    }
    let step = if repeat_cleanup {
        Step::Cleanup
    } else {
        following(tx, tx.game.step)?
    };
    advance_from(tx, step)
}

fn advance_from(tx: &mut Tx, mut step: Step) -> Result<()> {
    loop {
        tx.spend()?;
        if !skipped(tx, step) {
            enter(tx, step)?;
            match step {
                Step::Untap => {}
                Step::Cleanup => {
                    let mut pending = false;
                    for player in tx.game.active_members() {
                        let count = discard_count(&tx.game, player)?;
                        if count == 0 {
                            continue;
                        }
                        pending = true;
                        tx.emit(
                            &["514.1"],
                            "discardRequired",
                            json!({"player":player,"count":count}),
                        );
                    }
                    if pending {
                        return Ok(());
                    }
                    if finish_cleanup(tx)? {
                        return Ok(());
                    }
                }
                _ => return Ok(()),
            }
            end_step(tx)?;
        }
        if seats26::melee(&tx.game) && step == Step::Cleanup {
            return seats26::finish_turn(tx);
        }
        step = following(tx, step)?;
    }
}

fn discard_count(game: &Game, seat: Seat) -> Result<u64> {
    let player = game.player(seat)?;
    if player.lost {
        return Ok(0);
    }
    let hand = game
        .objects
        .iter()
        .filter(|o| o.zone == Zone::Hand && o.owner == seat)
        .count();
    Ok(judge_turns::excess(
        u64::try_from(hand).map_err(|_| capacity())?,
        player.max_hand.unwrap_or(7),
    ))
}

// True means the game stopped here, either for priority or a terminal outcome.
fn finish_cleanup(tx: &mut Tx) -> Result<bool> {
    let before = layers::evaluate(&tx.game)?;
    for permanent in &before {
        if seats26::melee(&tx.game) && !range::reaches_object(&tx.game, tx.game.active, permanent) {
            continue;
        }
        tx.spend()?;
        tx.game.object_mut(permanent.id)?.status.damage = 0;
        tx.game.object_mut(permanent.id)?.status.regeneration = 0;
        let history = &mut tx.game.object_mut(permanent.id)?.status.active23;
        history.saddled = false;
        history.encore = None;
    }
    tx.game.layers.retain(|layer| !layer.until_end);
    triggers::expire(&mut tx.game);
    shields::expire(&mut tx.game, shields::Duration::EndOfTurn);
    for permanent in layers::evaluate(&tx.game)? {
        tx.spend()?;
        if before
            .iter()
            .any(|o| o.id == permanent.id && o.controller != permanent.controller)
        {
            counter23::control_changed(tx.game.object_mut(permanent.id)?);
            variant22::clear_bearer(&mut tx.game, permanent.id);
        }
    }
    tx.emit(&["514.2"], "cleanup", json!({"turn":tx.game.turn}));

    // The fixed point emits a receipt for each SBA or stacked trigger, not
    // for a no-op check. An SBA alone opens priority even with no stack.
    let start = tx.events.len();
    settle::stabilize(tx)?;
    if tx.game.outcome.is_some() {
        return Ok(true);
    }
    if tx.events.len() != start || !tx.game.stack.is_empty() {
        tx.game.cleanup_priority = true;
        tx.emit(
            &["514.3a"],
            "cleanupPriority",
            json!({"player":tx.game.priority}),
        );
        return Ok(true);
    }
    Ok(false)
}

pub(super) fn cleanup(tx: &mut Tx, actor: Seat, discard: Vec<Id>) -> Result<()> {
    // A concession can interrupt a pending discard. No hand remains to
    // discard from, but the rest of cleanup must still complete.
    let active = tx.game.active;
    let chooser = if tx.game.live(active) {
        active
    } else {
        tx.game.next_priority(active)?
    };
    if tx.game.step != Step::Cleanup
        || tx.game.cleanup_priority
        || actor != chooser
        || !tx.game.stack.is_empty()
    {
        return Err(illegal("514.1", "cleanupWindow"));
    }
    let mut seen = BTreeSet::new();
    let mut counts = vec![0u64; tx.game.players.len()];
    for &id in &discard {
        tx.spend()?;
        let card = tx.game.object(id)?;
        if !tx.game.active_player(card.owner) || card.zone != Zone::Hand || !seen.insert(id) {
            return Err(illegal("514.1", "discardSelection"));
        }
        counts[usize::from(card.owner)] += 1;
    }
    for seat in tx.game.active_members() {
        if counts[usize::from(seat)] != discard_count(&tx.game, seat)? {
            return Err(illegal("514.1", "discardCount"));
        }
    }
    // The selection also specifies the owner's top-first graveyard order.
    for &id in discard.iter().rev() {
        zones::discard(tx, tx.game.object(id)?.owner, id, None)?;
    }
    tx.emit(
        &["514.1", "701.9a", "404.3"],
        "cleanupDiscard",
        json!({"player":actor,"objects":discard}),
    );
    tx.game.priority = actor;
    if finish_cleanup(tx)? {
        Ok(())
    } else {
        advance(tx)
    }
}
