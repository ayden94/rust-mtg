//! Resource arithmetic for CR 701.59 and 701.67.
use vstd::prelude::*;

verus! {

// Accumulate a decreasing deficit: an arbitrarily large overpayment
// never needs to fit into a machine-word running total.
pub fn shortfall(needed: u64, value: u64) -> (rest: u64)
    ensures
        rest == 0 <==> value >= needed,
        value < needed ==> rest as int + value == needed as int,
        rest <= needed,
{
    needed.saturating_sub(value)
}

pub fn eligible(controlled: bool, tapped: bool, artifact: bool, creature: bool) -> (ok: bool)
    ensures ok <==> controlled && !tapped && (artifact || creature),
{
    controlled && !tapped && (artifact || creature)
}

pub fn substitute(locked: u64, component: u64, taps: usize) -> (rest: Option<u64>)
    ensures
        rest.is_some() <==> taps <= component && taps <= locked,
        rest matches Some(n) ==> n as int + taps == locked as int
            && n as int >= locked as int - component,
{
    if taps as u64 > component || taps as u64 > locked {
        None
    } else {
        Some(locked - taps as u64)
    }
}

}
