use super::state::{
    CardId, Characteristics, Counter, GameObject, Nat, ObjectId, PhysicalCard, Player, State, Zone,
};
use crate::zone_kernel::{self as kernel, Place};
use num_bigint::BigUint;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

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

type Board = kernel::Board<(String, Characteristics), Counter>;

fn is_one(player: Player) -> bool {
    player == Player::P1
}

fn player(one: bool) -> Player {
    if one { Player::P1 } else { Player::P2 }
}

fn place(zone: Zone) -> Place {
    match zone {
        Zone::Library { player } => Place::Library(is_one(player)),
        Zone::Hand { player } => Place::Hand(is_one(player)),
        Zone::Graveyard { player } => Place::Graveyard(is_one(player)),
        Zone::Battlefield => Place::Battlefield,
        Zone::Stack => Place::Stack,
        Zone::Exile => Place::Exile,
        Zone::Command => Place::Command,
    }
}

fn zone(place: Place) -> Zone {
    match place {
        Place::Library(p) => Zone::Library { player: player(p) },
        Place::Hand(p) => Zone::Hand { player: player(p) },
        Place::Graveyard(p) => Zone::Graveyard { player: player(p) },
        Place::Battlefield => Zone::Battlefield,
        Place::Stack => Zone::Stack,
        Place::Exile => Zone::Exile,
        Place::Command => Zone::Command,
    }
}

fn limbs(id: &Nat) -> kernel::Id {
    id.0.to_u32_digits()
}

fn nat(id: &[u32]) -> Nat {
    Nat(BigUint::from_slice(id))
}

fn board(cursor: &Nat, objects: Vec<GameObject>) -> Board {
    Board {
        cursor: limbs(cursor),
        objects: objects.into_iter().map(|o| kernel::Object {
            id: limbs(&o.id.0),
            card: kernel::Card {
                id: limbs(&o.card.id.0),
                owner: is_one(o.card.owner),
                payload: (o.card.definition_id, o.card.characteristics),
            },
            zone: place(o.zone),
            controller: o.controller.map(is_one),
            counters: o.counters,
        }).collect(),
    }
}

fn install(state: &mut State, after: Board) {
    state.next_object_id = nat(&after.cursor);
    state.objects = after.objects.into_iter().map(|o| GameObject {
        id: ObjectId(nat(&o.id)),
        card: PhysicalCard {
            id: CardId(nat(&o.card.id)),
            owner: player(o.card.owner),
            definition_id: o.card.payload.0,
            characteristics: o.card.payload.1,
        },
        zone: zone(o.zone),
        controller: o.controller.map(player),
        counters: o.counters,
    }).collect();
}

fn command(action: Action) -> kernel::Action {
    match action {
        Action::Move { source, destination, placement, controller } => kernel::Action::Move(kernel::Move {
            source: limbs(&source.0),
            destination: place(destination),
            bottom: matches!(placement, Placement::Bottom),
            controller: controller.map(is_one),
        }),
        Action::Shuffle { player, order } => kernel::Action::Shuffle(
            is_one(player), order.iter().map(|id| limbs(&id.0)).collect(),
        ),
    }
}

fn event(event: kernel::Event<'_>) -> Value {
    match event {
        kernel::Event::Moved(e) => json!({
            "type":"moved","oldId":nat(&e.old_id),"newId":nat(&e.new_id),
            "cardId":nat(&e.card_id),"fromZone":zone(e.from),"toZone":zone(e.to)
        }),
        kernel::Event::Shuffled(p, ids) => json!({
            "type":"shuffled","player":player(p),"order":ids.iter().map(|id| nat(id)).collect::<Vec<_>>()
        }),
    }
}

fn transition_error(reason: kernel::Error) -> TransitionError {
    match reason {
        kernel::Error::Missing => TransitionError::ObjectNotFound,
        kernel::Error::Illegal => TransitionError::InvalidMove,
        kernel::Error::BadOrder => TransitionError::InvalidShuffle,
    }
}

pub(super) fn apply(state: &mut State, action: Action) -> Result<Value, TransitionError> {
    if !valid(state) {
        return Err(TransitionError::InvalidState);
    }
    match command(action) {
        kernel::Action::Move(m) => {
            let mut current = board(&state.next_object_id, std::mem::take(&mut state.objects));
            let result = kernel::move_one(&mut current, &m);
            install(state, current);
            result.map(|e| event(kernel::Event::Moved(e))).map_err(transition_error)
        }
        kernel::Action::Shuffle(p, order) => {
            let current = board(&state.next_object_id, state.objects.clone());
            let after = kernel::shuffle(current, p, &order).map_err(transition_error)?;
            install(state, after);
            Ok(event(kernel::Event::Shuffled(p, &order)))
        }
    }
}

fn run_actions(mut state: State, actions: Vec<Action>, replay: bool) -> Result<Value, Value> {
    if !valid(&state) {
        return Err(TransitionError::InvalidState.response(replay.then_some(0)));
    }
    let actions: Vec<_> = actions.into_iter().map(command).collect();
    let current = board(&state.next_object_id, std::mem::take(&mut state.objects));
    let result = kernel::replay(state.life, current, &actions).map_err(|failure| {
        transition_error(failure.reason).response(replay.then_some(failure.index))
    })?;
    state.life = result.life;
    install(&mut state, result.board);
    let events: Vec<_> = result.events.into_iter().map(event).collect();
    Ok(json!({"version":2,"status":"success","state":state,"events":events}))
}

fn view(state: State, viewer: Player) -> Result<Value, Value> {
    if !valid(&state) {
        return Err(TransitionError::InvalidState.response(None));
    }
    let current = board(&state.next_object_id, state.objects);
    let count = |zone| kernel::count(&current.objects, zone);
    let descriptions: Vec<_> = kernel::descriptions(&current.objects, is_one(viewer))
        .into_iter().map(|o| {
            debug_assert!(zone(o.zone).visible(viewer));
            json!({"id":nat(o.id),"definitionId":o.payload.0,"owner":player(o.owner),
                "characteristics":o.payload.1,"zone":zone(o.zone),"controller":o.controller.map(player),
                "counters":o.counters})
        }).collect();
    Ok(json!({"version":2,"status":"success","view":{
        "life":state.life,
        "playerOneLibrarySize":count(Place::Library(true)),
        "playerTwoLibrarySize":count(Place::Library(false)),
        "playerOneHandSize":count(Place::Hand(true)),
        "playerTwoHandSize":count(Place::Hand(false)),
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
        Request::View { state, viewer } => view(state, viewer),
    }
}
