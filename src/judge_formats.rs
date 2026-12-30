//! CR 901.9 and 904.10: special-action pricing and scheme cleanup.
use vstd::prelude::*;

verus! {

pub fn roll_price(actor: u8, active: u8, priority: u8, main: bool, empty: bool,
    turn: u64, history: (u64, u64)) -> (price: Option<u64>)
    ensures
        price.is_some() <==> actor == active && actor == priority && main && empty,
        price.is_some() ==> price.unwrap() == (if turn == history.0 { history.1 } else { 0u64 }),
{
    if actor == active && actor == priority && main && empty {
        Some(if turn == history.0 { history.1 } else { 0 })
    } else {
        None
    }
}

pub fn scheme_returns(ongoing: bool, pending: bool, stacked: bool) -> (bottom: bool)
    ensures bottom <==> !ongoing && !pending && !stacked,
{
    !ongoing && !pending && !stacked
}

pub fn motion_steps(on_top: bool, face_up: bool) -> (steps: (bool, bool))
    ensures
        steps.0 <==> on_top,
        steps.1 <==> !face_up,
        !steps.0 && !steps.1 <==> !on_top && face_up,
{
    (on_top, !face_up)
}

pub fn pay_lane(pool: u64, due: u64, tender: u64) -> (rest: Option<(u64, u64)>)
    ensures
        rest.is_some() <==> tender <= pool && tender <= due,
        rest matches Some((mana, cost)) ==> mana as int + tender == pool
            && cost as int + tender == due,
{
    if tender > pool || tender > due {
        None
    } else {
        Some((pool - tender, due - tender))
    }
}

}
