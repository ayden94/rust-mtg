//! Time travel eligibility and payment of negative loyalty symbols.
use vstd::prelude::*;

verus! {
pub fn time_candidate(time: u64, controlled_permanent: bool, owned_exile: bool, suspend: bool)
    -> (eligible: bool)
    ensures eligible == (time > 0 && (controlled_permanent || (owned_exile && suspend))),
{
    time != 0 && (controlled_permanent || (owned_exile && suspend))
}

pub fn pay_loyalty(balance: u64, cost: u64, used: bool) -> (remaining: Option<u64>)
    ensures
        remaining.is_some() == (!used && balance >= cost),
        remaining matches Some(n) ==> n as int + cost == balance,
{
    if used { None } else { balance.checked_sub(cost) }
}
}
