use vstd::prelude::*;

verus! {

pub open spec fn replacements(changed: Seq<bool>) -> nat
    decreases changed.len(),
{
    if changed.len() == 0 {
        0
    } else {
        replacements(changed.drop_last()) + if changed.last() { 1nat } else { 0nat }
    }
}

pub fn change_count(changed: &[bool]) -> (count: usize)
    ensures
        count as nat == replacements(changed@),
        count <= changed.len(),
        count == changed.len() <==> forall|j: int| 0 <= j < changed.len() ==> changed@[j],
{
    let mut i = 0usize;
    let mut count = 0usize;
    while i < changed.len()
        invariant
            count <= i <= changed.len(),
            count as nat == replacements(changed@.take(i as int)),
            count == i <==> forall|j: int| 0 <= j < i ==> changed@[j],
        decreases changed.len() - i,
    {
        proof {
            let next = changed@.take(i as int + 1);
            assert(next.drop_last() =~= changed@.take(i as int));
            assert(next.last() == changed@[i as int]);
        }
        if changed[i] {
            count += 1;
        }
        i += 1;
    }
    assert(changed@.take(i as int) =~= changed@);
    count
}

pub fn accepts_changes(all: bool, one: bool, slots: usize, count: usize) -> (ok: bool)
    ensures ok <==> (count <= slots && (all ==> count == slots) && (one ==> count == 1)),
{
    count <= slots && (!all || count == slots) && (!one || count == 1)
}

// Candidates for a single change already exclude every retained target.
pub fn sufficient_candidates(all: bool, slots: usize, count: usize) -> (ok: bool)
    ensures ok <==> (if all { slots <= count } else { count > 0 }),
{
    count >= if all { slots } else { 1 }
}

}
