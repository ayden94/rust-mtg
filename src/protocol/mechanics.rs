mod battle;
mod casting;
mod combat;
mod faces;
mod layers;
mod scenario;
mod seating;

use super::state::Nat;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
struct Seat(Nat);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Keyword {
    Haste, Vigilance, Defender, Flying, Reach, Menace, FirstStrike, DoubleStrike, Trample,
    Deathtouch, Indestructible, Lifelink,
}

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Operation { ReplayCombat }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Request {
    #[serde(rename = "operation")]
    _operation: Operation,
    players: Vec<battle::CombatPlayer>,
    active: Seat,
    field: battle::Battlefield,
    next_object_id: Nat,
    #[serde(default)]
    hands: Vec<casting::Spell>,
    #[serde(default)]
    mana: Vec<scenario::SeatPool>,
    #[serde(default)]
    faces: Vec<faces::FacedPermanent>,
    actions: Vec<scenario::Action>,
}

fn error(code: &str, message: impl std::fmt::Display) -> Value {
    json!({"version":6,"status":"error","code":code,"message":message.to_string()})
}

pub(super) fn execute(raw: Value) -> Result<Value, Value> {
    let request: Request = serde_json::from_value(raw).map_err(|reason| error("invalid_request", reason))?;
    if request.players.len() > 8 || request.field.effects.len() > 32
        || request.field.printed.len().saturating_add(request.faces.len()) > 256
        || request.actions.len() > 512 || request.hands.len() > 64 || request.mana.len() > 8
    {
        return Err(error("request_limit", "v6 combat replay exceeds its scenario limits"));
    }
    let mut scenario = scenario::Scenario::start(request.players, request.active, request.field,
        request.next_object_id, request.mana, request.hands, request.faces)
        .map_err(|reason| error("invalid_state", format_args!("{reason:?}")))?;
    let mut events = Vec::new();
    for action in request.actions {
        events.extend(scenario.act(action).map_err(|reason| error("illegal_action", format_args!("{reason:?}")))?);
    }
    let events: Vec<_> = events.iter().map(|event| json!({"event":event,"rules":event.rules()})).collect();
    Ok(json!({"version":6,"status":"scenario","state":scenario,"events":events}))
}
