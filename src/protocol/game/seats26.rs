use super::*;
use serde::Serialize;
use std::collections::BTreeSet;

mod admit;
mod markers;
mod movement;
pub(super) use markers::{all_stacks, choose_stack, next_priority, priority_seats, restore_focus};
pub(super) use movement::{depart, finish_turn};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Table {
    Unequal {
        radii: Vec<u8>,
    },
    Emperor {
        emperors: Vec<Seat>,
        #[serde(default)]
        radii: Vec<u8>,
    },
    GrandMelee {
        #[serde(default)]
        markers: Option<markers::Schedule>,
    },
}

fn invalid(reason: &'static str) -> Stop {
    Stop::InvalidState { reason }
}

pub(super) fn emperor(game: &Game) -> bool {
    matches!(game.seats26, Some(Table::Emperor { .. }))
}

pub(super) fn melee(game: &Game) -> bool {
    matches!(game.seats26, Some(Table::GrandMelee { .. }))
}

pub(super) fn turn_participants(game: &Game) -> Vec<usize> {
    if !melee(game) {
        return (0..game.players.len()).collect();
    }
    priority_seats(game).into_iter().map(usize::from).collect()
}

pub(super) fn stack_trigger(tx: &mut Tx, mut frame: Frame, rule: &'static str) -> Result<()> {
    let home = markers::schedule(&tx.game).map(|s| s.focus);
    if home.is_some() && !tx.stack_cause {
        if let Some(selected) = markers::priority_choice(tx, frame.controller)? {
            markers::focus(&mut tx.game, selected)?;
            tx.emit(
                &["807.5b"],
                "triggerMarker",
                json!({"marker":selected,"source":frame.source}),
            );
        }
    }
    if triggers::choose_target(tx, &mut frame)? {
        tx.emit(
            &["603.3", rule],
            "putOnStack",
            json!({"source":frame.source,"controller":frame.controller}),
        );
        if home.is_some() {
            tx.game.passed.clear()
        }
        tx.game.stack.insert(0, frame);
    }
    if let Some(original) = home {
        markers::focus(&mut tx.game, original)?
    }
    Ok(())
}

pub(super) fn radii(game: &Game) -> Option<&[u8]> {
    match &game.seats26 {
        Some(Table::Unequal { radii } | Table::Emperor { radii, .. }) => Some(radii),
        _ => None,
    }
}

fn emperor_ranges(game: &Game, emperors: &[Seat]) -> Result<Vec<u8>> {
    let n = game.players.len();
    let teams = emperors.len();
    if game.variant != Variant::Teams || teams < 2 || n < 3 * teams || !n.is_multiple_of(teams) {
        return Err(invalid("emperorTeams"));
    }
    let width = n / teams;
    let mut seen = BTreeSet::new();
    let mut radii = vec![0; n];
    for &seat in emperors {
        let p = game.player(seat)?;
        if p.team.is_none() || !seen.insert(p.team) {
            return Err(invalid("emperorSeats"));
        }
        let middle = usize::from(seat);
        let right = (width - 1) / 2;
        for offset in 0..width {
            let i = (middle + n - right + offset) % n;
            let member = &game.players[i];
            if member.team != p.team || p.lost && !member.lost {
                return Err(invalid("emperorSeating"));
            }
            // Equal contiguous blocks: the nearest enemy general is past
            // the nearer edge; the emperor must see past both edges.
            let distance = if i == middle {
                width - right
            } else {
                (offset + 1).min(width - offset)
            };
            radii[i] = u8::try_from(distance).map_err(|_| capacity())?;
        }
    }
    Ok(radii)
}

pub(super) fn prepare(game: &mut Game) -> Result<()> {
    if game.seats26.is_none() {
        return Ok(());
    }
    if !(3..=MAX_SEATS).contains(&game.players.len()) || game.range.is_some_and(|r| r != 1) {
        return Err(invalid("seatProfile"));
    }
    game.range = Some(1);
    if let Some(Table::Emperor { emperors, radii }) = &game.seats26 {
        let derived = emperor_ranges(game, emperors)?;
        if radii.is_empty() {
            if let Some(Table::Emperor { radii, .. }) = &mut game.seats26 {
                *radii = derived;
            }
        }
    }
    if matches!(game.seats26, Some(Table::GrandMelee { markers: None })) {
        markers::open(game)?;
    }
    Ok(())
}

pub(super) fn validate(game: &Game) -> Result<()> {
    if game
        .players
        .iter()
        .any(|p| p.drew_game && (!p.lost || game.seats26.is_none()))
    {
        return Err(invalid("drawDeparture"));
    }
    let Some(table) = &game.seats26 else {
        return Ok(());
    };
    if game.range != Some(1) || game.players.len() < 3 {
        return Err(invalid("seatProfile"));
    }
    match table {
        Table::Unequal { radii } => {
            if radii.len() != game.players.len() {
                return Err(invalid("seatRadii"));
            }
        }
        Table::Emperor { emperors, radii } => {
            if *radii != emperor_ranges(game, emperors)?
                || game.turn == 1 && !emperors.contains(&game.active)
            {
                return Err(invalid("emperorStartOrRange"));
            }
        }
        Table::GrandMelee { markers } => admit::validate(
            game,
            markers.as_ref().ok_or_else(|| invalid("missingMarkers"))?,
        )?,
    }
    Ok(())
}

pub(super) fn expand_departure(tx: &mut Tx, seats: &[Seat], draw: bool) -> Result<Vec<Seat>> {
    let mut batch = seats.to_vec();
    if let Some(Table::Emperor { emperors, .. }) = &tx.game.seats26 {
        for &e in emperors.iter().filter(|s| seats.contains(s)) {
            let team = tx.game.player(e)?.team;
            for p in tx.game.apnap() {
                if tx.game.player(p)?.team == team && !batch.contains(&p) {
                    batch.push(p);
                }
            }
        }
        if emperors.iter().any(|e| seats.contains(e)) {
            tx.emit(
                if draw {
                    &["104.4h", "809.5c"]
                } else {
                    &["104.3i", "809.5b"]
                },
                if draw { "emperorDraw" } else { "emperorLoss" },
                json!({"players":batch}),
            );
        }
    }
    Ok(batch)
}

pub(super) fn adjacent(game: &Game, actor: Seat, defender: Seat) -> bool {
    if !melee(game) && !emperor(game) {
        return true;
    }
    game.next(actor).is_ok_and(|s| s == defender)
        || emperor(game) && game.next(defender).is_ok_and(|s| s == actor)
}

pub(super) fn local(tx: &Tx, field: &[Object], (observer, event): (Seat, &Occurrence)) -> bool {
    let game = &tx.game;
    if game.seats26.is_none() {
        return true;
    }
    let visible = |id| {
        field
            .iter()
            .find(|o| o.id == id)
            .is_none_or(|o| range::reaches_object(game, observer, o))
    };
    range::in_range(game, observer, event.actor)
        && tx
            .damage_recipient
            .is_none_or(|p| range::in_range(game, observer, p))
        && (event.event == Signal::GainLife || event.object.is_none_or(visible))
        && event.related.is_none_or(visible)
}
