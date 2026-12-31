//! Nested finite proposals. Every syntactic repeat must close on the complete
//! board, not merely on the variables its proposer expects to change.
use super::*;
use crate::{judge_loop, judge_loop25};
mod schema;
pub use schema::{Instruction, Node, Response};

fn width(body: &[Node]) -> Result<usize> {
    if body.is_empty() {
        return Err(illegal("733.2a", "emptyProposal"));
    }
    body.iter().try_fold(0usize, |total, node| {
        let span = match node {
            Node::Command(_) => 1,
            Node::Repeat(r) if r.times == 0 => return Err(illegal("733.2a", "emptyProposal")),
            Node::Repeat(r) => width(&r.body)?
                .checked_mul(usize::try_from(r.times).map_err(|_| capacity())?)
                .ok_or_else(capacity)?,
        };
        total.checked_add(span).ok_or_else(capacity)
    })
}

struct Witness<'a> {
    before: Game,
    command: &'a Command,
    choosers: Vec<Seat>,
}

struct Replay<'a> {
    game: Game,
    selected: Option<Witness<'a>>,
    voluntary: bool,
    fuel: u64,
}

impl<'a> Replay<'a> {
    fn sequence(&mut self, body: &'a [Node], mut point: Option<usize>) -> Result<()> {
        for node in body {
            let span = width(std::slice::from_ref(node))?;
            let inside = point.filter(|p| *p < span);
            match node {
                Node::Repeat(r) => {
                    let start = bytes(&self.game)?;
                    let unit = width(&r.body)?;
                    let position = inside.unwrap_or(span);
                    self.sequence(&r.body, inside.map(|p| p % unit))?;
                    if judge_loop25::checkpoint(
                        &start,
                        &bytes(&self.game)?,
                        unit,
                        r.times,
                        u64::try_from(position).map_err(|_| capacity())?,
                    ) != Some(position % unit)
                    {
                        return Err(nonclosure());
                    }
                }
                Node::Command(command) => {
                    shortcut::priority_action(command)?;
                    let receipt = execute_action(
                        self.game.clone(),
                        (**command).clone(),
                        &mut self.fuel,
                        Execution::Witness,
                    );
                    if let Some(stop) = receipt.failure {
                        return Err(stop);
                    }
                    if receipt.state.outcome.is_some() || receipt.state.waiting_for_turn_action() {
                        return Err(unsupported("733.2a", "notPriorityEndpoint"));
                    }
                    self.voluntary |= !matches!(command.action, Action::Pass {});
                    let before = std::mem::replace(&mut self.game, receipt.state);
                    if inside.is_some() {
                        self.selected = Some(Witness {
                            before,
                            command,
                            choosers: receipt
                                .events
                                .into_iter()
                                .filter(|e| e.event == "choice")
                                .map(|e| {
                                    serde_json::from_value(e.details["actor"].clone())
                                        .map_err(|_| nonclosure())
                                })
                                .collect::<Result<_>>()?,
                        });
                    }
                }
            }
            point = point.and_then(|p| p.checked_sub(span));
        }
        Ok(())
    }
}

fn bytes(game: &Game) -> Result<Vec<u8>> {
    serde_json::to_vec(game).map_err(|_| capacity())
}

fn nonclosure() -> Stop {
    Stop::Indeterminate {
        rule: "733.1b",
        reason: "noExactClosure",
    }
}

fn ask(actor: Seat, rule: &'static str, options: Vec<Value>) -> Stop {
    Stop::ChoiceRequired {
        actor,
        rule,
        options,
        shown: Vec::new(),
    }
}

