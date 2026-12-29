use super::state::{GameObject, ObjectId, Player, State, Zone};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Placement {
    Top,
    Bottom,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub(super) enum Action {
    Move {
        source: ObjectId,
        destination: Zone,
        placement: Placement,
        controller: Option<Player>,
    },
    Shuffle { player: Player, order: Vec<ObjectId> },
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
enum Request {
    Step { state: State, action: Action },
    Replay { state: State, actions: Vec<Action> },
    View { state: State, viewer: Player },
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum TransitionError {
    InvalidState,
    ObjectNotFound,
    InvalidMove,
    InvalidShuffle,
}

impl TransitionError {
    fn response(self, index: Option<usize>) -> Value {
        let (code, message) = match self {
            Self::InvalidState => ("invalid_state", "snapshot violates structural state invariants"),
            Self::ObjectNotFound => ("object_not_found", "object ID is not present in the current state"),
            Self::InvalidMove => ("invalid_move", "unsupported destination, placement or controller"),
            Self::InvalidShuffle => ("invalid_shuffle", "order must contain exactly the target library objects"),
        };
        let mut response = json!({"version":2,"status":"error","code":code,"message":message});
        if let Some(index) = index {
            response["actionIndex"] = json!(index);
        }
        response
    }
}

pub(super) fn valid(state: &State) -> bool {
    let mut ids = HashSet::new();
    let mut cards = HashSet::new();
    state.objects.iter().all(|object| {
        let mut counters = HashSet::new();
        object.id.0 < state.next_object_id
            && ids.insert(&object.id)
            && cards.insert(&object.card.id)
            && object.zone.accepts(object.card.owner, object.controller)
            && !object.card.definition_id.is_empty()
            && !object.card.characteristics.name.is_empty()
            && object.counters.iter().all(|counter| {
                !counter.kind.is_empty() && counter.amount.0.bits() != 0 && counters.insert(&counter.kind)
            })
    })
}

pub(super) fn apply(state: &mut State, action: Action) -> Result<Value, TransitionError> {
    match action {
        Action::Move { source, destination, placement, controller } => {
            let index = state.objects.iter().position(|object| object.id == source)
                .ok_or(TransitionError::ObjectNotFound)?;
            let object = &state.objects[index];
            if object.zone == destination || !destination.accepts(object.card.owner, controller)
                || (matches!(placement, Placement::Bottom) && !matches!(destination, Zone::Library { .. }))
            {
                return Err(TransitionError::InvalidMove);
            }
            let mut object = state.objects.remove(index);
            let event = json!({"type":"moved","oldId":source,"newId":state.next_object_id,
                "cardId":object.card.id,"fromZone":object.zone,"toZone":destination});
            object.id = ObjectId(state.next_object_id.clone());
            let cursor = &mut state.next_object_id.0;
            match u64::try_from(&*cursor).ok().and_then(crate::identity::advance_cursor) {
                Some(next) => *cursor = next.into(),
                None => *cursor += 1u8,
            }
            object.zone = destination;
            object.controller = controller;
            object.counters.clear();
            match placement {
                Placement::Top => state.objects.insert(0, object),
                Placement::Bottom => state.objects.push(object),
            }
            Ok(event)
        }
        Action::Shuffle { player, order } => {
            let library = Zone::Library { player };
            let (selected, rest): (Vec<GameObject>, Vec<GameObject>) =
                std::mem::take(&mut state.objects).into_iter().partition(|object| object.zone == library);
            let mut by_id: HashMap<_, _> = selected.into_iter().map(|object| (object.id.clone(), object)).collect();
            if by_id.len() != order.len() {
                return Err(TransitionError::InvalidShuffle);
            }
            let mut objects = Vec::with_capacity(order.len() + rest.len());
            for id in &order {
                objects.push(by_id.remove(id).ok_or(TransitionError::InvalidShuffle)?);
            }
            objects.extend(rest);
            state.objects = objects;
            Ok(json!({"type":"shuffled","player":player,"order":order}))
        }
    }
}

fn run_actions(mut state: State, actions: Vec<Action>, replay: bool) -> Result<Value, Value> {
    if !valid(&state) {
        return Err(TransitionError::InvalidState.response(replay.then_some(0)));
    }
    let mut events = Vec::with_capacity(actions.len());
    for (index, action) in actions.into_iter().enumerate() {
        events.push(apply(&mut state, action).map_err(|error| error.response(replay.then_some(index)))?);
    }
    Ok(json!({"version":2,"status":"success","state":state,"events":events}))
}

fn view(state: &State, viewer: Player) -> Result<Value, Value> {
    if !valid(state) {
        return Err(TransitionError::InvalidState.response(None));
    }
    let count = |zone| state.objects.iter().filter(|object| object.zone == zone).count();
    let descriptions: Vec<_> = state.objects.iter().filter(|object| object.zone.visible(viewer))
        .map(|o| json!({"id":o.id,"definitionId":o.card.definition_id,"owner":o.card.owner,
            "characteristics":o.card.characteristics,"zone":o.zone,"controller":o.controller,
            "counters":o.counters})).collect();
    Ok(json!({"version":2,"status":"success","view":{
        "life":state.life,
        "playerOneLibrarySize":count(Zone::Library {player:Player::P1}),
        "playerTwoLibrarySize":count(Zone::Library {player:Player::P2}),
        "playerOneHandSize":count(Zone::Hand {player:Player::P1}),
        "playerTwoHandSize":count(Zone::Hand {player:Player::P2}),
        "visibleObjects":descriptions
    }}))
}

pub(super) fn execute(value: Value) -> Result<Value, Value> {
    let request = super::json_input::typed_request(&value).map_err(|err| {
        json!({"version":2,"status":"error","code":"invalid_request","message":err.to_string()})
    })?;
    match request {
        Request::Step { state, action } => run_actions(state, vec![action], false),
        Request::Replay { state, actions } => run_actions(state, actions, true),
        Request::View { state, viewer } => view(&state, viewer),
    }
}
