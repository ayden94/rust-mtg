//! Checked keyword quantities and intervening conditions.
use vstd::prelude::*;

verus! {
pub fn scale(n: u64, count: u64) -> (out: Option<u64>)
    ensures
        out.is_some() <==> n as int * count <= u64::MAX,
        out matches Some(v) ==> v as int == n as int * count,
{
    n.checked_mul(count)
}

pub fn chapter(before: u64, after: u64, number: u64, entry_turn: bool) -> (yes: bool)
    ensures
        yes <==> before < number && number <= after && (!entry_turn || number == after),
        yes && entry_turn ==> before < after && number == after,
{
    if number <= before { false }
    else if entry_turn { number == after }
    else { number <= after }
}

pub fn increment(spent: u64, power: i64, toughness: i64) -> (yes: bool)
    ensures yes <==> spent as int > power as int || spent as int > toughness as int,
{
    let lower = if power < toughness { power } else { toughness };
    lower < 0 || spent > lower as u64
}

pub fn colors(payment: &[u64; 6]) -> (count: u64)
    ensures
        count <= 5,
        count as int == (if payment[0] != 0 { 1int } else { 0 })
            + (if payment[1] != 0 { 1int } else { 0 })
            + (if payment[2] != 0 { 1int } else { 0 })
            + (if payment[3] != 0 { 1int } else { 0 })
            + (if payment[4] != 0 { 1int } else { 0 }),
{
    let w: u64 = if payment[0] > 0 { 1 } else { 0 };
    let u: u64 = if payment[1] > 0 { 1 } else { 0 };
    let b: u64 = if payment[2] > 0 { 1 } else { 0 };
    let r: u64 = if payment[3] > 0 { 1 } else { 0 };
    let g: u64 = if payment[4] > 0 { 1 } else { 0 };
    w + u + b + r + g
}
}
