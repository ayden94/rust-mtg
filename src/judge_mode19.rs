use vstd::prelude::*;

verus! {

// The adapter supplies seats in increasing distance to the controller's left.
pub struct Candidate {
    pub opponent: bool,
    pub local: bool,
}

pub fn eligible(seats: &[Candidate], index: usize) -> (ok: bool)
    ensures
        ok <==> index < seats.len() && seats@[index as int].opponent && (
            seats@[index as int].local ||
            forall|j: int| 0 <= j < seats.len() && (#[trigger] seats@[j]).opponent
                ==> j >= index && !seats@[j].local),
{
    if index >= seats.len() || !seats[index].opponent {
        return false;
    }
    if seats[index].local {
        return true;
    }
    let mut i = 0usize;
    while i < seats.len()
        invariant
            index < seats.len(),
            seats@[index as int].opponent,
            !seats@[index as int].local,
            i <= seats.len(),
            forall|j: int| 0 <= j < i && (#[trigger] seats@[j]).opponent
                ==> j >= index && !seats@[j].local,
        decreases seats.len() - i,
    {
        if seats[i].opponent && (i < index || seats[i].local) {
            assert(!(forall|j: int| 0 <= j < seats.len() && (#[trigger] seats@[j]).opponent
                ==> j >= index && !seats@[j].local)) by {
                assert(seats@[i as int].opponent);
                assert(i < index || seats@[i as int].local);
            }
            return false;
        }
        i += 1;
    }
    true
}

}
