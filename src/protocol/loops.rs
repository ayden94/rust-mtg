mod replay;

use super::{combo::{self, model::Scenario, reserve::Growth, Action}, state::{Nat, ObjectId, Player}};
use replay::Replay;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use crate::loop_certificate::{self, Decision as Ruling, Evidence, Halt, Signal};

type Stop = loop_certificate::Stop<combo::Error>;

impl Serialize for Stop {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let name = match self {
            Self::InvalidInitialState => "invalidInitialState",
            Self::EmptySegment => "emptySegment",
            Self::ActionBudget => "actionBudget",
            Self::AutomaticBudget => "automaticBudget",
            Self::PendingChoice => "pendingChoice",
            Self::NoPriority => "noPriority",
            Self::IllegalAction { reason } =>
                return json!({"illegalAction":{"reason":reason}}).serialize(serializer),
            Self::NoInvariant => "noInvariant",
            Self::NotShortcuttable => "notShortcuttable",
            Self::InvalidResponse => "invalidResponse",
        };
        serializer.serialize_str(name)
    }
}

fn status(halt: Halt) -> &'static str {
    match halt {
        Halt::Suspended => "suspended",
        Halt::NotShortcuttable => "notShortcuttable",
        Halt::Unknown => "unknown",
        Halt::Rejected => "error",
    }
}

#[derive(Deserialize)]
struct Budget { automatic: Nat, actions: Nat }

#[derive(Deserialize)]
struct Proposal { proposer: Player, actions: Vec<Action>, rounds: Nat }

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Answer {
    Accept { actor: Player },
    Shorten { actor: Player, round: Nat, action_index: Nat },
    DeclineIntervention { actor: Player, proposer_declines: bool },
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "lowercase")]
enum Request {
    Analyze { state: Scenario, budget: Budget, actions: Vec<Action>, bounded: Option<Nat> },
    Shortcut { state: Scenario, budget: Budget, proposal: Proposal, response: Answer },
    Intervene { state: Scenario, budget: Budget, proposal: Proposal, response: Answer, action: Action },
}

fn actor(action: &Action) -> Signal {
    match action {
        Action::Activate { actor: Player::P1, .. } => Signal::First,
        Action::Activate { actor: Player::P2, .. } => Signal::Second,
        Action::Pass { .. } => Signal::Neutral,
        _ => Signal::Blocked,
    }
}

fn event_signal(state: &Scenario, wrapper: &Value) -> Signal {
    let event = &wrapper["event"];
    let Some(fields) = event.as_object() else { return Signal::Blocked };
    if fields.len() != 1 { return Signal::Blocked; }
    let Some((tag, body)) = fields.iter().next() else { return Signal::Blocked };
    let blocked = |value: &Value| serde_json::from_value::<ObjectId>(value.clone())
        .is_ok_and(|id| combo::cannot_activate(state, &id));
    match tag.as_str() {
        "resolved" | "putOnStack" | "triggered" => {
            let frame = &body["frame"];
            let trigger = frame["origin"].get("triggered").is_some();
            if matches!(tag.as_str(), "resolved" | "putOnStack") && !trigger { return Signal::Blocked; }
            if !blocked(&frame["context"]["source"]) { return Signal::Blocked; }
            if tag == "resolved" { return Signal::ResolvedTrigger; }
        }
        "replaced" => if !blocked(&body["rule"]["source"]) { return Signal::Blocked; },
        "committed" => {
            let committed = &body["event"];
            if let Some(damage) = committed.get("damage") {
                if !blocked(&damage["source"]) { return Signal::Blocked; }
                if let Some(victim) = damage["victim"].get("permanent") {
                    if !blocked(&victim["id"]) { return Signal::Blocked; }
                }
            } else if committed.get("mana").is_none() && committed.get("life").is_none()
                && committed.as_str() != Some("none") {
                return Signal::Blocked;
            }
        }
        "passed" | "priority" | "proposed" => {}
        _ => return Signal::Blocked,
    }
    Signal::Neutral
}

fn bounded(state: Scenario, actions: &[Action], budget: &Budget, rounds: &Nat) -> Result<Scenario, Stop> {
    if actions.is_empty() || rounds.0.bits() == 0 { return Err(Stop::EmptySegment); }
    if rounds.product(&actions.len().into()) > budget.actions { return Err(Stop::ActionBudget); }
    replay::repeated(state, actions, &budget.automatic, rounds.clone())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Recurrence {
    Exact,
    Additive { growth: Growth },
}

struct Certified<'a> {
    start: &'a Scenario,
    actions: &'a [Action],
    first: Replay,
    recurrence: Recurrence,
    closure: loop_certificate::Closure,
}

impl Certified<'_> {
    fn classify(&self) -> Evidence<'_> {
        let mut signals: Vec<_> = self.actions.iter().map(actor).collect();
        if signals.iter().all(|s| matches!(s, Signal::Neutral)) {
            signals.extend(self.first.events.iter().map(|event| event_signal(self.start, event)));
        }
        loop_certificate::classify(&self.closure, &signals)
    }

    fn jump(&self, rounds: &Nat) -> Scenario {
        match &self.recurrence {
            Recurrence::Exact => self.start.clone(),
            Recurrence::Additive { growth } => growth.jump(self.start.clone(), rounds),
        }
    }
}

