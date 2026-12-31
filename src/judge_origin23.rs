use vstd::prelude::*;

verus! {

// A permission follows the current object only. Equality is intentional
// for Mayhem, strictly earlier for Plot, Warp and Foretell.
pub fn turn_access(recorded: Option<u64>, turn: u64, same: bool) -> (ok: bool)
    ensures
        ok <==> recorded.is_some() && (if same {
            recorded.unwrap() == turn
        } else { recorded.unwrap() < turn }),
        ok ==> recorded.unwrap() <= turn,
{
    match recorded {
        None => false,
        Some(start) => if same { start == turn } else { start < turn },
    }
}

// Lock the reduction, not the final price: increases and floors still
// belong to the shared casting kernel.
pub fn harmonize(reduction: u64, power: i64) -> (out: Option<u64>)
    ensures
        out.is_some() <==> reduction as int + (if power > 0 { power as int } else { 0 }) <= u64::MAX,
        out.is_some() ==> out.unwrap() as int == reduction as int + (if power > 0 { power as int } else { 0 }),
        out.is_some() ==> out.unwrap() >= reduction,
{
    if power <= 0 { Some(reduction) } else { reduction.checked_add(power as u64) }
}

pub fn tick(count: u64) -> (out: Option<(u64, bool)>)
    ensures
        out.is_some() <==> count > 0,
        out.is_some() ==> out.unwrap().0 + 1 == count,
        out.is_some() ==> (out.unwrap().1 <==> out.unwrap().0 == 0),
{
    if count == 0 { None } else { Some((count - 1, count == 1)) }
}

}
