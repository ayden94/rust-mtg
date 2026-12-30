use vstd::prelude::*;

verus! {

// 709.3–4: the stack has exactly one half; no designation follows a move.
pub fn halves(stack: bool, right: Option<bool>) -> (r: Option<(bool, bool)>)
    ensures
        r.is_some() <==> (stack == right.is_some()),
        r matches Some((l, h)) ==> {
            &&& l == (right != Some(true))
            &&& h == (right != Some(false))
            &&& (l && h) == !stack
        },
{
    match (stack, right) {
        (false, None) => Some((true, true)),
        (true, Some(h)) => Some((!h, h)),
        _ => None,
    }
}

// 702.140a–c: recheck the announced identity, not a later incarnation.
pub struct Candidate {
    pub announced: u64,
    pub current: u64,
    pub spell_owner: u8,
    pub owner: u8,
    pub creature: bool,
    pub human: bool,
}

pub fn host(c: Candidate) -> (r: Option<u64>)
    ensures
        r.is_some() <==> (c.announced == c.current && c.spell_owner == c.owner
            && c.creature && !c.human),
        r matches Some(id) ==> id == c.current && id == c.announced,
{
    if c.announced == c.current && c.spell_owner == c.owner && c.creature && !c.human {
        Some(c.current)
    } else {
        None
    }
}

// 731.3: one departure, strictly increasing successors, never the old ID.
pub fn successor(retired: u64, previous: Option<u64>, fresh: u64) -> (r: Option<u64>)
    ensures
        r.is_some() <==> (retired < fresh && (previous matches Some(p) ==> p < fresh)),
        r matches Some(id) ==> id == fresh && retired < id
            && (previous matches Some(p) ==> p < id),
{
    if fresh <= retired { return None; }
    if let Some(p) = previous {
        if fresh <= p { return None; }
    }
    Some(fresh)
}

// 400.7e, 603.6c, 731.3c: only registrations following this public
// departure may expand their reference to the other successors.
pub fn tracks(public: bool, retired: u64, first: u64, related: Option<u64>) -> (r: bool)
    ensures r == (public && first > retired && related == Some(first)),
{
    match related {
        Some(id) => public && retired < first && id == first,
        None => false,
    }
}

}
