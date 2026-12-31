use super::*;
use crate::judge_variants::surviving_priority;
use std::collections::BTreeSet;

fn winners(game: &Game, seat: Seat) -> Result<Vec<Seat>> {
    if game.variant != Variant::Teams {
        return Ok(vec![seat]);
    }
    // A teammate who lost earlier still shares the team's final victory.
    let team = game.player(seat)?.team;
    game.players
        .iter()
        .enumerate()
        .filter(|(_, player)| player.team == team)
        .map(|(i, _)| Seat::try_from(i).map_err(|_| capacity()))
        .collect()
}

fn finish(tx: &mut Tx, rule: &'static str, outcome: Outcome) {
    traits23::reveal_departing(tx, None);
    tx.emit(&["104.1", rule], "gameOver", json!({"outcome":outcome}));
    tx.game.outcome = Some(outcome);
}

pub(super) fn win(tx: &mut Tx, seat: Seat) -> Result<()> {
    tx.spend()?;
    let player = tx.game.player(seat)?;
    if player.lost || tx.game.outcome.is_some() {
        return Ok(());
    }
    // 801.14 replaces a win with simultaneous losses, not a global
    // victory. Derive all affected opponents before anyone leaves.
    if tx.game.range.is_some() {
        let mut affected = Vec::new();
        for other in tx.game.apnap() {
            if tx.game.opponents(seat, other)
                && range::in_range(&tx.game, seat, other)
                && !tx.game.player(other)?.cant_lose
            {
                affected.push(other);
            }
        }
        tx.emit(
            &["801.14"],
            "winReplaced",
            json!({"player":seat,"losers":affected}),
        );
        return if affected.is_empty() {
            Ok(())
        } else {
            leave(tx, &affected)
        };
    }
    if tx.game.pool_has(seat, |p| p.cant_win)? {
        tx.emit(&["101.2", "104.2b"], "winPrevented", json!({"player":seat}));
        return Ok(());
    }
    let outcome = Outcome::Winners(winners(&tx.game, seat)?);
    finish(tx, "104.2b", outcome);
    Ok(())
}

fn remove_owned(tx: &mut Tx, before: &[Object], removed: &BTreeSet<Id>) -> Result<()> {
    tx.game.objects.retain(|o| !removed.contains(&o.id));
    let players = &tx.game.players;
    let live = |seat: Seat| players.get(usize::from(seat)).is_some_and(|p| !p.lost);
    tx.game.layers.retain(|effect| {
        !effect.source.is_some_and(|id| removed.contains(&id))
            && !effect
                .changes
                .iter()
                .any(|change| matches!(change, Modification::Control(seat) if !live(*seat)))
    });
    tx.game
        .replacements
        .retain(|r| !r.source.is_some_and(|id| removed.contains(&id)));
    // An ability controlled by a survivor is independent of its former source.
    tx.game
        .stack
        .retain(|f| live(f.controller) && !(f.spell && removed.contains(&f.source)));
    tx.game.waiting.retain(|f| live(f.controller));
    let shared = tx.game.teams26.is_some();
    tx.game.extra_turns.retain(|&s| {
        live(s)
            || shared
                && players
                    .iter()
                    .any(|p| !p.lost && p.team == players[usize::from(s)].team)
            || tx
                .game
                .objects
                .iter()
                .any(|o| o.status.goaded_by.contains(&s) || o.status.detained_by.contains(&s))
    });
    let departed: Vec<_> = players.iter().map(|p| p.lost).collect();
    let completed = std::mem::take(&mut tx.game.combat.block_seats);
    for seat in completed {
        let leader = tx.game.representative(seat);
        if tx.game.live(leader) {
            tx.game.combat.block_seats.push(leader);
        }
    }
    for object in &mut tx.game.objects {
        if object
            .status
            .protector
            .is_some_and(|s| departed[usize::from(s)])
        {
            object.status.protector = None;
        }
    }
    for object in before.iter().filter(|o| {
        o.front.types.contains(&Kind::Battle) || o.front.types.contains(&Kind::Planeswalker)
    }) {
        if removed.contains(&object.id) {
            defenders::remove_defender(&mut tx.game.combat, object)?;
        } else if let Some(seat) = object.status.protector {
            if departed[usize::from(seat)] {
                for attack in &tx.game.combat.attacks {
                    if attack.defender == Target::Object(object.id) {
                        tx.game
                            .combat
                            .defenders
                            .entry(attack.attacker)
                            .or_insert(seat);
                    }
                }
            }
        }
    }
    for item in before.iter().filter(|o| removed.contains(&o.id)) {
        if let Some(host) = item.status.attached_to {
            attachments::unattached(tx, before, item, host, "701.3d")?;
        }
    }
    attachments::retire_hosts(tx, before, false, |host| match host {
        attachments::Host::Player { player } => departed[usize::from(player)],
        attachments::Host::Object(id) => removed.contains(&id),
    })?;
    for object in before.iter().filter(|o| removed.contains(&o.id)) {
        tx.spend()?;
        if let Some(key) = object.status.suspected_layer {
            tx.game.layers.retain(|e| e.id != key);
        }
        let actor = object.controller.ok_or(Stop::InvalidState {
            reason: "departureController",
        })?;
        zones::remember_departure(tx, object, actor);
        settle::observe(
            tx,
            before,
            Occurrence {
                event: Signal::Leaves,
                actor,
                object: Some(object.id),
                related: None,
            },
        )?;
    }
    Ok(())
}

