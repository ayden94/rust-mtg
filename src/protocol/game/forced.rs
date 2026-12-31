//! Conservative CR 733.4 path for a self-retriggering mandatory life loop.
//! A pass-only shortcut is never enough to enter this path.
use super::*;
use crate::judge_loop25::{self, Mandatory};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u8,
    operation: String,
    state: Game,
    #[serde(default)]
    declined: Vec<Seat>,
    fuel: Option<u64>,
}

fn unknown(reason: &'static str) -> Stop {
    Stop::Indeterminate {
        rule: "733.4",
        reason,
    }
}

fn check(request: &Request, fuel: &mut u64) -> Result<Value> {
    let mut initial = request.state.clone();
    initial.admit()?;
    let mut tx = Tx::stage(&initial, Vec::new(), *fuel);
    let result = mandatory(&mut tx, &request.declined, None, 0);
    *fuel = tx.fuel;
    result?;
    Ok(json!({"status":"gameOver","state":tx.game,"events":tx.events}))
}

pub(super) fn mandatory(
    tx: &mut Tx,
    declines: &[Seat],
    intervention: Option<Command>,
    window: usize,
) -> Result<()> {
    let initial = &tx.game;
    if initial.formats26.is_some()
        || initial.seats26.is_some()
        || initial.variant != Variant::Ordinary
        || initial.range.is_some()
        || !initial.range_seats.is_empty()
    {
        return Err(unsupported("104.4f", "requiresUnlimitedOrdinaryGame"));
    }
    let mut declined = vec![false; initial.players.len()];
    for &seat in declines {
        if !initial.live(seat) || declined[usize::from(seat)] {
            return Err(illegal("733.5", "invalidDecline"));
        }
        declined[usize::from(seat)] = true;
    }
    let live = initial.apnap();
    if live.len() < 2
        || initial.outcome.is_some()
        || !initial.passed.is_empty()
        || !initial.waiting.is_empty()
        || initial.waiting_for_turn_action()
        || initial.active != initial.priority
        || !initial.replacements.is_empty()
    {
        return Err(unknown("unprovenCheckpoint"));
    }
    let mut stable = Tx::stage(initial, Vec::new(), tx.fuel);
    let settled = settle::stabilize(&mut stable);
    tx.fuel = stable.fuel;
    settled?;
    let encode = |game: &Game| serde_json::to_vec(game).map_err(|_| capacity());
    let start = encode(initial)?;
    if encode(&stable.game)? != start {
        return Err(unknown("unstableCheckpoint"));
    }
    let mut game = stable.game;
    let first = judge_loop25::first_missing(&live, &declined);
    let mut point = None;
    let mut edges = 0usize;
    for generation in 0..64 {
        let [frame] = game.stack.as_slice() else {
            return Err(unknown("singleTriggerRequired"));
        };
        if frame.spell
            || frame.cast23.is_some()
            || frame.counter23.is_some()
            || !frame.targets.is_empty()
            || frame.effects.is_empty()
            || !frame.effects.iter().all(|effect| {
                matches!(
                    effect,
                    Effect::Change {
                        kind: Change::GainLife | Change::LoseLife,
                        subject: Subject::Controller,
                        amount: 1..,
                    }
                )
            })
        {
            return Err(unknown("nonMandatoryProgram"));
        }
        let mut triggers = 0usize;
        let mut resolutions = 0usize;
        for &actor in &live {
            if generation == window && first == Some(actor) && intervention.is_some() {
                point = Some(game.clone());
            }
            let command = Command {
                marker: None,
                links23_random: Vec::new(),
                cast23: Vec::new(),
                actor,
                action: Action::Pass {},
                choices: Vec::new(),
                keep_mana: Vec::new(),
            };
            let receipt = execute_action(game, command, &mut tx.fuel, Execution::Witness);
            if let Some(stop) = receipt.failure {
                return Err(match stop {
                    Stop::ChoiceRequired { .. } => unknown("inLoopChoice"),
                    other => other,
                });
            }
            for e in receipt.events {
                match e.event {
                    "triggered" => triggers += 1,
                    "resolveStack" if e.details["resolved"] == true => resolutions += 1,
                    "choice" => return Err(unknown("inLoopChoice")),
                    _ => {}
                }
            }
            game = receipt.state;
            edges += 1;
            if game.outcome.is_some() || game.waiting_for_turn_action() {
                return Err(unknown("noMandatoryClosure"));
            }
        }
        if triggers != 1 || resolutions != 1 {
            return Err(unknown("noMandatoryClosure"));
        }
        let verdict = judge_loop25::mandatory(&start, &encode(&game)?, edges, &live, &declined);
        if matches!(verdict, Mandatory::Open) {
            continue;
        }
        if window > generation || (window != 0 && intervention.is_none()) {
            return Err(illegal("733.5", "invalidWindow"));
        }
        if let Mandatory::Intervene(actor) = verdict {
            if let Some(command) = intervention {
                shortcut::priority_action(&command)?;
                if actor != command.actor || matches!(command.action, Action::Pass {}) {
                    return Err(illegal("733.5", "invalidIntervention"));
                }
                tx.emit(
                    &["733.4", "733.5"],
                    "loopIntervention",
                    json!({"actor":actor,"window":window}),
                );
                return loop25::commit(tx, point.ok_or_else(|| unknown("noResponder"))?, command);
            }
            return Err(Stop::ChoiceRequired {
                shown: Vec::new(),
                actor,
                rule: "733.5",
                options: vec![json!("intervene"), json!("decline")],
            });
        }
        if intervention.is_some() {
            return Err(illegal("733.5", "noResponder"));
        }
        tx.game.outcome = Some(Outcome::Draw);
        tx.emit(
            &["733.4", "733.5", "104.4b"],
            "mandatoryDraw",
            json!({"source":game.stack[0].source,"declined":declines,"edges":edges}),
        );
        return Ok(());
    }
    Err(unknown("periodOutsideWitness"))
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    let request: Request = super::super::json_input::typed_request(&input)
        .map_err(|_| json!({"version":8,"status":"invalidRequest"}))?;
    if request.version != 8 || request.operation != "forcedLoop" {
        return Err(json!({"version":8,"status":"invalidRequest"}));
    }
    let mut fuel = request.fuel.unwrap_or(4096);
    let mut response = check(&request, &mut fuel).unwrap_or_else(|stop| {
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
