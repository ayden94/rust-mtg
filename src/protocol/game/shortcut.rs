use super::*;
use crate::judge_loop;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Shortcut {
    version: u8,
    operation: String,
    state: Game,
    proposal: Cycle,
    #[serde(default)]
    responses: Vec<Response>,
    intervention: Option<Command>,
    fuel: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cycle {
    proposer: Seat,
    actions: Vec<Command>,
    rounds: u64,
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Response {
    Accept {
        actor: Seat,
    },
    Shorten {
        actor: Seat,
        round: u64,
        action_index: usize,
    },
}

struct Endpoint {
    rounds: u64,
    index: usize,
    responder: Option<Seat>,
}

fn negotiate(request: &Shortcut) -> Result<Endpoint> {
    let cycle = &request.proposal;
    let mut end = Endpoint {
        rounds: cycle.rounds,
        index: 0,
        responder: None,
    };
    let mut previous = cycle.proposer;
    for response in &request.responses {
        let expected = request.state.next(previous)?;
        let actor = match *response {
            Response::Accept { actor } | Response::Shorten { actor, .. } => actor,
        };
        if actor != expected || actor == cycle.proposer {
            return Err(illegal("733.2b", "responseOrder"));
        }
        if let Response::Shorten {
            round,
            action_index,
            ..
        } = *response
        {
            if !judge_loop::earlier(round, action_index, end.rounds, end.index)
                || cycle.actions.get(action_index).map(|c| c.actor) != Some(actor)
            {
                return Err(illegal("733.2b", "invalidCheckpoint"));
            }
            end = Endpoint {
                rounds: round,
                index: action_index,
                responder: Some(actor),
            };
        }
        previous = actor;
    }
    let next = request.state.next(previous)?;
    if next != cycle.proposer {
        return Err(Stop::ChoiceRequired {
            shown: Vec::new(),
            rule: "733.2b",
            actor: next,
            options: vec![
                json!({"type":"accept","actor":next}),
                json!({"type":"shorten","actor":next,"beforeRound":end.rounds,"beforeIndex":end.index}),
            ],
        });
    }
    Ok(end)
}

fn encode(game: &Game) -> Result<Vec<u8>> {
    serde_json::to_vec(game).map_err(|_| capacity())
}

pub(super) fn priority_action(command: &Command) -> Result<()> {
    if !command.keep_mana.is_empty()
        || !matches!(
            command.action,
            Action::Pass {}
                | Action::Activate { .. }
                | Action::Cast { .. }
                | Action::Play { .. }
                | Action::Mana { .. }
                | Action::PlayLand { .. }
        )
    {
        return Err(unsupported("733.2a", "notPriorityChoice"));
    }
    Ok(())
}

pub(super) fn unpredictable(event: &Event) -> bool {
    matches!(
        event.event,
        "coinFlipped"
            | "diceRolled"
            | "shuffle"
            | "randomDiscard"
            | "discovered"
            | "search"
            | "lookTop"
            | "look"
            | "reveal"
            | "revealed"
            | "revealedAbilitySource"
    )
}

fn replay(request: &Shortcut, end: &Endpoint, fuel: &mut u64) -> Result<Game> {
    let cycle = &request.proposal;
    let initial = encode(&request.state)?;
    // An arbitrary input snapshot may still owe state-based actions or triggers.
    let check = Command {
        links23_random: Vec::new(),
        cast23: Vec::new(),
        marker: None,
        actor: cycle.proposer,
        action: Action::Check {},
        choices: Vec::new(),
        keep_mana: Vec::new(),
    };
    let checked = execute_action(request.state.clone(), check, fuel, Execution::Witness);
    if let Some(stop) = checked.failure {
        return Err(stop);
    }
    if encode(&checked.state)? != initial {
        return Err(illegal("117.5", "unstableCheckpoint"));
    }
    let mut current = checked.state;
    let mut checkpoint = None;
    let mut voluntary = false;
    for (index, command) in cycle.actions.iter().enumerate() {
        priority_action(command)?;
        if !matches!(command.action, Action::Pass {}) {
            voluntary = true;
        }
        if index == end.index {
            checkpoint = Some(current.clone());
        }
        let receipt = execute_action(current, command.clone(), fuel, Execution::Witness);
        if let Some(stop) = receipt.failure {
            return Err(stop);
        }
        if receipt
            .events
            .iter()
            .any(|event| event.event == "choice" && event.details["actor"] != cycle.proposer)
        {
            return Err(unsupported("733.3", "otherPlayerChoice"));
        }
        current = receipt.state;
        if current.outcome.is_some() || current.waiting_for_turn_action() {
            return Err(unsupported("733.2a", "notPriorityEndpoint"));
        }
    }
    if !judge_loop::certify(
        &initial,
        &encode(&current)?,
        cycle.actions.len(),
        cycle.rounds,
        end.rounds,
        end.index,
    ) {
        return Err(Stop::Indeterminate {
            rule: "733.1b",
            reason: "noExactClosure",
        });
    }
    if !voluntary {
        return Err(Stop::Indeterminate {
            rule: "733.4",
            reason: "mandatoryLoopUnproven",
        });
    }
    checkpoint.ok_or_else(|| illegal("733.2b", "invalidCheckpoint"))
}

pub(super) fn check_stack(game: &Game) -> Result<()> {
    if seats26::melee(game) {
        return Err(unsupported("807.5", "multipleStackShortcut"));
    }
    if formats26::drafting(game) {
        return Err(unsupported("905.2a", "draftShortcut"));
    }
    Ok(())
}

fn take(request: &Shortcut, fuel: &mut u64) -> Result<Value> {
    let game = &request.state;
    let cycle = &request.proposal;
    check_stack(game)?;
    game.validate()?;
    if !game.live(cycle.proposer)
        || !game.same_side(game.priority, cycle.proposer)
        || game.outcome.is_some()
        || game.waiting_for_turn_action()
        || game.apnap().len() < 2
    {
        return Err(illegal("733.2a", "proposerPriority"));
    }
    if cycle.actions.is_empty() || cycle.rounds == 0 {
        return Err(illegal("733.2a", "emptyProposal"));
    }
    let end = negotiate(request)?;
    let checkpoint = replay(request, &end, fuel)?;
    let mut tx = Tx::stage(&checkpoint, Vec::new(), *fuel);
    let mut response = json!({
        "status":"applied","reason":"accepted","completedRounds":end.rounds,"actionIndex":end.index
    });
    tx.emit(
        &["733.2a", "733.2b", "733.2c"],
        "shortcut",
        json!({"proposer":cycle.proposer,"completedRounds":end.rounds,"actionIndex":end.index,
            "responder":end.responder}),
    );
    match (end.responder, &request.intervention) {
        (None, None) => {}
        (None, Some(_)) => return Err(illegal("733.2c", "noShortening")),
        (Some(actor), None) => {
            response["status"] = json!("choiceRequired");
            response["reason"] = json!("interventionRequired");
            response["rule"] = json!("733.2c");
            response["actor"] = json!(actor);
        }
        (Some(actor), Some(command)) => {
            if command.actor != actor || !checkpoint.same_side(checkpoint.priority, actor) {
                return Err(illegal("733.2c", "wrongIntervenor"));
            }
            priority_action(command)?;
            if matches!(command.action, Action::Pass {})
                && matches!(cycle.actions[end.index].action, Action::Pass {})
            {
                return Err(illegal("733.2c", "unchangedChoice"));
            }
            if !matches!(command.action, Action::Pass {})
                && !matches!(cycle.actions[end.index].action, Action::Pass {})
            {
                return Err(unsupported("733.2c", "distinctPriorityPlayUnproven"));
            }
            let receipt =
                execute_action(checkpoint, command.clone(), fuel, Execution::Intervention);
            if let Some(stop) = receipt.failure {
                return Err(stop);
            }
            tx.game = receipt.state;
            tx.events.extend(receipt.events);
            response["reason"] = json!("intervened");
            if tx.game.outcome.is_some() {
                response["status"] = json!("gameOver");
            }
        }
    }
    response["events"] = json!(tx.events);
    response["state"] = json!(tx.game);
    Ok(response)
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    let request: Shortcut = super::super::json_input::typed_request(&input)
        .map_err(|_| json!({"version":8,"status":"invalidRequest","reason":"shortcutShape"}))?;
    if request.version != 8
        || request.operation != "shortcut"
        || request.proposal.actions.len() > 1024
        || request.responses.len() >= MAX_SEATS
    {
        return Err(json!({"version":8,"status":"invalidRequest","reason":"operationOrSize"}));
    }
    let mut fuel = request.fuel.unwrap_or(4096);
    let mut response = take(&request, &mut fuel).unwrap_or_else(|stop| {
        let mut response = json!(stop);
        response["state"] = json!(request.state);
        response["events"] = json!([]);
        response
    });
    response["version"] = json!(8);
    response["edition"] = json!("2026-11-06");
    response["remainingFuel"] = json!(fuel);
    if matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    ) {
        Err(response)
    } else {
        Ok(response)
    }
}