fn exile_remaining(tx: &mut Tx) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let mut exile = Vec::new();
    for object in field
        .iter()
        .chain(tx.game.objects.iter().filter(|o| o.zone == Zone::Stack))
    {
        if object.controller.is_some_and(|seat| !tx.game.live(seat)) {
            exile.push((object.id, object.owner));
        }
    }
    for (id, player) in exile {
        tx.game.stack.retain(|f| !f.spell || f.source != id);
        zones::relocate(
            tx,
            Movement {
                id,
                player,
                zone: Zone::Exile,
                bottom: false,
            },
        )?;
    }
    Ok(())
}

fn update_control(tx: &mut Tx, before: &[Object], mut retired: BTreeSet<Id>) -> Result<()> {
    let after = layers::evaluate(&tx.game)?;
    for object in after {
        tx.spend()?;
        let original = tx.game.object(object.id)?;
        if original.controller.is_some_and(|s| !tx.game.live(s)) {
            // Admission requires a live base controller. Flattening an ongoing
            // control effect would lose the later exile obligation.
            return Err(unsupported("800.4c", "departedDefaultController"));
        }
        if let Some(old) = before.iter().find(|o| o.id == object.id) {
            // Losing a protector alone leaves an attacked battle in combat.
            // Losing the type supplied by a departing player's source does not.
            if old.controller != object.controller || defenders::lost_defending_type(old, &object) {
                defenders::remove_defender(&mut tx.game.combat, old)?;
            }
            if old.controller != object.controller {
                retired.insert(object.id);
                variant22::clear_bearer(&mut tx.game, object.id);
                counter23::control_changed(tx.game.object_mut(object.id)?);
                tx.emit(
                    &["800.4a", "506.4", "302.6"],
                    "controlReverted",
                    json!({"object":object.id,"controller":object.controller}),
                );
            }
        }
    }
    let combat = &mut tx.game.combat;
    combat.attacks.retain(|a| !retired.contains(&a.attacker));
    combat
        .blocks
        .retain(|b| !retired.contains(&b.attacker) && !retired.contains(&b.blocker));
    combat.blocked.retain(|id| !retired.contains(id));
    combat.first_strikers.retain(|id| !retired.contains(id));
    Ok(())
}

