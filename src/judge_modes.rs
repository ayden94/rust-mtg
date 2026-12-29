use vstd::prelude::*;

verus! {

pub fn count_allowed(minimum: u8, maximum: u8, count: usize) -> (ok: bool)
    ensures ok <==> minimum as int <= count as int <= maximum as int,
{
    minimum as usize <= count && count <= maximum as usize
}

// The occurrences arrive in printed order. Equal adjacent indices then
// cover every repeat, including nonadjacent choices in the announcement.
pub fn occurrence(index: usize, previous: Option<usize>, repeat: bool,
                  eligible: bool, weight: u16, remaining: u16) -> (rest: Option<u16>)
    ensures
        rest.is_some() <==> (eligible && 0 < weight <= remaining
            && (previous.is_none() || previous.unwrap() < index
                || (repeat && previous.unwrap() == index))),
        rest matches Some(n) ==> n as int + weight == remaining as int && n < remaining,
{
    if !eligible || weight == 0 || weight > remaining {
        return None;
    }
    if let Some(last) = previous {
        if last > index || (last == index && !repeat) {
            return None;
        }
    }
    Some(remaining - weight)
}

// Player and object numbers inhabit disjoint ranges in this key space.
pub fn target_key(player: bool, id: u64) -> (key: u128)
    ensures
        player ==> key == id as int,
        !player ==> key as int == u64::MAX as int + 1 + id,
        player <==> key <= u64::MAX as int,
{
    if player { id as u128 } else { u64::MAX as u128 + 1 + id as u128 }
}

pub fn fresh_in_group(prior: &[u128], key: u128) -> (ok: bool)
    ensures ok <==> forall|j: int| 0 <= j < prior.len() ==> prior@[j] != key,
{
    let mut i = 0usize;
    while i < prior.len()
        invariant
            i <= prior.len(),
            forall|j: int| 0 <= j < i ==> prior@[j] != key,
        decreases prior.len() - i,
    {
        if prior[i] == key {
            assert(prior@[i as int] == key);
            return false;
        }
        i += 1;
    }
    true
}

pub fn eligible(required: Option<usize>, alternative: Option<usize>,
                additions_met: bool, minimum_x: u64, x: u64, window: bool) -> (ok: bool)
    ensures ok <==> (window && additions_met && minimum_x <= x
        && (required.is_none() || required == alternative)),
{
    match required {
        None => window && additions_met && minimum_x <= x,
        Some(i) => match alternative {
            None => false,
            Some(j) => i == j && window && additions_met && minimum_x <= x,
        },
    }
}

}
