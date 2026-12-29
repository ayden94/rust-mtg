use vstd::prelude::*;

verus! {

// CR 701.12c: compute the proposed gain/loss from both old totals.
// A replacement modifies the proposal, not the feasibility check.
pub fn life_exchange(low: i64, high: i64, gain_allowed: bool, loss_allowed: bool)
    -> (delta: u64)
    ensures
        low < high && gain_allowed && loss_allowed ==> delta as int == high as int - low as int,
        low >= high || !gain_allowed || !loss_allowed ==> delta == 0,
{
    if low < high && gain_allowed && loss_allowed {
        ((high as i128) - (low as i128)) as u64
    } else {
        0
    }
}

pub fn control_pair(first: Option<u8>, second: Option<u8>) -> (pair: Option<(u8, u8)>)
    ensures
        pair.is_some() <==> first.is_some() && second.is_some() && first != second,
        pair.is_some() ==> pair.unwrap() == (second.unwrap(), first.unwrap()),
{
    match (first, second) {
        (Some(a), Some(b)) if a != b => Some((b, a)),
        _ => None,
    }
}

pub fn wins_clash(value: Option<u64>, other: Option<u64>) -> (won: bool)
    ensures
        won <==> value.is_some() && (other.is_none() || value.unwrap() > other.unwrap()),
{
    match (value, other) {
        (Some(a), Some(b)) => a > b,
        (Some(_), None) => true,
        _ => false,
    }
}

}
