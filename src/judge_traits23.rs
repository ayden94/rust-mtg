use vstd::prelude::*;

verus! {
pub fn absorb(amount: u64, n: u64) -> (left: u64)
    ensures left <= amount, left == if n >= amount { 0int } else { amount as int - n as int },
{
    amount.saturating_sub(n)
}

pub fn discount_lane(required: u64, generic: u64, reduction: u64) -> (left: (u64, u64))
    ensures
        left.0 == if reduction >= required { 0int } else { required as int - reduction as int },
        left.0 as int + left.1 as int ==
            if reduction as int >= required as int + generic as int { 0int }
            else { required as int + generic as int - reduction as int },
{
    (required.saturating_sub(reduction), generic.saturating_sub(reduction.saturating_sub(required)))
}

pub fn blessing(current: bool, ascend: bool, controlled: usize) -> (next: bool)
    ensures next <==> current || (ascend && controlled >= 10),
            current ==> next,
{
    current || (ascend && controlled >= 10)
}
}
