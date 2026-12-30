use vstd::prelude::*;

verus! {

// CR 701.68b and 118.11: test the proposal, not its replacement outcome.
// The adapter has already selected controlled creatures in layer order.
pub fn can_pay_blight(count: u64, prohibited: bool) -> (eligible: bool)
    ensures
        eligible <==> !(count > 0 && prohibited),
{
    count == 0 || !prohibited
}

// The optional menu prepends exactly one decline to the eligible identities.
pub fn blight_choice(ids: &[u64], pick: usize) -> (chosen: Option<u64>)
    ensures
        chosen.is_some() <==> 0 < pick <= ids.len(),
        chosen.is_some() ==> chosen.unwrap() == ids@[pick as int - 1],
{
    if pick == 0 || pick > ids.len() { None } else { Some(ids[pick - 1]) }
}

pub fn owned_lesson(player: u8, owner: u8, instant: bool, sorcery: bool, lesson: bool)
    -> (eligible: bool)
    ensures
        eligible <==> player == owner && (instant || sorcery) && lesson,
{
    player == owner && lesson && (instant || sorcery)
}

// CR 701.39a: the witness establishes the threshold, not the choice
// among tied creatures. The caller presents every tie to the player.
pub fn least_toughness(stats: &[i64]) -> (result: Option<usize>)
    ensures
        result.is_none() <==> stats.len() == 0,
        result.is_some() ==> {
            &&& result.unwrap() < stats.len()
            &&& forall|j: int| 0 <= j < stats.len() ==>
                stats@[result.unwrap() as int] <= (#[trigger] stats@[j])
        },
{
    if stats.is_empty() {
        return None;
    }
    let mut best = 0usize;
    let mut i = 1usize;
    while i < stats.len()
        invariant
            best < i <= stats.len(),
            forall|j: int| 0 <= j < i ==> stats@[best as int] <= (#[trigger] stats@[j]),
        decreases stats.len() - i,
    {
        if stats[i] < stats[best] {
            best = i;
        }
        i += 1;
    }
    Some(best)
}

// CR 701.34a and 701.46a compute proposed additions, before replacements.
// The post-replacement total, not this proposal, must fit the counter slot.
pub fn proliferate_delta(current: u64) -> (amount: u64)
    ensures
        current == 0 ==> amount == 0,
        current > 0 ==> amount == 1,
{
    if current == 0 { 0 } else { 1 }
}

pub fn adapt_delta(plus: u64, count: u64) -> (amount: u64)
    ensures
        plus == 0 ==> amount == count,
        plus > 0 ==> amount == 0,
{
    if plus == 0 { count } else { 0 }
}

}
