use vstd::prelude::*;

verus! {
pub open spec fn prefix(paid: Seq<usize>, key: usize, end: nat) -> nat
    decreases end,
{
    if end == 0 { 0 } else {
        prefix(paid, key, (end-1) as nat) + if paid[end-1] == key { 1nat } else { 0nat }
    }
}

/// Payments for other instances cannot contribute to this trigger.
pub fn payments(paid: &[usize], key: usize) -> (n: usize)
    ensures n == prefix(paid@, key, paid.len() as nat), n <= paid.len(),
{
    let mut i = 0usize;
    let mut count = 0usize;
    while i < paid.len()
        invariant i <= paid.len(), count <= i, count == prefix(paid@, key, i as nat),
        decreases paid.len() - i,
    {
        if paid[i] == key { count += 1; }
        i += 1;
        assert(count == prefix(paid@, key, i as nat));
    }
    count
}
/// Resolution uses the pre-cast count for storm but the live count for gravestorm.
pub fn count(grave: bool, prior_casts: u64, current_graves: u64) -> (n: u64)
    ensures (!grave ==> n == prior_casts), (grave ==> n == current_graves),
{ if grave { current_graves } else { prior_casts } }

/// Convert a decrease of signed life totals to the exact unsigned loss, even
/// when a player's total passes below zero.
pub fn lost(before: i64, after: i64) -> (n: u64)
    ensures before > after ==> n as int == before as int - after as int,
            before <= after ==> n == 0,
{
    if before > after { ((before as i128) - (after as i128)) as u64 } else { 0 }
}
}
