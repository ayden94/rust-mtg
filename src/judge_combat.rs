use vstd::prelude::*;

verus! {

// Remaining damage needed before trample may assign to the defender (702.19b).
pub fn lethal_needed(toughness: i64, marked: u64, deathtouch: bool) -> (needed: u64)
    ensures
        needed == 0 <==> toughness as int <= marked as int,
        needed > 0 && deathtouch ==> needed == 1,
        needed > 0 && !deathtouch ==> needed as int + marked as int == toughness as int,
{
    if toughness <= 0 || (toughness as u64) <= marked {
        0
    } else if deathtouch {
        1
    } else {
        (toughness as u64) - marked
    }
}

pub fn strike_eligible(first_step: bool, in_first_group: bool, double_now: bool) -> (assigns: bool)
    ensures
        first_step ==> assigns == in_first_group,
        !first_step ==> assigns == (!in_first_group || double_now),
{
    if first_step { in_first_group } else { !in_first_group || double_now }
}

}
