use super::*;
use crate::judge_random::{lowest, result_of, wins};
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Side {
    Heads,
    Tails,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Flip {
        result: Side,
        forced: Option<Side>,
        heads: Vec<Effect>,
        tails: Vec<Effect>,
    },
    Call {
        result: Side,
        forced: Option<Side>,
        call: Option<Side>,
        #[serde(default, rename = "forceWin")]
        force_win: bool,
        win: Vec<Effect>,
        lose: Vec<Effect>,
    },
    Roll {
        sides: u32,
        count: u16,
        rounds: Vec<Round>,
        #[serde(default)]
        modifier: i32,
        ignore: Option<Ignore>,
        #[serde(default)]
        table: Vec<Row>,
        #[serde(default)]
        doubles: Vec<Effect>,
    },
    Planar {},
}

impl Instruction {
    pub(super) fn contains_division(&self) -> bool {
        use super::admission::contains_division;
        match self {
            Self::Flip { heads, tails, .. } => contains_division(heads) || contains_division(tails),
            Self::Call { win, lose, .. } => contains_division(win) || contains_division(lose),
            Self::Roll { table, doubles, .. } => {
                contains_division(doubles)
                    || table.iter().any(|row| contains_division(&row.effects))
            }
            Self::Planar {} => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Ignore {
    Lowest,
    Choose,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Round {
    rolls: Vec<u32>,
    reroll: Option<Reroll>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Reroll {
    index: usize,
    result: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    min: i64,
    max: Option<i64>,
    effects: Vec<Effect>,
    #[serde(default)]
    again: bool,
}

// Fuel alone cannot bound native stack use when callers supply their own budget.
thread_local! {
    static DEPTH: Cell<u8> = const { Cell::new(0) };
}

fn run(tx: &mut Tx, frame: &Frame, branch: &[Effect]) -> Result<()> {
    if branch.is_empty() || tx.game.outcome.is_some() {
        return Ok(());
    }
    // A fresh resolve cannot reconstruct the parent's 608.2b target snapshot.
    if !frame.targets.is_empty() {
        return Err(unsupported("608.2b", "targetedRandomBranch"));
    }
    DEPTH.with(|depth| {
        let previous = depth.get();
        if previous >= 8 {
            return Err(capacity());
        }
        depth.set(previous + 1);
        // Repeated rounds must not clone the parent (including all future rolls).
        let nested = Frame {
            pending_target: None,
            battle_trigger: frame.battle_trigger,
            resources: frame.resources.clone(),
            announced_x: frame.announced_x,
            ward_key: None,
            revealed: Vec::new(),
            transform_epoch: frame.transform_epoch,
            target_groups: Vec::new(),
            target_group_ids: Vec::new(),
            condition: None,
            resolved_targets: None,
            source: frame.source,
            controller: frame.controller,
            spell: frame.spell,
            targets: Vec::new(),
            effects: branch.to_vec(),
            target_kind: frame.target_kind,
            distribution: frame.distribution.clone(),
            last_known: frame.last_known.clone(),
            last_controller: frame.last_controller,
            related: frame.related,
            related_components: frame.related_components.clone(),
        };
        let result = effects::resolve(tx, &nested);
        depth.set(previous);
        result
    })
}

pub(super) fn apply(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    let player = frame.controller;
    match instruction {
        Instruction::Planar {} => Err(unsupported("706.7", "planarDie")),
        Instruction::Flip {
            result,
            forced,
            heads,
            tails,
        } => {
            let side = forced.unwrap_or(*result);
            tx.irreversible = true;
            tx.emit(
                &["705.1", "705.2", "705.3"],
                "coinFlipped",
                json!({"player":player,"result":side}),
            );
            run(tx, frame, if side == Side::Heads { heads } else { tails })
        }
        Instruction::Call {
            result,
            forced,
            call,
            force_win,
            win,
            lose,
        } => {
            let called = match call {
                Some(side) => *side,
                None => {
                    let sides = [Side::Heads, Side::Tails];
                    sides[tx.choose(player, "705.2", vec![json!("heads"), json!("tails")])?]
                }
            };
            let side = forced.unwrap_or(*result);
            let won = wins(called == Side::Heads, side == Side::Heads, *force_win);
            tx.irreversible = true;
            tx.emit(
                &["705.1", "705.2", "705.3"],
                "coinFlipped",
                json!({"player":player,"result":side,"call":called,"won":won}),
            );
            run(tx, frame, if won { win } else { lose })
        }
        Instruction::Roll {
            sides,
            count,
            rounds,
            modifier,
            ignore,
            table,
            doubles,
        } => {
            let count = usize::from(*count);
            if *sides == 0 || count == 0 || (count == 1 && ignore.is_some()) {
                return Err(illegal("706.1", "diceCountOrSides"));
            }
            if !doubles.is_empty() && count != 2 + usize::from(ignore.is_some()) {
                return Err(illegal("706.5", "expectedPair"));
            }
            check_table(tx, table)?;
            let mut rounds = rounds.iter();
            loop {
                tx.spend()?;
                let round = rounds
                    .next()
                    .ok_or_else(|| illegal("706.3c", "missingRound"))?;
                if round.rolls.len() != count {
                    return Err(illegal("706.1", "wrongRollCount"));
                }
                let (total, pair) = round.resolve(tx, player, *sides, *modifier, *ignore)?;
                let mut again = false;
                for row in table {
                    tx.spend()?;
                    if total >= row.min && row.max.is_none_or(|max| total <= max) {
                        run(tx, frame, &row.effects)?;
                        again = row.again;
                        break;
                    }
                }
                if pair {
                    run(tx, frame, doubles)?;
                }
                if tx.game.outcome.is_some() {
                    return Ok(());
                }
                if !again {
                    return if rounds.next().is_some() {
                        Err(illegal("706.3c", "unusedRound"))
                    } else {
                        Ok(())
                    };
                }
            }
        }
    }
}

fn check_table(tx: &mut Tx, table: &[Row]) -> Result<()> {
    let mut previous: Option<&Row> = None;
    for row in table {
        tx.spend()?;
        if row.max.is_some_and(|max| max < row.min)
            || previous.is_some_and(|prev| prev.max.is_none_or(|max| max >= row.min))
        {
            return Err(illegal("706.3a", "invalidTable"));
        }
        previous = Some(row);
    }
    Ok(())
}

impl Round {
    fn resolve(
        &self,
        tx: &mut Tx,
        player: Seat,
        sides: u32,
        modifier: i32,
        ignore: Option<Ignore>,
    ) -> Result<(i64, bool)> {
        for &roll in &self.rolls {
            tx.spend()?;
            if result_of(sides, roll, 0).is_none() {
                return Err(illegal("706.1a", "invalidFace"));
            }
        }
        tx.irreversible = true;
        let mut rolls = self.rolls.clone();
        if let Some(reroll) = &self.reroll {
            if result_of(sides, reroll.result, 0).is_none() {
                return Err(illegal("706.1a", "invalidFace"));
            }
            let roll = rolls
                .get_mut(reroll.index)
                .ok_or_else(|| illegal("706.2b", "invalidReroll"))?;
            *roll = reroll.result;
        }
        let ignored = if let Some(mode) = ignore {
            let minimum = match mode {
                Ignore::Lowest => lowest(&rolls),
                Ignore::Choose => None,
            };
            let mut indices = Vec::new();
            let mut options = Vec::new();
            for (index, &natural) in rolls.iter().enumerate() {
                tx.spend()?;
                if minimum.is_none_or(|low| natural == low) {
                    indices.push(index);
                    options.push(json!({"index":index,"natural":natural}));
                }
            }
            Some(indices[tx.choose(player, "706.6", options)?])
        } else {
            None
        };
        let mut natural = Vec::new();
        let mut results = Vec::new();
        let mut total = 0i64;
        for (index, roll) in rolls.into_iter().enumerate() {
            tx.spend()?;
            if Some(index) == ignored {
                continue;
            }
            let result =
                result_of(sides, roll, modifier).ok_or_else(|| illegal("706.1a", "invalidFace"))?;
            total = total.checked_add(result).ok_or_else(capacity)?;
            natural.push(roll);
            results.push(result);
        }
        let pair = results.len() == 2 && results[0] == results[1];
        tx.emit(
            &["706.1a", "706.2", "706.2b", "706.5", "706.6"],
            "diceRolled",
            json!({"player":player,"sides":sides,"natural":natural,"results":results,
                "total":total,"doubles":pair}),
        );
        Ok((total, pair))
    }
}
