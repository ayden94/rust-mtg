use vstd::prelude::*;

verus! {

// None is an undetermined operand (208.2a), not a zero floor on negative stats.
pub fn greatest(stats: &[i64]) -> (result: Option<i64>)
    ensures
        result.is_none() <==> stats.len() == 0,
        result matches Some(n) ==> stats@.contains(n)
            && forall|i: int| 0 <= i < stats.len() ==> stats@[i] <= n,
{
    if stats.is_empty() {
        return None;
    }
    let mut best = 0usize;
    let mut i = 1usize;
    while i < stats.len()
        invariant
            best < i <= stats.len(),
            forall|j: int| 0 <= j < i ==> stats@[j] <= stats@[best as int],
        decreases stats.len() - i,
    {
        if stats[i] > stats[best] {
            best = i;
        }
        i += 1;
    }
    let n = stats[best];
    assert(stats@[best as int] == n);
    Some(n)
}

}
