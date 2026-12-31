use super::*;
use crate::{judge_growth, judge_loop, loop_certificate};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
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
    rounds: u64,
    actions: Vec<Command>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum Response {
    Accept {
        actor: Seat,
    },
    Shorten {
        actor: Seat,
        round: u64,
        #[serde(rename = "actionIndex")]
        index: usize,
    },
}

fn unknown() -> Stop {
    Stop::Indeterminate {
        rule: "733.2a",
        reason: "noGrowthGuard",
    }
}

fn bytes(game: &Game) -> Result<Vec<u8>> {
    serde_json::to_vec(game).map_err(|_| capacity())
}

fn guard(request: &Request, other: Seat) -> Result<(usize, u64)> {
    let game = &request.state;
    let proposer = request.proposal.proposer;
    let [activate, first, second] = request.proposal.actions.as_slice() else {
        return Err(unknown());
    };
    let Action::Activate {
        source,
        ability: 0,
        proposal,
    } = &activate.action
    else {
        return Err(unknown());
    };
    let fixed = Proposal {
        targets: vec![Target::Object(*source)],
        ..Proposal::default()
    };
    if activate.actor != proposer
        || first.actor != proposer
        || second.actor != other
        || !matches!(first.action, Action::Pass {})
        || !matches!(second.action, Action::Pass {})
        || json!(proposal) != json!(fixed)
        || [activate, first, second].iter().any(|c| {
            !c.choices.is_empty()
                || !c.keep_mana.is_empty()
                || !c.cast23.is_empty()
                || !c.links23_random.is_empty()
        })
    {
        return Err(unknown());
    }

    let permanent = game.object(*source)?;
    let ability = permanent.front.abilities.first().ok_or_else(unknown)?;
    let [Effect::Mana {
        subject: Subject::Controller,
        lane,
        amount,
    }, Effect::Untap {
        subject: Subject::Target(0),
    }] = ability.effects.as_slice()
    else {
        return Err(unknown());
    };
    if *lane >= 6 || *amount == 0 {
        return Err(unknown());
    }
    // Compare to a *constructed* native position, not just the fields that
    // happen to change in the witness. New optional interactions default off.
    let allowed = Ability {
        min_targets: 1,
        max_targets: 1,
        target_kind: TargetKind::Permanent,
        cost: Some(Cost {
            tap: true,
            ..Cost::default()
        }),
        effects: ability.effects.clone(),
        ..Ability::default()
    };
    let players: Vec<_> = game
        .players
        .iter()
        .map(|p| json!({"life":p.life,"mana":p.mana}))
        .collect();
    let objects: Vec<_> = game
        .objects
        .iter()
        .map(|o| {
            let face = if o.id == *source {
                json!({"name":o.front.name,"types":["artifact"],"abilities":[allowed]})
            } else {
                json!({"name":o.front.name,"types":["land"],"manaLane":o.front.mana_lane})
            };
            json!({"id":o.id,"card":o.card,"owner":o.owner,"controller":o.controller,
            "zone":"battlefield","front":face})
        })
        .collect();
    let allowed: Game = serde_json::from_value(json!({
        "players":players,"active":proposer,"priority":proposer,"turn":game.turn,
        "nextId":game.next_id,"objects":objects
    }))
    .map_err(|_| unknown())?;
    if bytes(game)? != bytes(&allowed)? {
        return Err(unknown());
    }
    Ok((usize::from(*lane), *amount))
}

fn edge(game: Game, command: Command, fuel: &mut u64) -> Result<Game> {
    let receipt = execute_action(game, command, fuel, Execution::Witness);
    match receipt.failure {
        Some(stop) => Err(stop),
        None => Ok(receipt.state),
    }
}

