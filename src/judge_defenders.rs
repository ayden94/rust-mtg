use vstd::prelude::*;

verus! {

// Each eligible attacker has at most one generic attack requirement.
// With room for a pair, even a required creature that cannot attack alone
// can be included; with only one slot, a solo-eligible creature is needed.
pub fn required_attacks(slots: usize, required: usize, solo_required: usize) -> (n: usize)
    ensures
        n <= slots,
        slots == 0 ==> n == 0,
        slots == 1 ==> (n == 1 <==> solo_required > 0),
        slots >= 2 ==> n <= required && (n == slots || n == required),
{
    if slots == 0 { 0 }
    else if slots == 1 { if solo_required == 0 { 0 } else { 1 } }
    else if required < slots { required } else { slots }
}

pub fn legal_group(size: usize, limit: usize, cannot_act_alone: bool) -> (legal: bool)
    ensures legal == (size <= limit && !(cannot_act_alone && size == 1)),
{
    size <= limit && (size != 1 || !cannot_act_alone)
}

}
