use crate::progression::Outcome;
use vstd::prelude::*;

verus! {

// The two contributions are one payment. Neither teammate can spend the
// other's already committed life, even if both amounts fit separately.
pub fn pay_pair(life: i64, first: u64, second: u64, prohibited: bool) -> (rest: Option<i64>)
    ensures
        rest.is_some() <==> (first == 0 && second == 0)
            || (!prohibited && first as int + second as int <= life as int),
        rest matches Some(n) ==> n as int + first as int + second as int == life as int,
{
    if prohibited && (first != 0 || second != 0) {
        return None;
    }
    let after = crate::judge_casting::spend_life(life, first)?;
    crate::judge_casting::spend_life(after, second)
}

// The amount need not fit a signed i64, even when both endpoints do.
pub fn change_life(life: i64, amount: u64, gain: bool) -> (result: Option<i64>)
    ensures ({
        let total = if gain { life as int + amount as int } else { life as int - amount as int };
        &&& result.is_some() <==> i64::MIN as int <= total <= i64::MAX as int
        &&& result matches Some(n) ==> n as int == total
    }),
{
    let total = if gain { life as i128 + amount as i128 } else { life as i128 - amount as i128 };
    if total < i64::MIN as i128 || total > i64::MAX as i128 {
        None
    } else {
        Some(total as i64)
    }
}

pub struct Pool {
    pub life: i64,
    pub poison: u64,
    pub failed_draw: bool,
    pub protected: bool,
}

pub open spec fn loses(team: Pool) -> bool {
    !team.protected && (team.life <= 0 || team.poison >= 15 || team.failed_draw)
}

fn loss(team: Pool) -> (lost: bool)
    ensures lost == loses(team),
{
    !team.protected && (team.life <= 0 || team.poison >= 15 || team.failed_draw)
}

pub fn settle(a: Pool, b: Pool) -> (outcome: Option<Outcome>)
    ensures
        outcome == None <==> !loses(a) && !loses(b),
        outcome == Some(Outcome::Draw) <==> loses(a) && loses(b),
        outcome == Some(Outcome::Winner(crate::life::Player::One)) <==> !loses(a) && loses(b),
        outcome == Some(Outcome::Winner(crate::life::Player::Two)) <==> loses(a) && !loses(b),
{
    crate::progression::settle_losses(loss(a), loss(b))
}

}
