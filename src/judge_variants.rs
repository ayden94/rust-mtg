use vstd::prelude::*;

verus! {

// Scan from the current priority holder, wrapping only when no later seat
// survives. An empty result is possible only for simultaneous elimination.
pub fn surviving_priority(live: &[bool], start: usize) -> (seat: Option<usize>)
    requires start < live.len(),
    ensures
        match seat {
            Some(i) => i < live.len() && live@[i as int]
                && (i >= start ==> forall|j: int| start <= j < i ==> !live@[j])
                && (i < start ==> forall|j: int|
                    (start <= j < live.len() || 0 <= j < i) ==> !live@[j]),
            None => forall|j: int| 0 <= j < live.len() ==> !live@[j],
        },
{
    let mut i = start;
    while i < live.len()
        invariant
            start <= i <= live.len(),
            forall|j: int| start <= j < i ==> !live@[j],
        decreases live.len() - i,
    {
        if live[i] {
            return Some(i);
        }
        i += 1;
    }
    let mut j = 0usize;
    while j < start
        invariant
            j <= start < live.len(),
            forall|k: int| start <= k < live.len() ==> !live@[k],
            forall|k: int| 0 <= k < j ==> !live@[k],
        decreases start - j,
    {
        if live[j] {
            return Some(j);
        }
        j += 1;
    }
    None
}

}
