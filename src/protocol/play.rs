mod automation;
mod bridge;
mod choices;
pub(super) mod mana;
pub(super) mod model;

use super::state::{Nat, ObjectId, Player, State, Zone};
use super::zones::{self, Action as ZoneAction, Placement};
use mana::{Pool, Pools};
use crate::turn::{advance_from, Status};
use model::Snapshot;
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Clone, Copy)]
pub(super) enum Error {
    InvalidState, InvalidTransition, WrongCursor, WrongPlayer, ObjectNotFound,
    IllegalLand, IllegalMana, IllegalCast, IllegalTarget, IllegalPayment, InvalidDiscard,
    PrimitiveFailure,
}

impl Error {
    fn response(self) -> Value {
        let code = match self {
            Self::InvalidState => "invalid_state",
            Self::InvalidTransition => "invalid_transition",
            Self::WrongCursor => "wrong_cursor",
            Self::WrongPlayer => "wrong_player",
            Self::ObjectNotFound => "object_not_found",
            Self::IllegalLand => "illegal_land",
            Self::IllegalMana => "illegal_mana",
            Self::IllegalCast => "illegal_cast",
            Self::IllegalTarget => "illegal_target",
            Self::IllegalPayment => "illegal_payment",
            Self::InvalidDiscard => "invalid_discard",
            Self::PrimitiveFailure => "primitive_failure",
        };
        error_response(code, code)
    }
}

fn error_response(code: &str, message: &str) -> Value {
    json!({"version":3,"status":"error","code":code,"message":message})
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Action {
    Pass { player: Player },
    PlayLand { player: Player, source: ObjectId },
    ActivateMana { player: Player, source: ObjectId },
    RequestCast { player: Player, source: ObjectId },
    CommitCast { player: Player, target: Option<Player>, payment: Pool },
    CancelCast { player: Player },
    Discard { player: Player, cards: Vec<ObjectId> },
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
enum Request {
    Advance { state: Snapshot, fuel: Nat },
    Act { state: Snapshot, fuel: Nat, action: Action },
}

fn trace(events: &mut Vec<Value>, kind: &str, body: Value, rules: &[&str]) {
    events.push(json!({"event":{(kind):body}, "rules":rules}));
}

fn move_card(
    state: &mut Snapshot, source: ObjectId, destination: Zone, controller: Option<Player>,
) -> Result<(ObjectId, Value), Error> {
    let new_id = ObjectId(state.game.next_object_id.clone());
    let event = zones::apply(&mut state.game, ZoneAction::Move {
        source: source.clone(), destination, controller, placement: Placement::Top,
    }).map_err(|_| Error::PrimitiveFailure)?;
    let Value::Object(mut fields) = event else { return Err(Error::InvalidTransition) };
    fields.remove("type");
    state.tapped.retain(|id| *id != source);
    Ok((new_id, Value::Object(fields)))
}

pub(super) fn execute(value: Value) -> Result<Value, Value> {
    let request: Request = super::json_input::typed_request(&value)
        .map_err(|e| error_response("invalid_request", &e.to_string()))?;
    let (mut state, mut fuel, action) = match request {
        Request::Advance { state, fuel } => (state, fuel, None),
        Request::Act { state, fuel, action } => (state, fuel, Some(action)),
    };
    if !state.valid() {
        return Err(Error::InvalidState.response());
    }
    let mut prior = None;
    if let Some(action) = action {
        let mut events = Vec::new();
        state = choices::act(state, action, &mut events).map_err(Error::response)?;
        if !state.valid() { return Err(Error::InvalidTransition.response()); }
        prior = Some(events);
    }
    loop {
        let (core, mut events, stop) = advance_from(state.into_core(), prior, fuel.0.to_bytes_le());
        if let Some(status) = stop {
            let status = match status {
                Status::Suspended => "suspended",
                Status::InputRequired => "inputRequired",
                Status::ChoiceRequired => "choiceRequired",
                Status::GameOver => "gameOver",
            };
            let state = Snapshot::from_core(core);
            return Ok(json!({"version":3,"status":status,"state":state,"events":events}));
        }
        fuel.0 -= 1u8;
        state = automation::tick(core, &mut events).map_err(Error::response)?;
        if !state.valid() { return Err(Error::InvalidTransition.response()); }
        prior = Some(events);
    }
}
