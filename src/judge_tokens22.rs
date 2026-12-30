//! Creation uses the instructed characteristic, not the projected entrant.
use vstd::prelude::*;

verus! {

pub fn creation_count(requested: u16, matches_raw: bool) -> (count: u32)
    ensures
        count == if matches_raw { requested as int * 2 } else { requested as int },
        count == 0 <==> requested == 0,
{
    let n = requested as u32;
    if matches_raw { n + n } else { n }
}

// None rejects payment before an irreversible move. Some(false) allows
// the discard but prevents consumers from using any printed characteristic.
pub fn discard_result(hidden: bool, revealed: bool, typed: bool) -> (result: Option<bool>)
    ensures
        result.is_none() <==> typed && hidden && !revealed,
        result == Some(false) <==> !typed && hidden && !revealed,
        result == Some(true) <==> !hidden || revealed,
{
    if hidden && !revealed {
        if typed { None } else { Some(false) }
    } else {
        Some(true)
    }
}

}
