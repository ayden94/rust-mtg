use vstd::prelude::*;

verus! {

// 115.4, 702.11b and 702.18a. Only battlefield targets pass this gate.
pub fn permanent_target(
    any_target: bool,
    creature_only: bool,
    creature: bool,
    walker_or_battle: bool,
    shroud: bool,
    hexproof: bool,
    opponent: bool,
) -> (legal: bool)
    ensures
        legal <==> (!shroud && (!opponent || !hexproof)
            && (!creature_only || creature)
            && (!any_target || creature || walker_or_battle)),
{
    if shroud || (hexproof && opponent) {
        false
    } else if creature {
        true
    } else {
        !creature_only && (!any_target || walker_or_battle)
    }
}

// 701.14c: the doubled power is one damage event, not two. Even twice
// the largest representable positive power fits in an unsigned amount.
pub fn fight_damage(power: i64, same: bool) -> (damage: u64)
    ensures
        power <= 0 ==> damage == 0,
        power > 0 && same ==> damage as int == 2 * power as int,
        power > 0 && !same ==> damage as int == power as int,
{
    if power <= 0 {
        0
    } else if same {
        (power as u64) * 2
    } else {
        power as u64
    }
}

}
