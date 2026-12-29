use vstd::prelude::*;

verus! {

// The caller provides candidates in relative timestamp order after excluding
// dependencies internal to loops. No ineligible effect can win the tie.
pub fn first_eligible(eligible: &[bool]) -> (choice: Option<usize>)
    ensures
        match choice {
            Some(i) => i < eligible.len() && eligible@[i as int]
                && forall|j: int| 0 <= j < i ==> !eligible@[j],
            None => forall|j: int| 0 <= j < eligible.len() ==> !eligible@[j],
        },
{
    let mut i = 0usize;
    while i < eligible.len()
        invariant
            i <= eligible.len(),
            forall|j: int| 0 <= j < i ==> !eligible@[j],
        decreases eligible.len() - i,
    {
        if eligible[i] {
            return Some(i);
        }
        i += 1;
    }
    None
}

}
