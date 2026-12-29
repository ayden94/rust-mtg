use super::{bridge, move_card, trace, Error, Nat, Zone};
use crate::turn;
use super::model::{Cursor, Profile, Recipient, Snapshot, TurnStep as Step};
use serde_json::{json, Value};

fn begin(mut snapshot: Snapshot, events: &mut Vec<Value>) -> Result<Snapshot, Error> {
    let state = &mut snapshot;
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
            return Ok(bridge::emit(turn::end_step(snapshot.into_core(), Vec::new()), events));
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
    Ok(snapshot)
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
        instruction.effect.apply(&mut state.game.life, player);
        trace(events, "lifeChanged", json!({"player":player,"effect":instruction.effect}), &["608.2c","704.4"]);
    }
    let (_, moved) = move_card(state, entry.object, Zone::Graveyard { player: owner }, None)?;
    state.stack.remove(0);
    trace(events, "spellResolved", json!({"move":moved}), &["117.4","608.2n","400.7"]);
    state.cursor = Cursor::CheckSba { player: state.turn.active, passed: false };
    Ok(())
}

pub(super) fn tick(state: bridge::Core, events: &mut Vec<Value>) -> Result<Snapshot, Error> {
    match state.cursor {
        turn::Cursor::BeginStep => begin(Snapshot::from_core(state), events),
        turn::Cursor::ResolveTop => {
            let mut snapshot = Snapshot::from_core(state);
            resolve(&mut snapshot, events)?;
            Ok(snapshot)
        }
        turn::Cursor::CheckSba(player, passed) =>
            Ok(bridge::emit(turn::check_sba(state, Some((player, passed))), events)),
        turn::Cursor::FinishCleanup => Ok(bridge::emit(turn::check_sba(state, None), events)),
        _ => Err(Error::WrongCursor),
    }
}
