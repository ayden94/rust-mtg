//! Cost arithmetic for CR 702.48, 702.51, 702.66, 702.126, 702.132 and 702.150.
use vstd::prelude::*;

verus! {

// Match each colored/colorless symbol first. Excess becomes generic reduction.
pub fn offering(required: u64, offered: u64) -> (pair: (u64, u64))
    ensures
        pair.0 <= required,
        pair.1 <= offered,
        pair.0 == 0 || pair.1 == 0,
        pair.0 as int + offered == pair.1 as int + required,
{
    if offered > required {
        (0, offered - required)
    } else {
        (required - offered, 0)
    }
}

// Unlike a reduction, every substitution must match an unpaid symbol.
pub fn substitute(remaining: u64, amount: u64) -> (rest: Option<u64>)
    ensures
        rest.is_some() <==> amount <= remaining,
        rest matches Some(n) ==> n as int + amount == remaining as int,
{
    remaining.checked_sub(amount)
}

pub fn loyalty(base: u64, paid: u64) -> (n: u64)
    ensures
        n <= base,
        2 * paid >= base ==> n == 0,
        2 * paid < base ==> n as int + 2 * paid == base as int,
{
    if paid > base / 2 {
        0
    } else {
        base - 2 * paid
    }
}

// One spell can use only one alternative, including a free cast.
pub fn alternative(already: bool, choices: &[bool]) -> (ok: bool)
    ensures
        ok ==> forall|i: int| 0 <= i < choices.len() && choices@[i] ==> !already,
        ok ==> forall|i: int, j: int| 0 <= i < j < choices.len() ==> !(choices@[i] && choices@[j]),
{
    let mut used = already;
    let mut i = 0usize;
    while i < choices.len()
        invariant
            i <= choices.len(),
            already ==> used,
            forall|j: int| 0 <= j < i && choices@[j] ==> used && !already,
            forall|j: int, k: int| 0 <= j < k < i ==> !(choices@[j] && choices@[k]),
        decreases choices.len() - i,
    {
        if choices[i] {
            if used {
                return false;
            }
            used = true;
        }
        i += 1;
    }
    true
}

}
