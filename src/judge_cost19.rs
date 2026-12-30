//! Ordering and affordability of locked payment components (601.2h).
use vstd::prelude::*;

verus! {

// Equal lengths, in-range indices and injectivity prevent a cheap component
// being paid twice in place of a different, mandatory component.
pub fn schedule(order: &[usize], library: &[bool]) -> (ok: bool)
    ensures
        ok ==> order.len() == library.len(),
        ok ==> forall|i: int| 0 <= i < order.len() ==> order@[i] < library.len(),
        ok ==> forall|i: int, j: int| 0 <= i < j < order.len() ==>
            order@[i] != order@[j] && (library@[order@[i] as int] ==> library@[order@[j] as int]),
{
    if order.len() != library.len() {
        return false;
    }
    let mut j = 0usize;
    while j < order.len()
        invariant
            j <= order.len(),
            order.len() == library.len(),
            forall|a: int| 0 <= a < j ==> order@[a] < library.len(),
            forall|a: int, b: int| 0 <= a < b < j ==>
                order@[a] != order@[b] && (library@[order@[a] as int] ==> library@[order@[b] as int]),
        decreases order.len() - j,
    {
        let next = order[j];
        if next >= library.len() {
            return false;
        }
        let mut i = 0usize;
        while i < j
            invariant
                i <= j < order.len(),
                next == order@[j as int],
                next < library.len(),
                forall|a: int| 0 <= a < j ==> order@[a] < library.len(),
                forall|a: int| 0 <= a < i ==>
                    order@[a] != next && (library@[order@[a] as int] ==> library@[next as int]),
            decreases j - i,
        {
            let prev = order[i];
            if prev == next || (library[prev] && !library[next]) {
                return false;
            }
            i += 1;
        }
        j += 1;
    }
    true
}

pub fn mill_balance(available: usize, count: u16) -> (rest: Option<usize>)
    ensures
        rest.is_some() <==> count <= available,
        rest matches Some(n) ==> n as int + count == available as int,
{
    available.checked_sub(count as usize)
}

}
