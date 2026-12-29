use vstd::prelude::*;

verus! {

// CR 705.2–3. A prescribed win takes precedence over the call.
pub fn wins(call_heads: bool, result_heads: bool, forced: bool) -> (won: bool)
    ensures
        forced ==> won,
        !forced ==> (won <==> (call_heads == result_heads)),
{
    forced || call_heads == result_heads
}

// CR 706.1a, 706.2. Widen before adding so even extreme inputs are exact.
pub fn result_of(sides: u32, natural: u32, modifier: i32) -> (result: Option<i64>)
    ensures
        result.is_some() <==> (1 <= natural <= sides),
        result.is_some() ==> result.unwrap() as int == natural as int + modifier as int,
{
    if natural == 0 || natural > sides {
        None
    } else {
        Some(natural as i64 + modifier as i64)
    }
}

// CR 706.6. Every roll matching this attained lower bound is a valid choice.
pub fn lowest(rolls: &[u32]) -> (minimum: Option<u32>)
    ensures
        minimum.is_some() <==> rolls.len() > 0,
        minimum.is_some() ==> forall|i: int| 0 <= i < rolls.len()
            ==> minimum.unwrap() <= (#[trigger] rolls@[i]),
        minimum.is_some() ==> exists|i: int| 0 <= i < rolls.len()
            && minimum.unwrap() == (#[trigger] rolls@[i]),
{
    if rolls.is_empty() {
        return None;
    }
    let mut index = 0usize;
    let mut i = 1usize;
    while i < rolls.len()
        invariant
            index < i,
            i <= rolls.len(),
            forall|j: int| 0 <= j < i ==> rolls@[index as int] <= (#[trigger] rolls@[j]),
        decreases rolls.len() - i,
    {
        if rolls[i] < rolls[index] {
            index = i;
        }
        i += 1;
    }
    let lowest = rolls[index];
    assert(0 <= index < rolls.len() && lowest == rolls@[index as int]);
    Some(lowest)
}

}
