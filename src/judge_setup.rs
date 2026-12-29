use vstd::prelude::*;

verus! {

// Round zero is the initial deal. A zero-card hand is legal, but final.
pub fn opening_counts(round: u64, multiplayer: bool) -> (counts: Option<(u64, u64)>)
    ensures
        counts.is_some() <==> round <= (if multiplayer { 8u64 } else { 7u64 }),
        match counts {
            Some((keep, bottom)) => {
                &&& keep as int + bottom as int == 7
                &&& bottom as int == (if multiplayer && round > 0 {
                    round as int - 1
                } else {
                    round as int
                })
                &&& (keep == 0 <==> round == (if multiplayer { 8u64 } else { 7u64 }))
            },
            None => true,
        },
{
    let bottom = if multiplayer && round > 0 { round - 1 } else { round };
    if bottom > 7 { None } else { Some((7 - bottom, bottom)) }
}

}