fn take(request: &Request, fuel: &mut u64) -> Result<Value> {
    let game = &request.state;
    let cycle = &request.proposal;
    let actor = cycle.proposer;
    game.validate()?;
    if game.priority != actor || game.outcome.is_some() || game.waiting_for_turn_action() {
        return Err(illegal("733.2a", "proposerPriority"));
    }
    if game.players.len() != 2 || game.apnap().len() != 2 {
        return Err(unknown());
    }
    if cycle.rounds == 0 {
        return Err(illegal("733.2a", "emptyProposal"));
    }
    let other = game.next(actor)?;
    let (lane, credit) = guard(request, other)?;
    let (rounds, index) = match request.responses.as_slice() {
        [] => {
            return Err(Stop::ChoiceRequired {
                shown: Vec::new(),
                rule: "733.2b",
                actor: other,
                options: vec![
                    json!({"type":"accept","actor":other}),
                    json!({"type":"shorten","actor":other,"beforeRound":cycle.rounds,"actionIndex":2}),
                ],
            })
        }
        [Response::Accept { actor: seat }] if *seat == other => (cycle.rounds, 0),
        [Response::Shorten {
            actor: seat,
            round,
            index,
        }] if *seat == other => {
            if *index != 2 || !judge_loop::earlier(*round, *index, cycle.rounds, 0) {
                return Err(illegal("733.2b", "invalidCheckpoint"));
            }
            (*round, *index)
        }
        _ => return Err(illegal("733.2b", "responseOrder")),
    };
    if !judge_growth::checkpoint(cycle.rounds, rounds, index) {
        return Err(illegal("733.2b", "invalidCheckpoint"));
    }
    let initial = bytes(game)?;
    let mut state = edge(
        game.clone(),
        Command {
            links23_random: Vec::new(),
            cast23: Vec::new(),
            marker: None,
            actor,
            action: Action::Check {},
            choices: Vec::new(),
            keep_mana: Vec::new(),
        },
        fuel,
    )?;
    if bytes(&state)? != initial {
        return Err(illegal("117.5", "unstableCheckpoint"));
    }
    let base = state.player(actor)?.mana[lane];
    if rounds > 0 {
        for command in &cycle.actions {
            state = edge(state, command.clone(), fuel)?;
        }
        let one = judge_growth::reserve(base, credit, 1).ok_or_else(capacity)?;
        let mut expected = game.clone();
        expected.player_mut(actor)?.mana[lane] = one;
        if loop_certificate::close(&bytes(&state)?, &bytes(&expected)?).is_none() {
            return Err(unknown());
        }
        state.player_mut(actor)?.mana[lane] =
            judge_growth::reserve(base, credit, rounds).ok_or_else(capacity)?;
    }
    for command in &cycle.actions[..index] {
        state = edge(state, command.clone(), fuel)?;
    }
    let mut result = json!({"status":"applied","reason":"accepted","completedRounds":rounds,
        "actionIndex":index});
    let mut events = vec![Event {
        rules: vec!["733.2a", "733.2b", "733.2c"],
        event: "growthShortcut",
        details: json!({"proposer":actor,"completedRounds":rounds,"actionIndex":index,
            "lane":lane,"creditPerRound":credit}),
    }];
    match (index, &request.intervention) {
        (0, None) => {}
        (0, Some(_)) => return Err(illegal("733.2c", "noShortening")),
        (_, None) => {
            result["status"] = json!("choiceRequired");
            result["reason"] = json!("interventionRequired");
            result["rule"] = json!("733.2c");
            result["actor"] = json!(other);
        }
        (_, Some(cmd)) => {
            if cmd.actor != other || state.priority != other {
                return Err(illegal("733.2c", "wrongIntervenor"));
            }
            if matches!(cmd.action, Action::Pass {}) {
                return Err(illegal("733.2c", "unchangedChoice"));
            }
            if !matches!(cmd.action, Action::Mana { .. }) || !cmd.keep_mana.is_empty() {
                return Err(unsupported("733.2c", "unsupportedIntervention"));
            }
            let receipt = execute_action(state, cmd.clone(), fuel, Execution::Intervention);
            if let Some(stop) = receipt.failure {
                return Err(stop);
            }
            state = receipt.state;
            events.extend(receipt.events);
            result["reason"] = json!("intervened");
        }
    }
    result["state"] = json!(state);
    result["events"] = json!(events);
    Ok(result)
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    let request: Request = super::super::json_input::typed_request(&input)
        .map_err(|_| json!({"version":8,"status":"invalidRequest","reason":"growthShape"}))?;
    if request.version != 8 || request.operation != "growthShortcut" {
        return Err(json!({"version":8,"status":"invalidRequest","reason":"operation"}));
    }
    let mut fuel = request.fuel.unwrap_or(4096);
    let mut response = take(&request, &mut fuel).unwrap_or_else(|stop| {
        let mut result = json!(stop);
        result["state"] = json!(request.state);
        result["events"] = json!([]);
        result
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
