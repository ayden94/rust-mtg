use vstd::prelude::*;

verus! {

// The sentinel is returned only if every candidate was excluded.
pub fn first_class(classes: &[u8]) -> (rank: u8)
    ensures
        forall|j: int| 0 <= j < classes.len() ==> rank <= classes@[j],
        rank == u8::MAX || exists|j: int| 0 <= j < classes.len() && rank == classes@[j],
{
    let mut best = u8::MAX;
    let mut i = 0usize;
    while i < classes.len()
        invariant
            i <= classes.len(),
            forall|j: int| 0 <= j < i ==> best <= classes@[j],
            best == u8::MAX || exists|j: int| 0 <= j < i && best == classes@[j],
        decreases classes.len() - i,
    {
        if classes[i] < best {
            best = classes[i];
            assert(classes@[i as int] == best);
        }
        i += 1;
    }
    best
}

}
