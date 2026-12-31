use crate::judge_range::within;
use vstd::prelude::*;

verus! {

// 801.2a: consult the observer's radius, never the recipient's.
pub fn reaches(radii: &[u8], observer: usize, positions: (usize, usize, usize)) -> (yes: bool)
    ensures
        yes <==> observer < radii.len() && positions.1 < positions.0 && positions.2 < positions.0 &&
            (crate::judge_range::clockwise(positions.0 as int, positions.1 as int, positions.2 as int)
                <= radii@[observer as int] ||
             crate::judge_range::clockwise(positions.0 as int, positions.2 as int, positions.1 as int)
                <= radii@[observer as int]),
        observer < radii.len() && positions.1 == positions.2 && positions.1 < positions.0 ==> yes,
{
    observer < radii.len() &&
        within(positions.0, positions.1, positions.2, radii[observer] as usize)
}

// 807.4a,f: only unmarked markers count. A game with fewer than
// four survivors still needs a final turn stream (ordinary play).
pub fn streams(live: usize) -> (count: usize)
    ensures
        live < 4 ==> count == 1,
        live >= 4 ==> 4 * count <= live < 4 * (count + 1),
        count >= 1,
{
    if live < 4 { 1 } else { live / 4 }
}

pub fn designate(unmarked: usize, live: usize) -> (n: usize)
    ensures
        n <= unmarked,
        unmarked >= streams_spec(live as int) ==> unmarked - n == streams_spec(live as int),
        unmarked < streams_spec(live as int) ==> n == 0,
{
    let keep = streams(live);
    unmarked.saturating_sub(keep)
}

pub open spec fn streams_spec(live: int) -> int {
    if live < 4 { 1 } else { live / 4 }
}

// Gaps are measured in live seats; the holder itself is excluded.
pub fn clear(gaps: &[usize]) -> (ready: bool)
    ensures ready <==> forall|j: int| 0 <= j < gaps.len() ==> #[trigger] gaps@[j] >= 4,
{
    let mut i = 0;
    while i < gaps.len()
        invariant
            i <= gaps.len(),
            forall|j: int| 0 <= j < i ==> #[trigger] gaps@[j] >= 4,
        decreases gaps.len() - i,
    {
        if gaps[i] < 4 {
            assert(gaps@[i as int] < 4);
            return false;
        }
        i += 1;
    }
    true
}

}
