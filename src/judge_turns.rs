use vstd::prelude::*;

verus! {

// CR 514.1: the discard is minimal, even for an empty hand or a zero limit.
pub fn excess(hand: u64, limit: u64) -> (count: u64)
    ensures
        count <= hand,
        hand as int - count as int <= limit as int,
        count > 0 ==> hand as int - count as int == limit as int,
        count == 0 <==> hand <= limit,
{
    hand.saturating_sub(limit)
}

pub fn next_turn(current: u64) -> (next: Option<u64>)
    ensures
        match next {
            Some(n) => n as int == current as int + 1,
            None => current == u64::MAX,
        },
{
    if current == u64::MAX { None } else { Some(current + 1) }
}

}
