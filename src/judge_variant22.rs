use vstd::prelude::*;

verus! {
pub fn visit(lights: &[u8], die: u8) -> (hit: Option<bool>)
    ensures
        hit.is_some() <==> 1 <= die <= 6,
        hit.is_some() ==> (hit.unwrap() <==> exists|i: int| 0 <= i < lights.len()
            && #[trigger] lights@[i] == die),
{
    if die == 0 || die > 6 { return None; }
    let mut i = 0usize;
    while i < lights.len()
        invariant 1 <= die <= 6, i <= lights.len(),
            forall|j: int| 0 <= j < i ==> #[trigger] lights@[j] != die,
        decreases lights.len() - i,
    {
        if lights[i] == die {
            assert(lights@[i as int] == die);
            return Some(true);
        }
        i += 1;
    }
    Some(false)
}
}