fn closure(observed: &Scenario, expected: &Scenario) -> Result<loop_certificate::Closure, Stop> {
    let encode = |s: &Scenario| serde_json::to_vec(s).map_err(|_| Stop::NoInvariant);
    loop_certificate::close(&encode(observed)?, &encode(expected)?).ok_or(Stop::NoInvariant)
}

fn certify<'a>(state: &'a Scenario, actions: &'a [Action], budget: &Budget) -> Result<Certified<'a>, Stop> {
    if !combo::is_valid(state) { return Err(Stop::InvalidInitialState); }
    if actions.is_empty() { return Err(Stop::EmptySegment); }
    let first = replay::segment(state.clone(), actions, &budget.automatic)?;
    if let Ok(closure) = closure(&first.state, state) {
        return Ok(Certified { start: state, actions, first, recurrence: Recurrence::Exact, closure });
    }
    let growth = Growth::candidate(state, &first.state).ok_or(Stop::NoInvariant)?;
    let guarded = replay::guarded(state.clone(), actions, &budget.automatic, Some(&growth))?;
    let closure = closure(&guarded.state, &growth.jump(state.clone(), &Nat(1u8.into())))?;
    Ok(Certified { start: state, actions, first: guarded, recurrence: Recurrence::Additive { growth }, closure })
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Analysis {
    classification: &'static str,
    reason: Option<Stop>,
    recurrence: Option<Recurrence>,
    decisions: Vec<replay::Decision>,
    outcome: Option<Value>,
    intervention_pending: bool,
    verified_rounds: Nat,
    rules: &'static [&'static str],
}

impl Analysis {
    fn response(self) -> Value {
        json!({"version":5,"status":"analysis","analysis":self})
    }
}

fn stopped(stop: Stop) -> Value {
    let classification = status(loop_certificate::halt(&stop, true));
    Analysis { classification, reason: Some(stop), ..Analysis::default() }.response()
}

fn analyze(state: Scenario, actions: Vec<Action>, budget: Budget, rounds: Option<Nat>) -> Value {
    if budget.actions.0 < actions.len().into() { return stopped(Stop::ActionBudget); }
    let cert = match certify(&state, &actions, &budget) {
        Ok(first) => first,
        Err(Stop::NoInvariant) => return match rounds {
            None => stopped(Stop::NoInvariant),
            Some(rounds) => match bounded(state, &actions, &budget, &rounds) {
                Err(reason) => stopped(reason),
                Ok(_) => Analysis {
                    classification: "bounded", verified_rounds: rounds, rules: &["733.2a"],
                    ..Analysis::default()
                }.response(),
            },
        },
        Err(reason) => return stopped(reason),
    };
    let class = cert.classify();
    let mut analysis = match class {
        Evidence::Voluntary(_) => Analysis {
            classification: "voluntary", rules: &["733.1b","733.2a"], ..Analysis::default()
        },
        Evidence::Mandatory(_) => match loop_certificate::decide(class, combo::has_potential_intervention(&state),
            true, loop_certificate::Answer::Accept) {
            Ruling::Draw(_) => Analysis {
                classification: "mandatory", outcome: Some(json!({"type":"draw"})),
                rules: &["104.4b","733.4","733.5"], ..Analysis::default()
            },
            _ => Analysis {
                classification: "mandatory", intervention_pending: true,
                rules: &["733.2b","733.5"], ..Analysis::default()
            },
        },
        Evidence::Uncertified => Analysis {
            classification: "notShortcuttable", reason: Some(Stop::NotShortcuttable), ..Analysis::default()
        },
    };
    analysis.recurrence = Some(cert.recurrence);
    analysis.decisions = cert.first.decisions;
    analysis.response()
}

enum Taken {
    State(Scenario, Nat),
    Checkpoint(Scenario, replay::Decision, Nat, Nat, loop_certificate::CheckpointPermit),
    Draw,
}

