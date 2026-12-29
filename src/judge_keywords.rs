use vstd::prelude::*;

verus! {

// Check both directions at the boundary: a valid witness maps every output
// slot to one input slot and every input slot back to its unique output.
pub fn inverse_of(order: &[usize], inverse: &[usize]) -> (valid: bool)
    ensures
        valid ==> order.len() == inverse.len(),
        valid ==> forall|j: int| 0 <= j < order.len() ==> {
            &&& (#[trigger] order@[j]) < inverse.len()
            &&& inverse@[order@[j] as int] == j
        },
{
    if order.len() != inverse.len() {
        return false;
    }
    let mut i = 0usize;
    while i < order.len()
        invariant
            order.len() == inverse.len(),
            i <= order.len(),
            forall|j: int| 0 <= j < i ==> {
                &&& (#[trigger] order@[j]) < inverse.len()
                &&& inverse@[order@[j] as int] == j
            },
        decreases order.len() - i,
    {
        let slot = order[i];
        if slot >= inverse.len() || inverse[slot] != i {
            return false;
        }
        i += 1;
    }
    true
}

}
