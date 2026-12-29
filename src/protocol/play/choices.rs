use super::{end_step, move_card, trace, Action, Error, ObjectId, Player, Zone};
use super::mana::Pool;
use super::model::{proof_player, wire_player, Cursor, Profile, Snapshot, StackEntry};
use crate::progression;
use serde_json::{json, Value};
use std::collections::HashSet;

fn priority(state: &Snapshot, actor: Player) -> Result<bool, Error> {
    match state.cursor {
        Cursor::Priority { player, passed } if player == actor => Ok(passed),
        Cursor::Priority { .. } => Err(Error::WrongPlayer),
        _ => Err(Error::WrongCursor),
    }
}

fn pool(state: &mut Snapshot, player: Player) -> &mut Pool {
    match player {
        Player::P1 => &mut state.mana.p1,
        Player::P2 => &mut state.mana.p2,
    }
}

fn pending_cast(state: &Snapshot, actor: Player) -> Result<(&ObjectId, bool), Error> {
    match &state.cursor {
        Cursor::ChooseCast { player, source, passed } if *player == actor => Ok((source, *passed)),
        Cursor::ChooseCast { .. } => Err(Error::WrongPlayer),
        _ => Err(Error::WrongCursor),
    }
}

pub(super) fn act(state: &mut Snapshot, action: Action, events: &mut Vec<Value>) -> Result<(), Error> {
    match action {
        Action::Pass { player } => {
            let passed = priority(state, player)?;
            trace(events, "priorityPassed", json!({"player":player}), &["117.3d","117.4"]);
            match progression::pass(proof_player(player), passed, state.stack.is_empty()) {
                progression::Pass::HandOff(next) => state.cursor = Cursor::CheckSba {
                    player: wire_player(next), passed: true,
                },
                progression::Pass::Resolve => state.cursor = Cursor::ResolveTop,
                progression::Pass::Advance => end_step(state, events),
            }
        }
        Action::PlayLand { player, source } => {
            priority(state, player)?;
            if state.turn.active != player || !state.turn.step.is_main()
                || !state.stack.is_empty() || state.turn.land_played
            { return Err(Error::IllegalLand); }
            let object = state.game.objects.iter().find(|o| o.id == source).ok_or(Error::ObjectNotFound)?;
            if object.zone != (Zone::Hand { player })
                || !matches!(state.profile(&object.card.definition_id), Some(Profile::BasicLand { .. }))
            { return Err(Error::IllegalLand); }
            let (_, moved) = move_card(state, source, Zone::Battlefield, Some(player))?;
            state.turn.land_played = true;
            state.cursor = Cursor::CheckSba { player, passed: false };
            trace(events, "landPlayed", json!({"player":player,"move":moved}), &["305.1","305.2","400.7"]);
        }
        Action::ActivateMana { player, source } => {
            let cursor = match &state.cursor {
                Cursor::Priority { player: holder, .. } if *holder == player =>
                    Cursor::CheckSba { player, passed: false },
                Cursor::ChooseCast { player: holder, source, .. } if *holder == player =>
                    Cursor::ChooseCast { player, source: source.clone(), passed: false },
                Cursor::Priority { .. } | Cursor::ChooseCast { .. } => return Err(Error::WrongPlayer),
                _ => return Err(Error::WrongCursor),
            };
            let object = state.game.objects.iter().find(|o| o.id == source).ok_or(Error::ObjectNotFound)?;
            let Some(Profile::BasicLand { mana }) = state.profile(&object.card.definition_id)
            else { return Err(Error::IllegalMana) };
            let mana = *mana;
            if object.zone != Zone::Battlefield || object.controller != Some(player) || state.tapped.contains(&source)
            { return Err(Error::IllegalMana); }
            pool(state, player).add_one(mana);
            trace(events, "manaAdded", json!({"player":player,"source":source,"mana":mana}),
                &["117.1d","605.3a","605.3b","106.4"]);
            state.tapped.insert(0, source);
            state.cursor = cursor;
        }
        Action::RequestCast { player, source } => {
            let passed = priority(state, player)?;
            if state.spell_to_cast(player, &source).is_none() {
                return Err(if state.game.objects.iter().any(|o| o.id == source) {
                    Error::IllegalCast
                } else { Error::ObjectNotFound });
            }
            trace(events, "castChoiceRequested", json!({"player":player,"source":source}), &["601.2c","601.2h"]);
            state.cursor = Cursor::ChooseCast { player, source, passed };
        }
        Action::CommitCast { player, target, payment } => {
            let source = pending_cast(state, player)?.0.clone();
            let spell = state.spell_to_cast(player, &source).ok_or(Error::IllegalCast)?;
            if !spell.target.accepts(player, target) { return Err(Error::IllegalTarget); }
            let current = match player { Player::P1 => &state.mana.p1, Player::P2 => &state.mana.p2 };
            let paid = spell.cost.pay(current, &payment).ok_or(Error::IllegalPayment)?;
            let (object, moved) = move_card(state, source, Zone::Stack, Some(player))?;
            *pool(state, player) = paid;
            state.stack.insert(0, StackEntry { object, target });
            state.cursor = Cursor::CheckSba { player, passed: false };
            trace(events, "spellCast", json!({"player":player,"move":moved,"target":target,"payment":payment}),
                &["107.4","601.2","601.2h","601.2i","400.7"]);
        }
        Action::CancelCast { player } => {
            let passed = pending_cast(state, player)?.1;
            state.cursor = Cursor::CheckSba { player, passed };
            trace(events, "castChoiceCancelled", json!({"player":player}), &["601.2c","601.2h"]);
        }
        Action::Discard { player, cards } => {
            let Cursor::ChooseDiscard { player: holder, count } = &state.cursor
                else { return Err(Error::WrongCursor) };
            if player != *holder { return Err(Error::WrongPlayer); }
            let mut unique = HashSet::new();
            if count.0 != cards.len().into() || !cards.iter().all(|id| unique.insert(id)
                && state.game.objects.iter().any(|o| o.id == *id && o.zone == Zone::Hand { player }))
            { return Err(Error::InvalidDiscard); }
            for id in cards {
                let (_, moved) = move_card(state, id, Zone::Graveyard { player }, None)?;
                trace(events, "discarded", json!({"player":player,"move":moved}), &["514.1","404.3","400.7"]);
            }
            state.cursor = Cursor::FinishCleanup;
        }
    }
    Ok(())
}