fn shortcut(state: Scenario, proposal: Proposal, answer: Answer, budget: Budget) -> Result<Taken, Stop> {
    if !combo::is_valid(&state) { return Err(Stop::InvalidInitialState); }
    if combo::priority(&state) != Some(proposal.proposer) { return Err(Stop::InvalidResponse); }
    if proposal.actions.is_empty() || proposal.rounds.0.bits() == 0 { return Err(Stop::EmptySegment); }
    if budget.actions.0 < proposal.actions.len().into() { return Err(Stop::ActionBudget); }
    let actors: Vec<_> = proposal.actions.iter().map(actor).collect();
    if loop_certificate::contains(&actors, Signal::First)
        && loop_certificate::contains(&actors, Signal::Second) {
        return Err(Stop::NotShortcuttable);
    }
    let certified = match certify(&state, &proposal.actions, &budget) {
        Ok(result) => Some(result),
        Err(Stop::NoInvariant) => { bounded(state.clone(), &proposal.actions, &budget, &proposal.rounds)?; None }
        Err(reason) => return Err(reason),
    };
    let evidence = match &certified {
        Some(cert) => match cert.classify() {
            Evidence::Uncertified => return Err(Stop::NotShortcuttable),
            class => class,
        },
        None => Evidence::Uncertified,
    };
    let possible = matches!(evidence, Evidence::Mandatory(_)) && combo::has_potential_intervention(&state);
    let finish = |rounds: Nat| match &certified {
        Some(cert) => Ok(cert.jump(&rounds)),
        None => replay::repeated(state.clone(), &proposal.actions, &budget.automatic, rounds),
    };
    let responder = proposal.proposer.other();
    match answer {
        Answer::Accept { actor } => match loop_certificate::decide(evidence, possible,
            actor == responder, loop_certificate::Answer::Accept) {
            Ruling::Draw(_) => Ok(Taken::Draw),
            Ruling::Finish => Ok(Taken::State(finish(proposal.rounds.clone())?, proposal.rounds)),
            _ => Err(Stop::InvalidResponse),
        },
        Answer::DeclineIntervention { actor, proposer_declines } => match loop_certificate::decide(
            evidence, possible, actor == responder, loop_certificate::Answer::Decline { both: proposer_declines }) {
            Ruling::Draw(_) => Ok(Taken::Draw),
            _ => Err(Stop::InvalidResponse),
        },
        Answer::Shorten { actor, round, action_index } if actor == responder
            && loop_certificate::before_end(&round.0.to_u32_digits(), &proposal.rounds.0.to_u32_digits()) => {
            let index = usize::try_from(&action_index.0).map_err(|_| Stop::InvalidResponse)?;
            let proposed = proposal.actions.get(index).ok_or(Stop::InvalidResponse)?;
            let checkpoint = replay::segment(finish(round.clone())?, &proposal.actions[..index], &budget.automatic)?.state;
            let decision = replay::step(checkpoint.clone(), proposed, &budget.automatic)?
                .decisions.into_iter().next().ok_or(Stop::InvalidResponse)?;
            match loop_certificate::decide(evidence, possible, decision.actor == responder,
                loop_certificate::Answer::Shorten) {
                Ruling::Draw(_) => Ok(Taken::Draw),
                Ruling::Checkpoint(permit) => Ok(Taken::Checkpoint(checkpoint, decision, round, action_index, permit)),
                _ => Err(Stop::InvalidResponse),
            }
        }
        _ => Err(Stop::InvalidResponse),
    }
}

fn failure(stop: Stop) -> Result<Value, Value> {
    match loop_certificate::halt(&stop, false) {
        Halt::Rejected => Err(json!({"version":5,"status":"error","code":"shortcut_rejected","reason":stop})),
        halted => Ok(json!({"version":5,"status":status(halted),"reason":stop})),
    }
}

pub(super) fn execute(raw: Value) -> Result<Value, Value> {
    let request: Request = super::json_input::typed_request(&raw).map_err(|err|
        json!({"version":5,"status":"error","code":"invalid_request","message":err.to_string()}))?;
    match request {
        Request::Analyze { state, budget, actions, bounded } => Ok(analyze(state, actions, budget, bounded)),
        Request::Shortcut { state, budget, proposal, response } => match shortcut(state, proposal, response, budget) {
            Ok(Taken::Draw) => Ok(json!({"version":5,"status":"gameOver","outcome":{"type":"draw"},
                "rules":["104.4b","733.4","733.5"]})),
            Ok(Taken::State(state, rounds)) => Ok(json!({"version":5,"status":"taken","state":state,"rounds":rounds,
                "rules":["733.2a","733.2b","733.2c"]})),
            Ok(Taken::Checkpoint(state, decision, rounds, index, _)) => Ok(json!({"version":5,"status":"interventionRequired",
                "state":state,"decision":decision,"completedRounds":rounds,"actionIndex":index,"rules":["733.2b","733.2c"]})),
            Err(stop) => failure(stop),
        },
        Request::Intervene { state, budget, proposal, response, action } => {
            let fuel = budget.automatic.clone();
            let (checkpoint, decision, permit) = match shortcut(state, proposal, response, budget) {
                Ok(Taken::Checkpoint(state, decision, _, _, permit)) => (state, decision, permit),
                Ok(Taken::Draw | Taken::State(..)) => return failure(Stop::InvalidResponse),
                Err(stop) => return failure(stop),
            };
            let encode = |a: &Action| serde_json::to_vec(a).ok();
            let (Some(proposed), Some(alternative)) = (encode(&decision.action), encode(&action)) else {
                return failure(Stop::InvalidResponse);
            };
            if !permit.permits_change(&proposed, &alternative) { return failure(Stop::InvalidResponse); }
            match combo::run(checkpoint, fuel, Some(action)) {
                Ok((state, events)) => Ok(json!({"version":5,"status":"intervened","state":state,
                    "scenarioStatus":combo::status(&state),"events":events,"rules":["733.2c"]})),
                Err(reason) => failure(Stop::IllegalAction { reason }),
            }
        }
    }
}
