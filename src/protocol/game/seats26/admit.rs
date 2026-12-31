use super::markers::{Schedule, Turn};
use super::*;
use crate::judge_seats26::streams;

fn validate_stack(game: &Game, stack: &[Frame]) -> Result<()> {
    for f in stack {
        for target in &f.targets {
            if let Target::Object(id) = target {
                if game
                    .objects
                    .iter()
                    .any(|o| o.id == *id && o.zone == Zone::Stack)
                    && !stack.iter().any(|other| other.spell && other.source == *id)
                {
                    return Err(invalid("crossStackTarget"));
                }
            }
        }
    }
    Ok(())
}

fn saved_turn(game: &Game, t: &Turn, s: &Schedule) -> Result<()> {
    let n = game.players.len();
    game.player(t.active)?;
    game.player(t.priority)?;
    if t.turn == 0 || t.extra_turns.iter().any(|&p| usize::from(p) >= n) {
        return Err(invalid("markerTurn"));
    }
    if t.blocked {
        if !game.live(t.active)
            || t.step != Step::Untap
            || !t.stack.is_empty()
            || !t.passed.is_empty()
            || s.removals.contains(&t.number)
            || t.priority != t.active
            || !t.range_seats.is_empty()
            || t.cleanup_priority
            || !t.combat.attacks.is_empty()
        {
            return Err(invalid("blockedMarker"));
        }
        return Ok(());
    }
    validate_stack(game, &t.stack)?;
    range::validate_ring(game, t.active, &t.range_seats)?;
    if game.outcome.is_none() {
        let mut voters = game.apnap();
        voters.retain(|&p| t.reaches(n, p));
        voters.sort_by_key(|&p| (p < t.priority, p));
        if voters.first() != Some(&t.priority)
            || t.passed.len() >= voters.len()
            || !voters.ends_with(&t.passed)
        {
            return Err(invalid("markerPriority"));
        }
    }
    Ok(())
}

pub(super) fn validate(game: &Game, s: &Schedule) -> Result<()> {
    let n = game.players.len();
    // These legacy descriptors have a duration but no owning marker.
    // Never expire another turn's effects during this marker's cleanup.
    let temporary = |d: shields::Duration| d != shields::Duration::Game;
    if !s.others.is_empty()
        && (game.layers.iter().any(|l| l.until_end)
            || game
                .replacements
                .iter()
                .any(|r| r.until_end || r.duration.is_some_and(temporary))
            || game.entry.iter().any(|r| r.duration.is_some_and(temporary))
            || game
                .shields
                .iter()
                .any(|s| s.terms.and_then(|t| t.duration).is_none_or(temporary))
            || game.delayed.iter().any(|d| d.each_this_turn))
    {
        return Err(unsupported("807.4", "unboundMarkerDuration"));
    }
    if n < 4
        || game.variant != Variant::Ordinary
        || game.resume_after.is_some()
        || s.others.len() >= streams(n)
        || game.players.iter().any(|p| p.team.is_some())
    {
        return Err(invalid("meleeSetup"));
    }
    let ids: BTreeSet<_> = s.others.iter().map(|t| t.number).chain([s.focus]).collect();
    if ids.len() != s.others.len() + 1
        || ids
            .iter()
            .any(|&id| id == 0 || usize::from(id) > streams(n))
        || s.removals.iter().any(|id| !ids.contains(id))
        || s.deferred.iter().any(|&p| !game.live(p))
        || game.outcome.is_none()
            && (ids.len() != streams(game.apnap().len()) + s.removals.len()
                || !priority_seats(game).contains(&game.priority))
    {
        return Err(invalid("meleeMarkers"));
    }
    validate_stack(game, &game.stack)?;
    let mut active = BTreeSet::from([game.active]);
    let mut waiting = BTreeSet::new();
    if game
        .passed
        .iter()
        .any(|p| !priority_seats(game).contains(p))
    {
        return Err(invalid("markerPriority"));
    }
    for t in &s.others {
        // Under 807.4c a waiting marker can pass onto a player already
        // taking a turn. It is not a second running turn or priority window.
        if t.blocked {
            if !waiting.insert(t.active) {
                return Err(unsupported("807.4d", "multipleWaitingMarkers"));
            }
        } else if !active.insert(t.active) {
            return Err(invalid("markerTurn"));
        }
        saved_turn(game, t, s)?;
    }
    // A passing marker can approach another marker from its right, but
    // cannot start that turn. Departures can subsequently close the gap.
    if game.players.iter().all(|p| !p.lost) {
        if !active.is_disjoint(&waiting) {
            return Err(invalid("markerTurn"));
        }
        active.extend(waiting);
        for (seat, blocked) in s
            .others
            .iter()
            .map(|t| (t.active, t.blocked))
            .chain([(game.active, false)])
        {
            let near = active.iter().any(|&other| {
                other != seat && (usize::from(other) + n - usize::from(seat)) % n < 4
            });
            if blocked != near {
                return Err(invalid("markerSpacing"));
            }
        }
    }
    Ok(())
}