pub(super) fn perform(tx: &mut Tx, actor: Seat, instruction: Instruction) -> Result<()> {
    shortcut::check_stack(&tx.game)?;
    if !tx.game.same_side(actor, tx.game.priority)
        || tx.game.waiting_for_turn_action()
        || tx.game.apnap().len() < 2
    {
        return Err(illegal("733.2a", "proposerPriority"));
    }
    let (rounds, body, responses, intervention, answers) = match instruction {
        Instruction::Exact {
            rounds,
            body,
            responses,
            intervention,
            answers,
        } => (rounds, body, responses, intervention, answers),
        Instruction::Mandatory {
            declined,
            intervention,
            window,
        } => return forced::mandatory(tx, &declined, intervention, window),
    };
    if rounds == 0 {
        return Err(illegal("733.2a", "emptyProposal"));
    }
    let original = bytes(&tx.game)?;
    settle::stabilize(tx)?;
    if original != bytes(&tx.game)? {
        return Err(illegal("117.5", "unstableCheckpoint"));
    }
    let len = width(&body)?;
    let mut end = (rounds, 0, None);
    let mut previous = actor;
    let mut chosen = None;
    let mut replay = Replay {
        game: tx.game.clone(),
        fuel: tx.fuel,
        selected: None,
        voluntary: false,
    };
    for response in responses {
        let responder = match response {
            Response::Accept { actor } | Response::Shorten { actor, .. } => actor,
        };
        if responder == actor || tx.game.next(previous)? != responder {
            return Err(illegal("733.2b", "responseOrder"));
        }
        previous = responder;
        if let Response::Shorten {
            round,
            index,
            choice,
            ..
        } = response
        {
            if (round, index, choice) >= end || index >= len || round >= rounds {
                return Err(illegal("733.2b", "invalidCheckpoint"));
            }
            let result = replay.sequence(&body, Some(index));
            tx.fuel = replay.fuel;
            result?;
            if !judge_loop::certify(&original, &bytes(&replay.game)?, len, rounds, round, index) {
                return Err(nonclosure());
            }
            let witness = replay.selected.take().ok_or_else(nonclosure)?;
            let owns = choice.map_or(witness.command.actor == responder, |i| {
                witness.choosers.get(i) == Some(&responder)
            });
            if !owns {
                return Err(illegal("733.2b", "foreignCheckpoint"));
            }
            chosen = Some((responder, witness));
            end = (round, index, choice);
        }
    }
    let next = tx.game.next(previous)?;
    if next != actor {
        return Err(ask(next, "733.2b", vec![json!("accept"), json!("shorten")]));
    }
    if chosen.is_none() {
        let result = replay.sequence(&body, None);
        tx.fuel = replay.fuel;
        result?;
        if !judge_loop::certify(&original, &bytes(&replay.game)?, len, rounds, rounds, 0) {
            return Err(nonclosure());
        }
    }
    if !replay.voluntary {
        return Err(Stop::Indeterminate {
            rule: "733.4",
            reason: "mandatoryLoopUnproven",
        });
    }
    tx.emit(
        &["733.2a", "733.2b", "733.2c"],
        "shortcut",
        json!({"round":end.0,"index":end.1,"choice":end.2}),
    );
    match (chosen, end.2, intervention, answers) {
        (None, None, None, None) => Ok(()),
        (Some((responder, w)), None, Some(alternative), None) => {
            if alternative.actor != responder {
                return Err(illegal("733.2c", "wrongIntervenor"));
            }
            shortcut::priority_action(&alternative)?;
            // Only certify changes between pass and a play: changing ignored
            // fields or swapping equivalent play/cast syntax is not evidence.
            if matches!(alternative.action, Action::Pass {})
                == matches!(w.command.action, Action::Pass {})
            {
                return Err(unsupported("733.2c", "distinctPriorityPlayUnproven"));
            }
            commit(tx, w.before, alternative)
        }
        (Some((actor, _)), None, None, None) => {
            Err(ask(actor, "733.2c", vec![json!("differentPriorityPlay")]))
        }
        (Some((actor, w)), Some(i), None, answers) => {
            let mut cmd = w.command.clone();
            cmd.choices = judge_loop25::alternative(
                &cmd.choices,
                &w.choosers,
                i,
                actor,
                answers.as_deref().unwrap_or_default(),
            )
            .ok_or_else(|| illegal("733.2c", "unchangedChoice"))?;
            commit(tx, w.before, cmd)
        }
        _ => Err(illegal("733.2c", "interventionShape")),
    }
}

pub(super) fn commit(tx: &mut Tx, before: Game, command: Command) -> Result<()> {
    let receipt = execute_action(before, command, &mut tx.fuel, Execution::Intervention);
    if let Some(stop) = receipt.failure {
        return Err(stop);
    }
    tx.game = receipt.state;
    tx.events.extend(receipt.events);
    Ok(())
}
