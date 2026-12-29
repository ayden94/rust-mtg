mod events;
pub(super) mod model;
pub(super) mod reserve;
mod sba;
mod triggers;
mod validity;

use super::{play::{mana::{Pool, Pools}, model::{proof_player, wire_player}}, state::{Nat, ObjectId, Player}};
use crate::{combo_runner::{self, Phase}, progression};
use model::{Context, Continuation, Cursor, Destination, Event, Frame, Input, MoveCause, Origin, RuleRef, Scenario, Task};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Error {
    InvalidState, WrongCursor, WrongPlayer, InvalidChoice, IllegalAbility,
    IllegalCost, IllegalTarget, InvalidTransition, Primitive { error: super::zones::TransitionError },
}

impl Error {
    fn response(self) -> Value {
        let code = match self {
            Self::InvalidState => "invalid_state",
            Self::WrongCursor => "wrong_cursor",
            Self::WrongPlayer => "wrong_player",
            Self::InvalidChoice => "invalid_choice",
            Self::IllegalAbility => "illegal_ability",
            Self::IllegalCost => "illegal_cost",
            Self::IllegalTarget => "illegal_target",
            Self::InvalidTransition => "invalid_transition",
            Self::Primitive { .. } => "primitive_failure",
        };
        response(code, code)
    }
}

fn response(code: &str, message: &str) -> Value {
    json!({"version":4,"status":"error","code":code,"message":message})
}

