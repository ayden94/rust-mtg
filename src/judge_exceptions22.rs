use vstd::prelude::*;

verus! {

// 701.34b: each nonempty set of selected heads yields a single recipient.
pub fn poison_recipient(first: u8, second: Option<u8>, pick: usize) -> (seat: Option<u8>)
    ensures
        seat.is_some() <==> pick == 0 || (pick == 1 && second.is_some()),
        pick == 0 ==> seat == Some(first),
        pick == 1 ==> seat == second,
{
    match pick {
        0 => Some(first),
        1 => second,
        _ => None,
    }
}

// 701.44d, 701.50c: the first represented seat, not the first subject.
pub fn first_controller(order: &[u8], represented: &[bool]) -> (seat: Option<u8>)
    requires
        order.len() == represented.len(),
    ensures
        seat.is_none() <==> forall|j: int| 0 <= j < represented.len() ==> !represented@[j],
        seat.is_some() ==> exists|i: int| 0 <= i < order.len()
            && seat == Some(order@[i]) && represented@[i]
            && forall|j: int| 0 <= j < i ==> !represented@[j],
{
    let mut i = 0usize;
    while i < order.len()
        invariant
            i <= order.len() == represented.len(),
            forall|j: int| 0 <= j < i ==> !represented@[j],
        decreases order.len() - i,
    {
        if represented[i] {
            return Some(order[i]);
        }
        i += 1;
    }
    None
}

}
