mod replay;

use super::{combo::{self, model::Scenario, reserve::Growth, Action}, state::{Nat, ObjectId, Player}};
use replay::Replay;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Stop {
    InvalidInitialState, EmptySegment, ActionBudget, AutomaticBudget, PendingChoice, NoPriority,
    IllegalAction { reason: combo::Error }, NoInvariant, NotShortcuttable, InvalidResponse,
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

#[derive(Clone, Copy, Eq, PartialEq)]
enum Class { Voluntary, Mandatory, NotShortcuttable }

fn voluntary_actors(actions: &[Action]) -> (bool, bool) {
    actions.iter().fold((false, false), |(one,two), action| match action {
        Action::Activate { actor: Player::P1, .. } => (true, two),
        Action::Activate { actor: Player::P2, .. } => (one, true),
        _ => (one,two),
    })
}

fn forced(state: &Scenario, observed: &Replay) -> bool {
    if !observed.decisions.iter().all(|d| matches!(d.action, Action::Pass { .. })) { return false; }
    let mut resolved_trigger = false;
    for wrapper in &observed.events {
        let event = &wrapper["event"];
        let Some(fields) = event.as_object() else { continue };
        let Some((tag, body)) = fields.iter().next() else { return false };
        let blocked = |value: &Value| serde_json::from_value::<ObjectId>(value.clone())
            .is_ok_and(|id| combo::cannot_activate(state, &id));
        match tag.as_str() {
            "resolved" | "putOnStack" | "triggered" => {
                let frame = &body["frame"];
                let trigger = frame["origin"].get("triggered").is_some();
                if matches!(tag.as_str(), "resolved" | "putOnStack") && !trigger { return false; }
                if tag == "resolved" { resolved_trigger = true; }
                if !blocked(&frame["context"]["source"]) { return false; }
            }
            "replaced" if !blocked(&body["rule"]["source"]) => return false,
            "choice" | "activated" | "manaAbility" | "illegalTarget" | "stateBased" => return false,
            "committed" => {
                let committed = &body["event"];
                if ["move", "token", "tapped", "counters"].iter().any(|key| committed.get(*key).is_some()) {
                    return false;
                }
                if let Some(damage) = committed.get("damage") {
                    if !blocked(&damage["source"]) { return false; }
                    if let Some(victim) = damage["victim"].get("permanent") {
                        if !blocked(&victim["id"]) { return false; }
                    }
                }
            }
            _ => {}
        }
    }
    resolved_trigger
}

fn classify(state: &Scenario, actions: &[Action], first: &Replay) -> Class {
    match voluntary_actors(actions) {
        (true, false) | (false, true) => Class::Voluntary,
        (false, false) if forced(state, first) => Class::Mandatory,
        _ => Class::NotShortcuttable,
    }
}

fn bounded(state: Scenario, actions: &[Action], budget: &Budget, rounds: &Nat) -> Result<Scenario, Stop> {
    if actions.is_empty() || rounds.0.bits() == 0 { return Err(Stop::EmptySegment); }
    if &rounds.0 * actions.len() > budget.actions.0 { return Err(Stop::ActionBudget); }
    replay::repeated(state, actions, &budget.automatic, rounds.clone())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Recurrence {
    Exact,
    Additive { growth: Growth },
}

impl Recurrence {
    fn jump(&self, state: Scenario, rounds: &Nat) -> Scenario {
        match self {
            Self::Exact => state,
            Self::Additive { growth } => growth.jump(state, rounds),
        }
    }
}

fn certify(state: &Scenario, actions: &[Action], budget: &Budget) -> Result<(Recurrence, Replay), Stop> {
    if !combo::is_valid(state) { return Err(Stop::InvalidInitialState); }
    if actions.is_empty() { return Err(Stop::EmptySegment); }
    let first = replay::segment(state.clone(), actions, &budget.automatic)?;
    if json!(state) == json!(first.state) { return Ok((Recurrence::Exact, first)); }
    let growth = Growth::candidate(state, &first.state).ok_or(Stop::NoInvariant)?;
    let guarded = replay::guarded(state.clone(), actions, &budget.automatic, Some(&growth))?;
    if json!(guarded.state) != json!(growth.jump(state.clone(), &Nat(1u8.into()))) {
        return Err(Stop::NoInvariant);
    }
    Ok((Recurrence::Additive { growth }, guarded))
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
    let classification = match stop {
        Stop::ActionBudget | Stop::AutomaticBudget => "suspended",
        Stop::PendingChoice | Stop::NotShortcuttable => "notShortcuttable",
        _ => "unknown",
    };
    Analysis { classification, reason: Some(stop), ..Analysis::default() }.response()
}

fn analyze(state: Scenario, actions: Vec<Action>, budget: Budget, rounds: Option<Nat>) -> Value {
    if budget.actions.0 < actions.len().into() { return stopped(Stop::ActionBudget); }
    let (recurrence, first) = match certify(&state, &actions, &budget) {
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
    let class = classify(&state, &actions, &first);
    let evidence = Analysis {
        recurrence: Some(recurrence), decisions: first.decisions, ..Analysis::default()
    };
    match class {
        Class::Voluntary => Analysis {
            classification: "voluntary", rules: &["733.1b","733.2a"], ..evidence
        },
        Class::Mandatory if combo::has_potential_intervention(&state) => Analysis {
            classification: "mandatory", intervention_pending: true, rules: &["733.2b","733.5"], ..evidence
        },
        Class::Mandatory => Analysis {
            classification: "mandatory", outcome: Some(json!({"type":"draw"})),
            rules: &["104.4b","733.4","733.5"], ..evidence
        },
        Class::NotShortcuttable => Analysis {
            classification: "notShortcuttable", reason: Some(Stop::NotShortcuttable), ..evidence
        },
    }.response()
}

enum Taken {
    State(Scenario, Nat),
    Checkpoint(Scenario, replay::Decision, Nat, Nat),
    Draw,
}

fn shortcut(state: Scenario, proposal: Proposal, answer: Answer, budget: Budget) -> Result<Taken, Stop> {
    if !combo::is_valid(&state) { return Err(Stop::InvalidInitialState); }
    if combo::priority(&state) != Some(proposal.proposer) { return Err(Stop::InvalidResponse); }
    if proposal.actions.is_empty() || proposal.rounds.0.bits() == 0 { return Err(Stop::EmptySegment); }
    if budget.actions.0 < proposal.actions.len().into() { return Err(Stop::ActionBudget); }
    if voluntary_actors(&proposal.actions) == (true, true) { return Err(Stop::NotShortcuttable); }
    let (recurrence, mandatory) = match certify(&state, &proposal.actions, &budget) {
        Ok((recurrence, first)) => match classify(&state, &proposal.actions, &first) {
            Class::Voluntary => (Some(recurrence), false),
            Class::Mandatory => (Some(recurrence), true),
            Class::NotShortcuttable => return Err(Stop::NotShortcuttable),
        },
        Err(Stop::NoInvariant) => { bounded(state.clone(), &proposal.actions, &budget, &proposal.rounds)?; (None, false) }
        Err(reason) => return Err(reason),
    };
    let unopposed = mandatory && !combo::has_potential_intervention(&state);
    let finish = |rounds: Nat| match &recurrence {
        Some(recurrence) => Ok(recurrence.jump(state.clone(), &rounds)),
        None => replay::repeated(state.clone(), &proposal.actions, &budget.automatic, rounds),
    };
    let responder = proposal.proposer.other();
    match answer {
        Answer::Accept { actor } if actor == responder => {
            if unopposed { Ok(Taken::Draw) } else { Ok(Taken::State(finish(proposal.rounds.clone())?, proposal.rounds)) }
        }
        Answer::DeclineIntervention { actor, proposer_declines: true } if actor == responder && mandatory => Ok(Taken::Draw),
        Answer::Shorten { actor, round, action_index } if actor == responder && round < proposal.rounds => {
            let index = usize::try_from(&action_index.0).map_err(|_| Stop::InvalidResponse)?;
            let proposed = proposal.actions.get(index).ok_or(Stop::InvalidResponse)?;
            let checkpoint = replay::segment(finish(round.clone())?, &proposal.actions[..index], &budget.automatic)?.state;
            let decision = replay::step(checkpoint.clone(), proposed, &budget.automatic)?
                .decisions.into_iter().next().ok_or(Stop::InvalidResponse)?;
            if decision.actor != responder { return Err(Stop::InvalidResponse); }
            if unopposed { Ok(Taken::Draw) } else { Ok(Taken::Checkpoint(checkpoint, decision, round, action_index)) }
        }
        _ => Err(Stop::InvalidResponse),
    }
}

fn failure(stop: Stop) -> Result<Value, Value> {
    let status = match stop {
        Stop::ActionBudget | Stop::AutomaticBudget => "suspended",
        Stop::PendingChoice | Stop::NotShortcuttable => "notShortcuttable",
        Stop::NoInvariant => "unknown",
        _ => return Err(json!({"version":5,"status":"error","code":"shortcut_rejected","reason":stop})),
    };
    Ok(json!({"version":5,"status":status,"reason":stop}))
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
            Ok(Taken::Checkpoint(state, decision, rounds, index)) => Ok(json!({"version":5,"status":"interventionRequired",
                "state":state,"decision":decision,"completedRounds":rounds,"actionIndex":index,"rules":["733.2b","733.2c"]})),
            Err(stop) => failure(stop),
        },
        Request::Intervene { state, budget, proposal, response, action } => {
            let fuel = budget.automatic.clone();
            let (checkpoint, decision) = match shortcut(state, proposal, response, budget) {
                Ok(Taken::Checkpoint(state, decision, ..)) => (state, decision),
                Ok(Taken::Draw | Taken::State(..)) => return failure(Stop::InvalidResponse),
                Err(stop) => return failure(stop),
            };
            if json!(decision.action) == json!(action) { return failure(Stop::InvalidResponse); }
            match combo::run(checkpoint, fuel, Some(action)) {
                Ok((state, events)) => Ok(json!({"version":5,"status":"intervened","state":state,
                    "scenarioStatus":combo::status(&state),"events":events,"rules":["733.2c"]})),
                Err(reason) => failure(Stop::IllegalAction { reason }),
            }
        }
    }
}