fn trace(events: &mut Vec<Value>, kind: &str, body: Value, rules: &[&str]) {
    events.push(json!({"event":{(kind):body},"rules":rules}));
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Action {
    Pass { actor: Player },
    Activate { actor: Player, source: ObjectId, index: Nat, target: Option<ObjectId>, payment: Box<Pool> },
    ChooseReplacement { actor: Player, rule: RuleRef },
    ChooseOptional { actor: Player, take: bool },
    OrderTriggers { actor: Player, #[serde(rename = "bottomToTop")] bottom_to_top: Vec<Nat> },
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
enum Request {
    Advance { state: Scenario, fuel: Nat },
    Act { state: Scenario, fuel: Nat, action: Action },
}

fn check_holder(holder: Player, actor: Player) -> Result<(), Error> {
    if actor == holder { Ok(()) } else { Err(Error::WrongPlayer) }
}

fn activate(state: &mut Scenario, action: Action, traces: &mut Vec<Value>) -> Result<(), Error> {
    let Action::Activate { actor, source, index, target, payment } = action
        else { return Err(Error::WrongCursor) };
    let Cursor::Priority { player, .. } = state.cursor else { return Err(Error::WrongCursor) };
    check_holder(player, actor)?;
    let (object, profile) = state.permanent(&source).ok_or(Error::IllegalAbility)?;
    if object.controller != Some(actor) { return Err(Error::IllegalAbility); }
    let ability = usize::try_from(&index.0).ok().and_then(|i| profile.activated.get(i))
        .ok_or(Error::IllegalAbility)?;
    if !ability.target.accepts(state, target.as_ref()) { return Err(Error::IllegalTarget); }
    let pool = match actor { Player::P1 => &state.mana.p1, Player::P2 => &state.mana.p2 };
    let paid = ability.cost.mana.pay(pool, &payment).ok_or(Error::IllegalCost)?;
    if ability.cost.tap && (state.tapped.contains(&source) || state.summoning_sick.contains(&source)) {
        return Err(Error::IllegalCost);
    }
    let frame = Frame {
        origin: Origin::Activated { definition: profile.definition_id.clone(), index },
        context: Context { source: source.clone(), controller: actor, target, event_amount: Nat::default(), death: None },
    };
    let mut tasks = Vec::new();
    if ability.cost.tap {
        tasks.push(Task::Propose { event: Event::Tapped { object: source.clone(), tap: true }, applied: Vec::new() });
    }
    if let Some((kind, amount)) = &ability.cost.counters {
        tasks.push(Task::Propose { event: Event::Counters {
            object: source.clone(), kind: *kind, amount: amount.clone(), remove: false,
        }, applied: Vec::new() });
    }
    if ability.cost.sacrifice {
        tasks.push(Task::Propose { event: Event::Move {
            object: source, destination: Destination::OwnerGraveyard, controller: actor,
            cause: MoveCause::Sacrifice,
        }, applied: Vec::new() });
    }
    if ability.is_mana() {
        trace(traces, "manaAbility", json!({"frame":frame}), &["605.1a","605.3b"]);
        tasks.push(Task::Execute { frame, instruction: Nat::default(), tapped_for_mana: ability.cost.tap });
    } else {
        trace(traces, "activated", json!({"frame":frame}), &["602.2a","602.2b"]);
        trace(traces, "putOnStack", json!({"frame":frame}), &["602.2a"]);
        state.stack.insert(0, frame);
    }
    state.cursor = Cursor::Automatic { next: Continuation { priority: actor, passed: false, tasks } };
    match actor { Player::P1 => state.mana.p1 = paid, Player::P2 => state.mana.p2 = paid }
    Ok(())
}

fn action(state: &mut Scenario, command: Action, traces: &mut Vec<Value>) -> Result<(), Error> {
    match command {
        Action::Activate { .. } => activate(state, command, traces),
        Action::Pass { actor } => {
            let Cursor::Priority { player, passed } = state.cursor else { return Err(Error::WrongCursor) };
            check_holder(player, actor)?;
            trace(traces, "passed", json!({"player":actor}), &["117.3d","117.4"]);
            state.cursor = match progression::pass(proof_player(actor), passed, state.stack.is_empty()) {
                progression::Pass::HandOff(next) => Cursor::Automatic {
                    next: Continuation { priority: wire_player(next), passed: true, tasks: Vec::new() },
                },
                progression::Pass::Advance => {
                    state.mana = Pools::default();
                    traces.push(json!({"event":"stepEnded","rules":["106.4","500.2"]}));
                    Cursor::StepEnded
                }
                progression::Pass::Resolve => {
                    let frame = state.stack.remove(0);
                    let target = state.target_rule(&frame).ok_or(Error::InvalidTransition)?;
                    let tasks = if target.accepts(state, frame.context.target.as_ref()) {
                        vec![Task::Execute { frame, instruction: Nat::default(), tapped_for_mana: false }]
                    } else {
                        trace(traces, "illegalTarget", json!({"frame":frame}), &["608.2b"]);
                        Vec::new()
                    };
                    Cursor::Automatic { next: Continuation { priority: state.active, passed: false, tasks } }
                }
            };
            Ok(())
        }
        Action::ChooseReplacement { actor, rule } => {
            let Cursor::Choose { input: Input::Replacement { actor: holder, options }, next } = &state.cursor
                else { return Err(Error::WrongCursor) };
            check_holder(*holder, actor)?;
            if !options.contains(&rule) { return Err(Error::InvalidChoice); }
            let mut next = next.clone();
            let Some(Task::Propose { event, applied }) = next.tasks.first().cloned()
                else { return Err(Error::InvalidTransition) };
            next.tasks.remove(0);
            let choice = events::applicable(state, &event, &applied).into_iter()
                .find(|(reference, _)| *reference == rule).ok_or(Error::InvalidChoice)?;
            state.cursor = events::replace(next, applied, event, choice, traces);
            Ok(())
        }
        Action::ChooseOptional { actor, take } => {
            let Cursor::Choose { input: Input::Optional { actor: holder, frame, instruction }, next } = &state.cursor
                else { return Err(Error::WrongCursor) };
            check_holder(*holder, actor)?;
            let mut next = next.clone();
            if take {
                let index = usize::try_from(&instruction.0).map_err(|_| Error::InvalidTransition)?;
                let effect = &state.program(frame).and_then(|program| program.get(index))
                    .ok_or(Error::InvalidTransition)?.effect;
                next.tasks.insert(0, Task::Propose {
                    event: events::propose(effect, &frame.context, false), applied: Vec::new(),
                });
            }
            state.cursor = Cursor::Automatic { next };
            Ok(())
        }
        Action::OrderTriggers { actor, bottom_to_top } => {
            let Cursor::Choose { input: Input::OrderTriggers { actor: holder, count }, next } = &state.cursor
                else { return Err(Error::WrongCursor) };
            check_holder(*holder, actor)?;
            let group = triggers::group(state, actor);
            if count.0 != bottom_to_top.len().into() || group.len() != bottom_to_top.len() {
                return Err(Error::InvalidChoice);
            }
            let mut seen = HashSet::new();
            let mut frames = Vec::with_capacity(group.len());
            for position in bottom_to_top {
                let index = usize::try_from(&position.0).map_err(|_| Error::InvalidChoice)?;
                if !seen.insert(index) { return Err(Error::InvalidChoice); }
                frames.push((*group.get(index).ok_or(Error::InvalidChoice)?).clone());
            }
            triggers::push(state, next.clone(), actor, frames, traces);
            Ok(())
        }
    }
}

fn tick(state: &mut Scenario, traces: &mut Vec<Value>) -> Result<(), Error> {
    let Cursor::Automatic { mut next } = std::mem::replace(&mut state.cursor, Cursor::StepEnded)
        else { return Err(Error::WrongCursor) };
    if next.tasks.is_empty() {
        return sba::settle(state, next, traces);
    }
    match next.tasks.remove(0) {
        Task::Propose { event, applied } => events::process(state, next, event, applied, traces),
        Task::Execute { frame, instruction, tapped_for_mana } => {
            let effects = state.program(&frame).ok_or(Error::InvalidTransition)?;
            let index = usize::try_from(&instruction.0).map_err(|_| Error::InvalidTransition)?;
            let Some(effect) = effects.get(index) else {
                trace(traces, "resolved", json!({"frame":frame}), &["117.4","608.2c"]);
                state.cursor = Cursor::Automatic { next };
                return Ok(());
            };
            next.tasks.insert(0, Task::Execute {
                frame: frame.clone(), instruction: Nat(&instruction.0 + 1u8), tapped_for_mana,
            });
            state.cursor = if !state.condition(&frame.context, &effect.condition) {
                Cursor::Automatic { next }
            } else if effect.optional {
                let input = Input::Optional { actor: frame.context.controller, frame: Box::new(frame), instruction };
                trace(traces, "choice", json!({"input":input}), &["608.2d"]);
                Cursor::Choose { input, next }
            } else {
                next.tasks.insert(0, Task::Propose {
                    event: events::propose(&effect.effect, &frame.context, tapped_for_mana), applied: Vec::new(),
                });
                Cursor::Automatic { next }
            };
            Ok(())
        }
    }
}

pub(super) fn execute(raw: Value) -> Result<Value, Value> {
    let request: Request = super::json_input::typed_request(&raw)
        .map_err(|err| response("invalid_request", &err.to_string()))?;
    let (state, fuel, command) = match request {
        Request::Advance { state, fuel } => (state, fuel, None),
        Request::Act { state, fuel, action } => (state, fuel, Some(action)),
    };
    let (state, events) = run(state, fuel, command).map_err(Error::response)?;
    Ok(json!({"version":4,"status":status(&state),"state":state,"events":events}))
}

pub(super) fn status(state: &Scenario) -> &'static str {
    state.cursor.status()
}

pub(super) fn priority(state: &Scenario) -> Option<Player> {
    match state.cursor {
        Cursor::Priority { player, .. } => Some(player),
        _ => None,
    }
}

pub(super) fn is_valid(state: &Scenario) -> bool { validity::validate(state).is_ok() }

pub(super) fn cannot_activate(state: &Scenario, id: &ObjectId) -> bool {
    state.permanent(id).is_some_and(|(_, profile)| {
        let taps: Vec<_> = profile.activated.iter().map(|ability| ability.cost.tap).collect();
        crate::loop_certificate::cannot_activate(&taps, state.tapped.contains(id),
            state.creature(id), state.summoning_sick.contains(id))
    })
}

pub(super) fn has_potential_intervention(state: &Scenario) -> bool {
    use super::state::Zone;
    state.game.objects.iter().any(|o| o.zone == Zone::Battlefield && !cannot_activate(state, &o.id))
}

type Board = combo_runner::State<Scenario, Pools, Vec<model::DamageMark>>;
type Run = Result<(Board, Vec<Value>), Error>;

// The unverified representation boundary: extract resources rather than
// keeping a second copy visible to the checked transition callbacks.
fn unpack(mut body: Scenario) -> Board {
    Board {
        phase: match body.cursor {
            Cursor::Priority { .. } => Phase::Priority,
            Cursor::Automatic { .. } => Phase::Automatic,
            Cursor::StepEnded => Phase::StepEnded,
            Cursor::Choose { .. } | Cursor::GameOver { .. } => Phase::Stopped,
        },
        mana: std::mem::take(&mut body.mana),
        damage: std::mem::take(&mut body.damage),
        body,
    }
}

fn pack(board: Board) -> Scenario {
    Scenario { mana: board.mana, damage: board.damage, ..board.body }
}

fn checked_tick(board: Board) -> Run {
    let mut state = pack(board);
    let mut events = Vec::new();
    tick(&mut state, &mut events)?;
    validity::validate(&state).map_err(|_| Error::InvalidTransition)?;
    Ok((unpack(state), events))
}

fn core(mut state: Scenario, fuel: Nat, command: Option<Action>) -> Run {
    validity::validate(&state)?;
    let mut events = Vec::new();
    if let Some(command) = command {
        action(&mut state, command, &mut events)?;
        validity::validate(&state).map_err(|_| Error::InvalidTransition)?;
    }
    combo_runner::continue_from(Ok((unpack(state), events)), fuel.0.to_bytes_le(), checked_tick)
}

pub(super) fn run(
    state: Scenario, fuel: Nat, command: Option<Action>,
) -> Result<(Scenario, Vec<Value>), Error> {
    let (board, events) = if let Some(command) = command {
        let protected = reserve::protected(&state);
        let payment = reserve::demand(&command);
        combo_runner::reserve::perform(
            unpack(state),
            |mana| reserve::split_mana(mana, &payment),
            |damage| reserve::split_damage(damage, protected),
            |board| core(pack(board), fuel, Some(command)),
            |mana, bank| mana.plus(&bank),
            reserve::restore_damage,
        )?
    } else {
        core(state, fuel, None)?
    };
    Ok((pack(board), events))
}
