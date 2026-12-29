use vstd::prelude::*;

verus! {

// The suffix can absorb at most `later` points. Any balance beyond
// that must be used now, up to the full size of this packet.
pub fn allocation(damage: u64, balance: u64, later: u64) -> (bounds: (u64, u64))
    ensures
        bounds.0 <= bounds.1,
        bounds.1 <= damage && bounds.1 <= balance,
        bounds.1 == damage || bounds.1 == balance,
        bounds.0 <= damage,
        bounds.0 == damage || bounds.0 as int + later >= balance,
        bounds.0 == 0 || bounds.0 as int + later <= balance,
        later == 0 ==> bounds.0 == bounds.1,
{
    let required = balance.saturating_sub(later);
    let low = if damage < required { damage } else { required };
    let high = if damage < balance { damage } else { balance };
    (low, high)
}

pub fn spend(damage: u64, balance: u64, share: u64) -> (result: Option<(u64, u64)>)
    ensures
        result.is_some() <==> share <= damage && share <= balance,
        result matches Some(pair) ==> {
            &&& pair.0 as int + share == damage as int
            &&& pair.1 as int + share == balance as int
            &&& damage as int - pair.0 == balance as int - pair.1
            &&& share > 0 ==> pair.0 < damage && pair.1 < balance
        },
{
    if share > damage || share > balance {
        None
    } else {
        Some((damage - share, balance - share))
    }
}

}
