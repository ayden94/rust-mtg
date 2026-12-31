//! Conservative CR 733.4 path for a self-retriggering mandatory life loop.
//! A pass-only shortcut is never enough to enter this path.
use super::*;
use crate::judge_loop::{forced, Verdict};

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
    let initial = &request.state;
    initial.validate()?;
    if initial.variant != Variant::Ordinary || initial.players.len() != 2 {
        return Err(unsupported("104.4f", "requiresOrdinaryDuel"));
    }
    let mut declined = [false; 2];
    for &seat in &request.declined {
        if !initial.live(seat) || declined[usize::from(seat)] {
            return Err(illegal("733.5", "invalidDecline"));
        }
        declined[usize::from(seat)] = true;
    }
    if initial.apnap().len() != 2
        || initial.outcome.is_some()
        || !initial.passed.is_empty()
        || !initial.waiting.is_empty()
        || initial.waiting_for_turn_action()
        || initial.active != initial.priority
        || !initial.replacements.is_empty()
    {
        return Err(unknown("unprovenCheckpoint"));
    }
    let [frame] = initial.stack.as_slice() else {
        return Err(unknown("singleTriggerRequired"));
    };
    if frame.spell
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
    let mut stable = Tx::stage(initial, Vec::new(), *fuel);
    let settled = settle::stabilize(&mut stable);
    *fuel = stable.fuel;
    settled?;
    let encode = |game: &Game| serde_json::to_vec(game).map_err(|_| capacity());
    let start = encode(initial)?;
    if encode(&stable.game)? != start {
        return Err(unknown("unstableCheckpoint"));
    }
    // Derive both passes, rather than trusting a caller-supplied action list.
    // A matching new frame after actual removal proves trigger provenance
    // for the next round; a fabricated initial frame alone cannot do so.
    let mut game = stable.game;
    let mut trigger_count = 0usize;
    let mut resolutions = 0usize;
    for actor in initial.apnap() {
        let command = Command {
            links23_random: Vec::new(),
            cast23: Vec::new(),
            actor,
            action: Action::Pass {},
            choices: Vec::new(),
            keep_mana: Vec::new(),
        };
        let receipt = execute_action(game, command, fuel);
        if let Some(stop) = receipt.failure {
            return Err(match stop {
                Stop::ChoiceRequired { .. } => unknown("inLoopChoice"),
                other => other,
            });
        }
        for e in receipt.events {
            match e.event {
                "triggered"
                    if e.details["source"] == frame.source && e.details["signal"] == "gainLife" =>
                {
                    trigger_count += 1
                }
                "resolveStack" if e.details["resolved"] == true => resolutions += 1,
                "choice" => return Err(unknown("inLoopChoice")),
                _ => {}
            }
        }
        game = receipt.state;
    }
    let mandatory = trigger_count == 1 && resolutions == 1;
    match forced(&start, &encode(&game)?, mandatory, &declined) {
        Verdict::Unproven => Err(unknown("noMandatoryClosure")),
        Verdict::Ask => {
            let actor = initial
                .apnap()
                .into_iter()
                .find(|&p| !declined[usize::from(p)])
                .ok_or_else(|| unknown("noResponder"))?;
            Err(Stop::ChoiceRequired {
                shown: Vec::new(),
                actor,
                rule: "733.5",
                options: vec![json!("intervene"), json!("decline")],
            })
        }
        Verdict::Draw => {
            game.outcome = Some(Outcome::Draw);
            Ok(json!({
                "status":"gameOver", "state":game,
                "events":[{"event":"mandatoryDraw","rules":["733.4","733.5","104.4b"],
                    "details":{"source":frame.source,"declined":request.declined}}]
            }))
        }
    }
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
        Some("illegal" | "invalidState")
    ) {
        Err(response)
    } else {
        Ok(response)
    }
}