// The caller supplies the entire, already filtered batch. Concessions reach
// this path directly and must not be filtered by cant_lose a second time.
pub(super) fn leave(tx: &mut Tx, seats: &[Seat]) -> Result<()> {
    if tx.game.giant() {
        let expanded = tx
            .game
            .apnap()
            .into_iter()
            .filter(|&s| seats.iter().any(|&p| tx.game.same_side(p, s)))
            .collect::<Vec<_>>();
        tx.emit(&["810.8a"], "teamLoss", json!({"players":expanded}));
        return remove_players(tx, &expanded);
    }
    let expanded = seats26::expand_departure(tx, seats, false)?;
    remove_players(tx, &expanded)
}

pub(super) fn draw_local(tx: &mut Tx, actor: Seat) -> Result<()> {
    if tx.game.seats26.is_none() {
        return Err(unsupported("104.4e", "localDrawProfile"));
    }
    let local: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|&p| range::in_range(&tx.game, actor, p))
        .collect();
    let batch = seats26::expand_departure(tx, &local, true)?;
    tx.emit(&["104.4e", "801.15"], "localDraw", json!({"players":batch}));
    for &p in &batch {
        tx.game.player_mut(p)?.drew_game = true;
    }
    remove_players(tx, &batch)
}

fn remove_players(tx: &mut Tx, seats: &[Seat]) -> Result<()> {
    traits23::reveal_departing(tx, Some(seats));
    let before = layers::evaluate(&tx.game)?;
    for &seat in seats {
        tx.spend()?;
        tx.game.player_mut(seat)?.lost = true;
        tx.game.player_mut(seat)?.variant22 = None;
    }
    let mut removed = BTreeSet::new();
    for i in 0..tx.game.objects.len() {
        tx.spend()?;
        let object = &tx.game.objects[i];
        if !tx.game.live(object.owner) {
            removed.insert(object.id);
        }
    }
    tx.emit(
        &["104.5", "800.4a", "603.6c"],
        "playersLeft",
        json!({"players":seats,"objects":removed}),
    );
    remove_owned(tx, &before, &removed)?;
    for &id in &removed {
        variant22::clear_bearer(&mut tx.game, id);
    }
    exile_remaining(tx)?;
    update_control(tx, &before, removed)?;
    seats26::depart(tx, seats)?;
    let live: Vec<_> = tx.game.players.iter().map(|p| !p.lost).collect();
    tx.game.waiting.retain(|f| live[usize::from(f.controller)]);
    tx.game
        .delayed
        .retain(|listener| !tx.game.players[usize::from(listener.controller)].lost);
    if !seats26::melee(&tx.game) {
        tx.game.passed.clear();
    }
    let active = tx.game.representative(tx.game.active);
    if active != tx.game.active {
        tx.emit(
            &["805.2", "805.4a"],
            "primaryChanged",
            json!({"player":active}),
        );
        tx.game.active = active;
    }
    if !tx.game.live(tx.game.active) {
        match tx.game.step {
            Step::DeclareAttackers | Step::DeclareBlockers if tx.game.combat.attacks.is_empty() => {
                tx.game.combat.declared = true;
            }
            Step::FirstDamage | Step::CombatDamage if tx.game.combat.attacks.is_empty() => {
                tx.game.combat.assigned = true;
            }
            _ => {}
        }
    }
    let teams = tx.game.variant == Variant::Teams;
    let Some(next) = surviving_priority(&live, usize::from(tx.game.priority)) else {
        let rule = if seats
            .iter()
            .any(|&p| tx.game.players[usize::from(p)].drew_game)
        {
            "104.4e"
        } else if teams {
            "104.4d"
        } else {
            "104.4a"
        };
        finish(tx, rule, Outcome::Draw);
        return Ok(());
    };
    // Retain the turn's original anchor even when there is no active player.
    let seat = Seat::try_from(next).map_err(|_| capacity())?;
    if seat != tx.game.priority {
        tx.game.priority = seat;
        tx.emit(
            &["800.4a", "800.4j"],
            "priorityPassed",
            json!({"player":seat}),
        );
    }
    if !tx.game.apnap().iter().any(|&s| tx.game.opponents(seat, s)) {
        let outcome = Outcome::Winners(winners(&tx.game, seat)?);
        finish(tx, if teams { "104.2c" } else { "104.2a" }, outcome);
    }
    Ok(())
}
