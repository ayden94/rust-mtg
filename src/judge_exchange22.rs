use crate::judge::{play_land, LandWindow};
use vstd::prelude::*;

verus! {

// CR 305.2b–3 still constrain land plays ordered by a resolving effect.
pub fn land_window(window: LandWindow, instructed: bool) -> (allowed: bool)
    ensures
        allowed <==> window.active && (window.played as int) < 1 + window.additional as int
            && (instructed || (window.main && window.empty)),
{
    if instructed {
        window.active && window.played <= window.additional
    } else {
        play_land(window)
    }
}

// A missing creature or aliased component cannot produce a one-sided set.
pub fn exchange_stats(left: Option<i64>, right: Option<i64>, same_component: bool)
    -> (sets: Option<(i64, i64)>)
    ensures
        sets.is_some() <==> left.is_some() && right.is_some() && !same_component,
        sets.is_some() ==> sets.unwrap() == (right.unwrap(), left.unwrap()),
{
    match (left, right) {
        (Some(a), Some(b)) if !same_component => Some((b, a)),
        _ => None,
    }
}

}
