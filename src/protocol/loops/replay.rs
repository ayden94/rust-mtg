use super::{combo, Action, Nat, Player, Scenario, Stop};
use serde::Serialize;
use serde_json::Value;
use super::Growth;
use crate::loop_certificate::{authorize, record, Boundary};

#[derive(Serialize)]
pub(super) struct Decision {
    pub(super) actor: Player,
    pub(super) action: Action,
}

pub(super) struct Replay {
    pub(super) state: Scenario,
    pub(super) decisions: Vec<Decision>,
    pub(super) events: Vec<Value>,
}

pub(super) fn step(state: Scenario, action: &Action, fuel: &Nat) -> Result<Replay, Stop> {
    let permit = authorize(combo::priority(&state), action,
        matches!(action, Action::Activate { .. } | Action::Pass { .. }))?;
    let acted = combo::run(state, fuel.clone(), Some(action.clone())).map(|(after, events)| {
        let boundary = match combo::status(&after) {
            "inputRequired" => Boundary::Priority,
            "suspended" => Boundary::Suspended,
            "choiceRequired" => Boundary::Choice,
            _ => Boundary::End,
        };
        (after, events, boundary)
    });
    let (actor, action, state, events) = record(permit, acted)?;
    Ok(Replay { state, decisions: vec![Decision { actor, action: action.clone() }], events })
}

pub(super) fn segment(state: Scenario, actions: &[Action], fuel: &Nat) -> Result<Replay, Stop> {
    guarded(state, actions, fuel, None)
}

pub(super) fn guarded(
    mut state: Scenario, actions: &[Action], fuel: &Nat, growth: Option<&Growth>,
) -> Result<Replay, Stop> {
    let mut decisions = Vec::with_capacity(actions.len());
    let mut events = Vec::new();
    for action in actions {
        if growth.is_some_and(|growth| !growth.guard(&state, action)) {
            return Err(Stop::NoInvariant);
        }
        let round = step(state, action, fuel)?;
        decisions.extend(round.decisions);
        events.extend(round.events);
        state = round.state;
    }
    Ok(Replay { state, decisions, events })
}

pub(super) fn repeated(
    mut state: Scenario, actions: &[Action], fuel: &Nat, mut rounds: Nat,
) -> Result<Scenario, Stop> {
    while rounds.0.bits() != 0 {
        state = segment(state, actions, fuel)?.state;
        rounds.0 -= 1u8;
    }
    Ok(state)
}
