use super::markers::{self, Schedule};
use super::*;
use crate::judge_seats26::designate;

mod spacing;

fn right(s: &Schedule, focused_holder: Option<Seat>, seat: Seat) -> Option<u8> {
    s.others
        .iter()
        .map(|t| (t.active, t.number))
        .chain(focused_holder.map(|p| (p, s.focus)))
        // Equal distance can occur after a waiting holder leaves. Use the
        // lower marker number, never the position of the focused stack.
        .max_by_key(|&(p, number)| (p < seat, p, std::cmp::Reverse(number)))
        .map(|(_, n)| n)
}

fn transfer(s: &mut Schedule, focused_holder: Option<Seat>, removed: (u8, Seat)) -> Result<()> {
    let count = s.removals.iter().filter(|&&id| id == removed.0).count();
    s.removals.retain(|&id| id != removed.0);
    if count > 1 {
        let next = right(s, focused_holder, removed.1).ok_or_else(|| invalid("lastMarker"))?;
        s.removals.extend(std::iter::repeat_n(next, count - 1));
    }
    Ok(())
}

fn retire_waiting(tx: &mut Tx, s: &mut Schedule, focused_holder: Option<Seat>) -> Result<()> {
    while let Some(i) = s
        .others
        .iter()
        .position(|t| t.blocked && s.removals.contains(&t.number))
    {
        tx.spend()?;
        let removed = s.others.remove(i);
        transfer(s, focused_holder, (removed.number, removed.active))?;
        tx.emit(
            &["807.4g"],
            "markerRemoved",
            json!({"marker":removed.number}),
        );
    }
    Ok(())
}

pub(in crate::protocol::game) fn depart(tx: &mut Tx, seats: &[Seat]) -> Result<()> {
    if !melee(&tx.game) {
        return Ok(());
    }
    let mut s = markers::take(&mut tx.game)?;
    s.others.sort_by_key(|t| t.number);
    let live = tx.game.apnap();
    let count = designate(
        (s.others.len() + 1).saturating_sub(s.removals.len()),
        live.len(),
    );
    if count > 0 {
        let id = seats
            .iter()
            .filter_map(|&p| right(&s, Some(tx.game.active), p))
            .min()
            .ok_or_else(|| invalid("noDepartureMarker"))?;
        s.removals.extend(std::iter::repeat_n(id, count));
        tx.emit(
            &["807.4e", "807.4f"],
            "markerDesignated",
            json!({"marker":id,"count":count}),
        );
    }
    retire_waiting(tx, &mut s, Some(tx.game.active))?;
    s.deferred.retain(|p| live.contains(p));
    for t in &mut s.others {
        t.extra_turns.retain(|p| live.contains(p));
        if t.blocked {
            if !live.is_empty() && !live.contains(&t.active) {
                t.active = tx.game.next(t.active)?;
                t.priority = t.active;
                tx.emit(
                    &["807.4c"],
                    "markerPassed",
                    json!({"marker":t.number,"player":t.active}),
                );
            }
            continue;
        }
        t.stack.retain(|f| {
            live.contains(&f.controller)
                && (!f.spell
                    || tx
                        .game
                        .objects
                        .iter()
                        .any(|o| o.id == f.source && o.zone == Zone::Stack))
        });
        t.combat.block_seats.retain(|p| live.contains(p));
        let present = |id| {
            tx.game
                .objects
                .iter()
                .any(|o| o.id == id && o.zone == Zone::Battlefield)
        };
        t.combat.attacks.retain(|a| present(a.attacker));
        t.combat
            .blocks
            .retain(|b| present(b.attacker) && present(b.blocker));
        t.combat.blocked.retain(|&id| present(id));
        t.combat.first_strikers.retain(|&id| present(id));
        if !live.contains(&t.active) && t.combat.attacks.is_empty() {
            t.combat.declared = true;
            t.combat.assigned = true;
        }
        if live.len() > 1 {
            let voters: Vec<_> = live
                .iter()
                .copied()
                .filter(|&p| t.reaches(tx.game.players.len(), p))
                .collect();
            markers::retain_passes(&voters, &mut t.priority, &mut t.passed)?;
        } else {
            t.passed.clear();
        }
    }
    if live.len() > 1 {
        wake_waiting(tx, &mut s)?;
        let voters = markers::priority_seats(&tx.game);
        markers::retain_passes(&voters, &mut tx.game.priority, &mut tx.game.passed)?;
    } else {
        tx.game.passed.clear();
    }
    markers::put(&mut tx.game, s);
    Ok(())
}

