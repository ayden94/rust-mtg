use vstd::prelude::*;

verus! {

pub open spec fn fits(share: u64, total: u64) -> bool {
    share <= total
}

// A suffix need only retain enough damage to absorb this pool. Clipping at
// its balance preserves every feasible debit, even if the true sum overflows.
pub fn absorbable(balance: u64, suffix: u64, packet: u64) -> (total: u64)
    ensures
        total <= balance,
        total as int <= suffix as int + packet,
        total == balance || total as int == suffix as int + packet,
        forall|share: u64| share <= balance ==>
            (#[trigger] fits(share, total) <==> share as int <= suffix as int + packet),
{
    if suffix >= balance || packet >= balance - suffix {
        balance
    } else {
        suffix + packet
    }
}

}
