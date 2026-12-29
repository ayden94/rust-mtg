use vstd::prelude::*;

verus! {

/// The portion of a damage event (or counter pool) left after a bounded removal.
pub fn remaining(amount: u64, reduction: u64) -> (left: u64)
    ensures
        left <= amount,
        reduction >= amount ==> left == 0,
        reduction < amount ==> left as int + reduction as int == amount as int,
        amount as int - left as int == if amount <= reduction { amount as int } else { reduction as int },
{
    amount.saturating_sub(reduction)
}

}