fn next_holder(tx: &mut Tx, s: &mut Schedule, retiring: bool) -> Result<Seat> {
    let active = tx.game.active;
    let mut next = tx.game.next(active)?;
    let mut right_seats = tx.game.apnap();
    right_seats.retain(|&p| p != active);
    let crowded = right_seats
        .iter()
        .rev()
        .take(3)
        .any(|&p| s.others.iter().any(|t| t.active == p));
    for p in std::mem::take(&mut tx.game.extra_turns) {
        if !tx.game.live(p) {
            continue;
        }
        if p == active && !retiring && !crowded {
            if next == active {
                tx.game.extra_turns.push(active)
            }
            next = active;
        } else {
            s.deferred.push(p);
            tx.emit(&["807.4i", "807.4j"], "turnDeferred", json!({"player":p}));
        }
    }
    Ok(next)
}

fn start(tx: &mut Tx, s: &mut Schedule) -> Result<()> {
    let seat = tx.game.active;
    let count = s.deferred.iter().filter(|&&p| p == seat).count();
    s.deferred.retain(|&p| p != seat);
    tx.game.extra_turns.extend(std::iter::repeat_n(seat, count));
    turns::start_player(tx, seat)?;
    tx.game.step = Step::Untap;
    tx.emit(
        &["807.4c", "807.4d"],
        "markerStarted",
        json!({"marker":s.focus,"player":seat,"deferred":count}),
    );
    Ok(())
}

pub(in crate::protocol::game) fn finish_turn(tx: &mut Tx) -> Result<()> {
    let mut s = markers::take(&mut tx.game)?;
    s.others.sort_by_key(|t| t.number);
    let retiring = s.removals.contains(&s.focus);
    let holder = next_holder(tx, &mut s, retiring)?;
    let old = (s.focus, tx.game.active);
    let mut pending = false;
    if retiring {
        tx.emit(&["807.4g"], "markerRemoved", json!({"marker":s.focus}));
        // Retire the entire chain before promoting any waiter. The old
        // focus no longer occupies a seat or receives designations.
        transfer(&mut s, None, old)?;
        retire_waiting(tx, &mut s, None)?;
    } else {
        tx.game.active = holder;
        tx.game.priority = holder;
        tx.game.step = Step::Untap;
        tx.game.range_seats.clear();
        pending = !spacing::clear_left(&tx.game, holder, s.others.iter().map(|t| t.active));
        if pending {
            tx.emit(
                &["807.4c", "807.4d"],
                "markerWaiting",
                json!({"marker":s.focus,"player":holder}),
            );
        } else {
            start(tx, &mut s)?;
        }
    }
    if pending || retiring {
        let index = spacing::next_focus(&tx.game, &s.others, pending.then_some(holder))?;
        let mut replacement = s.others.remove(index);
        let blocked = replacement.blocked;
        replacement.exchange(&mut tx.game, &mut s.focus);
        if pending {
            replacement.blocked = true;
            s.others.push(replacement);
        }
        if blocked {
            start(tx, &mut s)?;
        }
    }
    wake_waiting(tx, &mut s)?;
    markers::put(&mut tx.game, s);
    Ok(())
}

// Both immediate retirement on departure and a normal handoff can clear
// a waiting turn. Start it at untap, then restore the selected stack.
fn wake_waiting(tx: &mut Tx, s: &mut Schedule) -> Result<()> {
    for i in 0..s.others.len() {
        if !s.others[i].blocked {
            continue;
        }
        tx.spend()?;
        s.others[i].exchange(&mut tx.game, &mut s.focus);
        if spacing::clear_left(&tx.game, tx.game.active, s.others.iter().map(|t| t.active)) {
            s.others[i].blocked = false;
            start(tx, s)?;
        }
        s.others[i].exchange(&mut tx.game, &mut s.focus);
    }
    Ok(())
}
