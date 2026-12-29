use super::{events, trace, triggers, Error};
use super::model::{Continuation, CounterKind, Cursor, Destination, Event, MoveCause, Scenario};
use super::super::state::{Nat, ObjectId, Player, Zone};
use num_bigint::BigInt;
use serde_json::{json, Value};
use std::collections::HashSet;

enum Adjustment {
    Move { object: ObjectId, controller: Player, owner: Player, cause: MoveCause },
    Cancel { object: ObjectId, amount: Nat },
    Cease(ObjectId),
}

impl Adjustment {
    fn object(&self) -> &ObjectId {
        match self { Self::Move { object, .. } | Self::Cancel { object, .. } | Self::Cease(object) => object }
    }
}

fn collect(state: &Scenario) -> Vec<Adjustment> {
    state.game.objects.iter().filter_map(|o| {
        let profile = state.profile(&o.card.definition_id)?;
        let Some(controller) = o.controller else {
            return profile.token.then(|| Adjustment::Cease(o.id.clone()));
        };
        if o.zone != Zone::Battlefield { return None; }
        let plus = CounterKind::PlusOne.count(o);
        let minus = CounterKind::MinusOne.count(o);
        if let Some(base) = &profile.base_toughness {
            let toughness = &base.0 + BigInt::from(plus.0.clone()) - BigInt::from(minus.0.clone());
            if toughness.sign() != num_bigint::Sign::Plus {
                return Some(Adjustment::Move { object: o.id.clone(), controller, owner: o.card.owner,
                    cause: MoveCause::StateBased });
            }
            if !profile.indestructible && BigInt::from(state.marked(&o.id).0) >= toughness {
                return Some(Adjustment::Move { object: o.id.clone(), controller, owner: o.card.owner,
                    cause: MoveCause::Destroy });
            }
        }
        if profile.enchanted.as_ref().is_some_and(|id| !state.creature(id)) {
            return Some(Adjustment::Move { object: o.id.clone(), controller, owner: o.card.owner,
                cause: MoveCause::StateBased });
        }
        let pairs = plus.min(minus);
        (pairs.0.bits() != 0).then(|| Adjustment::Cancel { object: o.id.clone(), amount: pairs })
    }).collect()
}

pub(super) fn pending(state: &Scenario) -> bool { !collect(state).is_empty() }

pub(super) fn settle(state: &mut Scenario, next: Continuation, traces: &mut Vec<Value>) -> Result<(), Error> {
    let adjustments = collect(state);
    let outcome = state.outcome();
    let mut destinations = HashSet::new();
    if !adjustments.iter().all(|a| match a {
        Adjustment::Move { owner, .. } => destinations.insert(*owner),
        Adjustment::Cancel { .. } | Adjustment::Cease(_) => true,
    }) {
        return Err(Error::InvalidTransition);
    }
    if !adjustments.is_empty() {
        let objects: Vec<_> = adjustments.iter().map(Adjustment::object).collect();
        trace(traces, "stateBased", json!({"objects":objects}), &["704.3","704.5"]);
    }
    let before = triggers::potential_sources(state);
    for adjustment in &adjustments {
        match adjustment {
            Adjustment::Move { object, controller, cause, .. } => {
                let result = events::commit(state, Event::Move {
                    object: object.clone(), destination: Destination::OwnerGraveyard,
                    controller: *controller, cause: *cause,
                }, traces)?;
                triggers::register(state, &before, &result, traces)?;
            }
            Adjustment::Cancel { object, amount } => {
                for kind in [CounterKind::PlusOne, CounterKind::MinusOne] {
                    events::commit(state, Event::Counters {
                        object: object.clone(), kind, amount: amount.clone(), remove: true,
                    }, traces)?;
                }
            }
            Adjustment::Cease(id) => {
                state.tapped.retain(|other| other != id);
                state.summoning_sick.retain(|other| other != id);
                state.damage.retain(|mark| &mark.object != id);
                state.game.objects.retain(|object| &object.id != id);
            }
        }
    }
    if let Some(outcome) = outcome {
        trace(traces, "gameEnded", json!({"outcome":outcome}), &["104.3b","104.4a"]);
        state.waiting.clear();
        state.cursor = Cursor::GameOver { outcome };
    } else if !adjustments.is_empty() {
        state.cursor = Cursor::Automatic { next };
    } else {
        triggers::settle(state, next, traces);
    }
    Ok(())
}
