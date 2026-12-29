use super::model::{proof_player, wire_player, Cursor, Entry, Outcome, Snapshot, StackEntry, Turn, TurnStep};
use super::{trace, Nat, ObjectId, Pools, State};
use crate::protocol::state::{GameObject, Int, Life};
use crate::turn::{self, Event};
use num_bigint::{BigInt, BigUint, Sign};
use serde_json::{json, Value};

type Payload = (Nat, Vec<GameObject>, Vec<Entry>, Vec<ObjectId>);
pub(super) type Core = turn::State<Payload, Pools, StackEntry>;
pub(super) type Tick = turn::Tick<Payload, Pools, StackEntry>;

fn natural(bytes: Vec<u8>) -> Nat {
    Nat(BigUint::from_bytes_le(&bytes))
}

fn signed(n: &Int) -> turn::Signed {
    let (sign, magnitude) = n.0.to_bytes_le();
    turn::Signed { negative: sign == Sign::Minus, magnitude }
}

fn integer(n: turn::Signed) -> Int {
    let sign = if n.negative { Sign::Minus } else { Sign::Plus };
    Int(BigInt::from_bytes_le(sign, &n.magnitude))
}

impl From<turn::Outcome> for Outcome {
    fn from(value: turn::Outcome) -> Self {
        match value {
            turn::Outcome::Winner(player) => Self::Winner { player: wire_player(player) },
            turn::Outcome::Draw => Self::Draw,
        }
    }
}

impl From<Cursor> for turn::Cursor {
    fn from(value: Cursor) -> Self {
        match value {
            Cursor::BeginStep => Self::BeginStep,
            Cursor::CheckSba { player, passed } => Self::CheckSba(proof_player(player), passed),
            Cursor::Priority { player, passed } => Self::Priority(proof_player(player), passed),
            Cursor::ResolveTop => Self::ResolveTop,
            Cursor::ChooseCast { player, source, passed } =>
                Self::ChooseCast(proof_player(player), (source.0).0.to_bytes_le(), passed),
            Cursor::ChooseDiscard { player, count } =>
                Self::ChooseDiscard(proof_player(player), count.0.to_bytes_le()),
            Cursor::FinishCleanup => Self::FinishCleanup,
            Cursor::GameOver { outcome } => Self::GameOver(match outcome {
                Outcome::Winner { player } => turn::Outcome::Winner(proof_player(player)),
                Outcome::Draw => turn::Outcome::Draw,
            }),
        }
    }
}

impl From<turn::Cursor> for Cursor {
    fn from(value: turn::Cursor) -> Self {
        match value {
            turn::Cursor::BeginStep => Self::BeginStep,
            turn::Cursor::CheckSba(p, passed) => Self::CheckSba { player: wire_player(p), passed },
            turn::Cursor::Priority(p, passed) => Self::Priority { player: wire_player(p), passed },
            turn::Cursor::ResolveTop => Self::ResolveTop,
            turn::Cursor::ChooseCast(p, source, passed) => Self::ChooseCast {
                player: wire_player(p), source: ObjectId(natural(source)), passed,
            },
            turn::Cursor::ChooseDiscard(p, count) =>
                Self::ChooseDiscard { player: wire_player(p), count: natural(count) },
            turn::Cursor::FinishCleanup => Self::FinishCleanup,
            turn::Cursor::GameOver(o) => Self::GameOver { outcome: o.into() },
        }
    }
}

impl Snapshot {
    pub(super) fn core_life(&self) -> turn::Life {
        turn::Life {
            one: signed(&self.game.life.player_one_life),
            two: signed(&self.game.life.player_two_life),
            failed_draw: self.failed_draw.map(proof_player),
        }
    }

    pub(super) fn into_core(self) -> Core {
        Core {
            life: self.core_life(),
            payload: (self.game.next_object_id, self.game.objects, self.catalog, self.tapped),
            turn: turn::Turn {
                number: self.turn.number.0.to_bytes_le(),
                active: proof_player(self.turn.active),
                step: self.turn.step.into(),
                land_played: self.turn.land_played,
            },
            cursor: self.cursor.into(),
            mana: Some(self.mana),
            stack: self.stack,
        }
    }

    pub(super) fn from_core(state: Core) -> Self {
        let (next_object_id, objects, catalog, tapped) = state.payload;
        Self {
            game: State {
                next_object_id,
                objects,
                life: Life {
                    player_one_life: integer(state.life.one),
                    player_two_life: integer(state.life.two),
                },
            },
            turn: Turn {
                number: natural(state.turn.number),
                active: wire_player(state.turn.active),
                step: state.turn.step.into(),
                land_played: state.turn.land_played,
            },
            cursor: state.cursor.into(),
            mana: state.mana.unwrap_or_default(),
            stack: state.stack,
            catalog,
            tapped,
            failed_draw: state.life.failed_draw.map(wire_player),
        }
    }
}

pub(super) fn emit(tick: Tick, events: &mut Vec<Value>) -> Snapshot {
    for event in tick.events {
        match event {
            Event::Passed(p) => trace(events, "priorityPassed",
                json!({"player":wire_player(p)}), &["117.3d","117.4"]),
            Event::StepEnded(step) => trace(events, "stepEnded",
                json!({"step":TurnStep::from(step)}), &["500.2","500.3"]),
            Event::ManaEmptied(previous) => trace(events, "manaEmptied",
                json!({"previous":previous.unwrap_or_default()}), &["106.4"]),
            Event::Checked(o) => trace(events, "sbaChecked",
                json!({"outcome":o.map(Outcome::from)}), &["117.5","704.3","704.5a","704.5b"]),
            Event::Granted(p, passed) => trace(events, "priorityGranted",
                json!({"player":wire_player(p),"passed":passed}), &["117.3","117.5"]),
            Event::Ended(o) => trace(events, "gameEnded",
                json!({"outcome":Outcome::from(o)}), &["104.3b","104.3c","104.4a"]),
        }
    }
    Snapshot::from_core(tick.state)
}
