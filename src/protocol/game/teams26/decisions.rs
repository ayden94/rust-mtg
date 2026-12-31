use super::*;

fn step_event(signal: Signal) -> bool {
    matches!(
        signal,
        Signal::Upkeep
            | Signal::DrawStep
            | Signal::BeginningCombat
            | Signal::EndCombat
            | Signal::EndStep
    )
}

pub(in crate::protocol::game) fn controlled(game: &Game, event: &Occurrence, seat: Seat) -> bool {
    if game.teams26.is_some() && step_event(event.event) {
        game.active_player(seat)
    } else {
        event.actor == seat
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PerPlayer {
    #[serde(default)]
    opponents_only: bool,
    kind: Change,
    amount: u64,
}

impl PerPlayer {
    pub(in crate::protocol::game) fn enqueue(
        self,
        tx: &mut Tx,
        frame: Frame,
        event: &Occurrence,
    ) -> Result<()> {
        if tx.game.teams26.is_none() || !step_event(event.event) {
            return Err(Stop::InvalidState {
                reason: "perPlayerStep",
            });
        }
        for player in tx.game.active_members() {
            if self.opponents_only && !tx.game.opponents(frame.controller, player) {
                continue;
            }
            tx.spend()?;
            let mut instance = frame.clone();
            instance.effects.push(Effect::Change {
                subject: Subject::Player(player),
                kind: self.kind,
                amount: self.amount,
            });
            tx.game.waiting.push(instance);
            tx.emit(&["603.2", "805.4d"], "triggered",
                json!({"controller":frame.controller,"source":frame.source,"actor":player,"signal":event.event}));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    ActiveChange {
        change: Change,
        amount: u64,
    },
    DrawEach {
        count: u64,
    },
    Schedule {
        players: Vec<Seat>,
        action: Schedule,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Schedule {
    ExtraTurn,
    SkipTurn,
    SkipStep(Step),
    ExtraCombatAndMain,
}

impl Instruction {
    pub(in crate::protocol::game) fn apply(&self, tx: &mut Tx, frame: &Frame) -> Result<()> {
        if tx.game.teams26.is_none() {
            return Err(Stop::InvalidRequest {
                reason: "requiresSharedTurns",
            });
        }
        match self {
            Self::ActiveChange { change, amount } => {
                let members = tx.game.active_members();
                if !members.is_empty() {
                    let index = tx.choose(
                        frame.controller,
                        "805.9",
                        members.iter().map(|s| json!(s)).collect(),
                    )?;
                    let effect = Effect::Change {
                        subject: Subject::Player(members[index]),
                        kind: *change,
                        amount: *amount,
                    };
                    effects::continue_branch(tx, frame, &[effect])?;
                }
            }
            Self::DrawEach { count } => {
                if *count == 0 {
                    return Ok(());
                }
                let mut participants = tx.game.apnap();
                while let Some(seat) = tx.next_decision(&mut participants, "805.6a")? {
                    mechanics::change(tx, frame, Target::Player(seat), Change::Draw, *count)?;
                }
            }
            Self::Schedule { players, action } => {
                if players.is_empty()
                    || players.len() > tx.game.players.len()
                    || players.iter().collect::<BTreeSet<_>>().len() != players.len()
                {
                    return Err(Stop::InvalidRequest {
                        reason: "teamSchedule",
                    });
                }
                for &s in players {
                    tx.game.player(s)?;
                }
                for leader in tx.game.leaders() {
                    if !players
                        .iter()
                        .any(|&s| tx.game.live(s) && tx.game.same_side(s, leader))
                    {
                        continue;
                    }
                    tx.spend()?;
                    let shared = tx.game.teams26.as_mut().ok_or(Stop::InvalidState {
                        reason: "sharedTurns",
                    })?;
                    match action {
                        Schedule::ExtraTurn => tx.game.extra_turns.insert(0, leader),
                        Schedule::SkipTurn => shared.skip_turns.push(leader),
                        Schedule::SkipStep(step) => shared.skip_steps.push((leader, *step)),
                        Schedule::ExtraCombatAndMain => {
                            if tx.game.active != leader {
                                continue;
                            }
                            if !matches!(tx.game.step, Step::PrecombatMain | Step::PostcombatMain) {
                                return Err(unsupported("500.8", "extraCombatOutsideMain"));
                            }
                            shared.extra_combats.push(leader);
                        }
                    }
                    tx.emit(
                        &["805.8"],
                        "teamScheduled",
                        json!({"primary":leader,"action":action}),
                    );
                }
            }
        }
        Ok(())
    }
}
