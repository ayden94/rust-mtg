use super::{end_step, move_card, trace, Error, Nat, Player, Zone};
use super::model::{proof_player, Cursor, Effect, Profile, Recipient, Snapshot, TurnStep as Step};
use crate::life::{apply_delta, LifeState};
use num_bigint::BigInt;
use serde_json::{json, Value};

fn begin(state: &mut Snapshot, events: &mut Vec<Value>) -> Result<(), Error> {
    let step = state.turn.step;
    let active = state.turn.active;
    let extra: &[&str] = match step {
        Step::Untap => &["502.3","502.4"],
        Step::Upkeep => &["503.1"],
        Step::Draw => &["504.1","504.2"],
        Step::PrecombatMain if state.turn.is_first() => &["103.8a","505.1"],
        Step::PrecombatMain | Step::PostcombatMain => &["505.1"],
        Step::BeginningCombat => &["507.2"],
        Step::DeclareAttackers => &["508.1","508.8"],
        Step::EndCombat => &["511.1"],
        Step::EndStep => &["513.1"],
        Step::Cleanup => &["514.1","514.3"],
    };
    let mut rules = vec!["500.1","117.2c"];
    rules.extend_from_slice(extra);
    trace(events, "stepBegan", json!({"turn":state.turn.number,"step":step}), &rules);
    match step {
        Step::Untap => {
            let (untapped, still_tapped): (Vec<_>, Vec<_>) = std::mem::take(&mut state.tapped)
                .into_iter().partition(|id| state.game.objects.iter()
                    .any(|o| o.id == *id && o.controller == Some(active)));
            state.tapped = still_tapped;
            trace(events, "untapped", json!({"objects":untapped}), &["502.3"]);
            end_step(state, events);
        }
        Step::Draw => {
            let source = state.game.objects.iter().find(|o| o.zone == Zone::Library { player: active })
                .map(|o| o.id.clone());
            if let Some(source) = source {
                let (_, moved) = move_card(state, source, Zone::Hand { player: active }, None)?;
                trace(events, "drewCard", json!({"player":active,"move":moved}), &["504.1","400.7"]);
            } else {
                state.failed_draw = Some(active);
                trace(events, "drawFailed", json!({"player":active}), &["504.1","704.5b"]);
            }
            state.cursor = Cursor::CheckSba { player: active, passed: false };
        }
        Step::Cleanup => {
            let excess = state.excess_hand();
            if excess == 0 {
                state.cursor = Cursor::FinishCleanup;
            } else {
                trace(events, "discardRequested", json!({"player":active,"count":excess}), &["514.1"]);
                state.cursor = Cursor::ChooseDiscard { player: active, count: Nat(excess.into()) };
            }
        }
        _ => state.cursor = Cursor::CheckSba { player: active, passed: false },
    }
    Ok(())
}

fn apply_effect(state: &mut Snapshot, player: Player, effect: &Effect) {
    let delta = match effect {
        Effect::GainLife { amount } => BigInt::from(amount.0.clone()),
        Effect::LoseLife { amount } => -BigInt::from(amount.0.clone()),
    };
    let life = &mut state.game.life;
    let checked = match (
        i64::try_from(&life.player_one_life.0),
        i64::try_from(&life.player_two_life.0),
        i64::try_from(&delta),
    ) {
        (Ok(p1), Ok(p2), Ok(delta)) =>
            apply_delta(LifeState { p1, p2 }, proof_player(player), delta),
        _ => None,
    };
    if let Some(checked) = checked {
        life.player_one_life.0 = checked.p1.into();
        life.player_two_life.0 = checked.p2.into();
    } else {
        match player {
            Player::P1 => life.player_one_life.0 += delta,
            Player::P2 => life.player_two_life.0 += delta,
        }
    }
}

fn resolve(state: &mut Snapshot, events: &mut Vec<Value>) -> Result<(), Error> {
    let entry = state.stack.first().ok_or(Error::InvalidTransition)?.clone();
    let object = state.game.objects.iter().find(|o| o.id == entry.object).ok_or(Error::InvalidTransition)?;
    let owner = object.card.owner;
    let controller = object.controller.ok_or(Error::InvalidTransition)?;
    let Some(Profile::LifeSpell { spell }) = state.profile(&object.card.definition_id)
        else { return Err(Error::InvalidTransition) };
    let instructions = spell.instructions.clone();
    for instruction in instructions {
        let player = match instruction.recipient {
            Recipient::Controller => controller,
            Recipient::Target => entry.target.ok_or(Error::InvalidTransition)?,
        };
        apply_effect(state, player, &instruction.effect);
        trace(events, "lifeChanged", json!({"player":player,"effect":instruction.effect}), &["608.2c","704.4"]);
    }
    let (_, moved) = move_card(state, entry.object, Zone::Graveyard { player: owner }, None)?;
    state.stack.remove(0);
    trace(events, "spellResolved", json!({"move":moved}), &["117.4","608.2n","400.7"]);
    state.cursor = Cursor::CheckSba { player: state.turn.active, passed: false };
    Ok(())
}

fn check(state: &mut Snapshot, events: &mut Vec<Value>, priority: Option<(Player, bool)>) {
    let outcome = state.outcome();
    trace(events, "sbaChecked", json!({"outcome":outcome}), &["117.5","704.3","704.5a","704.5b"]);
    if let Some(outcome) = outcome {
        trace(events, "gameEnded", json!({"outcome":outcome}), &["104.3b","104.3c","104.4a"]);
        state.cursor = Cursor::GameOver { outcome };
    } else if let Some((player, passed)) = priority {
        trace(events, "priorityGranted", json!({"player":player,"passed":passed}), &["117.3","117.5"]);
        state.cursor = Cursor::Priority { player, passed };
    } else {
        end_step(state, events);
    }
}

pub(super) fn tick(state: &mut Snapshot, events: &mut Vec<Value>) -> Result<(), Error> {
    match state.cursor {
        Cursor::BeginStep => begin(state, events),
        Cursor::ResolveTop => resolve(state, events),
        Cursor::CheckSba { player, passed } => { check(state, events, Some((player, passed))); Ok(()) }
        Cursor::FinishCleanup => { check(state, events, None); Ok(()) }
        _ => Err(Error::WrongCursor),
    }
}
