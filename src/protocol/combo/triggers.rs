use super::{events::Committed, trace, Error};
use super::model::{Continuation, Context, Cursor, DeathOrigin, Destination, Event, Frame,
    Input, Origin, Scenario, TriggerPattern, Victim};
use super::super::state::{GameObject, Nat, Player, Zone};
use serde_json::{json, Value};

pub(super) fn potential_sources(state: &Scenario) -> Vec<GameObject> {
    state.game.objects.iter().filter(|o| o.zone == Zone::Battlefield
        && state.profile(&o.card.definition_id).is_some_and(|p| !p.triggered.is_empty()))
        .cloned().collect()
}

pub(super) fn register(
    state: &mut Scenario, before: &[GameObject], result: &Committed, traces: &mut Vec<Value>,
) -> Result<(), Error> {
    let fresh = match result.event {
        Event::Token { .. } => state.game.objects.first().map(|o| o.id.clone()),
        Event::Move { destination: Destination::Battlefield, .. } if !result.movement.is_null() =>
            Some(serde_json::from_value(result.movement["newId"].clone()).map_err(|_| Error::InvalidTransition)?),
        _ => None,
    };
    let sources = if fresh.is_some() { potential_sources(state) } else { Vec::new() };
    let sources = if fresh.is_some() { sources.as_slice() } else { before };
    let mut frames = Vec::new();
    for source in sources {
        let (Some(controller), Some(profile)) = (source.controller, state.profile(&source.card.definition_id))
            else { continue };
        for (index, trigger) in profile.triggered.iter().enumerate() {
            let matches = match (trigger.event, &result.event) {
                (TriggerPattern::DamageToSource, Event::Damage { victim: Victim::Permanent { id }, amount, .. }) =>
                    *id == source.id && amount.0.bits() != 0,
                (TriggerPattern::SourceDies, Event::Move { object, destination: Destination::OwnerGraveyard, .. }) =>
                    *object == source.id && source.zone == Zone::Battlefield,
                (TriggerPattern::OtherCreatureEnters, _) =>
                    fresh.as_ref().is_some_and(|id| *id != source.id && state.creature(id)),
                _ => false,
            };
            if !matches { continue; }
            let death = if trigger.event == TriggerPattern::SourceDies {
                Some(DeathOrigin {
                    graveyard_object: serde_json::from_value(result.movement["newId"].clone())
                        .map_err(|_| Error::InvalidTransition)?,
                    card: source.card.id.clone(), counters: source.counters.clone(),
                })
            } else { None };
            let amount = match &result.event { Event::Damage { amount, .. } => amount.clone(), _ => Nat::default() };
            let frame = Frame { origin: Origin::Triggered { definition: profile.definition_id.clone(), index: Nat(index.into()) },
                context: Context { source: source.id.clone(), controller, target: None, event_amount: amount, death } };
            let rules: &[&str] = if frame.context.death.is_some() {
                &["603.2","603.3a","603.6","400.7e","603.6c"]
            } else { &["603.2","603.3a","603.6"] };
            trace(traces, "triggered", json!({"frame":frame}), rules);
            frames.push(frame);
        }
    }
    state.waiting.extend(frames);
    Ok(())
}

pub(super) fn group(state: &Scenario, actor: Player) -> Vec<&Frame> {
    state.waiting.iter().filter(|frame| frame.context.controller == actor).collect()
}

pub(super) fn next_group(state: &Scenario) -> (Player, Vec<&Frame>) {
    let active = group(state, state.active);
    if active.is_empty() { (state.active.other(), group(state, state.active.other())) }
    else { (state.active, active) }
}

pub(super) fn push(
    state: &mut Scenario, next: Continuation, actor: Player, bottom_to_top: Vec<Frame>, traces: &mut Vec<Value>,
) {
    for frame in bottom_to_top {
        trace(traces, "putOnStack", json!({"frame":frame}), &["603.3","603.3b"]);
        state.stack.insert(0, frame);
    }
    state.waiting.retain(|frame| frame.context.controller != actor);
    state.cursor = Cursor::Automatic { next };
}

pub(super) fn settle(state: &mut Scenario, next: Continuation, traces: &mut Vec<Value>) {
    let (actor, waiting) = next_group(state);
    match waiting.as_slice() {
        [] => {
            trace(traces, "priority", json!({"player":next.priority}), &["117.3","117.5"]);
            state.cursor = Cursor::Priority { player: next.priority, passed: next.passed };
        }
        [frame] => push(state, next, actor, vec![(*frame).clone()], traces),
        _ => {
            let input = Input::OrderTriggers { actor, count: Nat(waiting.len().into()) };
            trace(traces, "choice", json!({"input":input}), &["101.4","603.3b"]);
            state.cursor = Cursor::Choose { input, next };
        }
    }
}
