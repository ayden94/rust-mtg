use vstd::prelude::*;

verus! {

/// In little-endian subset order, clear the prefix below this index and
/// enable this edge. No successor exists exactly when every edge is enabled.
pub fn next_edge(edges: &[bool]) -> (index: usize)
    ensures
        index <= edges.len(),
        forall|j: int| 0 <= j < index ==> #[trigger] edges@[j],
        index < edges.len() ==> !edges@[index as int],
        index == edges.len() <==> (forall|j: int| 0 <= j < edges.len() ==> #[trigger] edges@[j]),
{
    let mut i = 0usize;
    while i < edges.len()
        invariant
            i <= edges.len(),
            forall|j: int| 0 <= j < i ==> #[trigger] edges@[j],
        decreases edges.len() - i,
    {
        if !edges[i] {
            return i;
        }
        i += 1;
    }
    i
}

/// A blocker spends one permission per distinct attacker, not per hit.
pub fn within_capacity(edges: usize, additional: u16) -> (ok: bool)
    ensures ok == (edges as int <= 1 + additional as int),
{
    edges == 0 || edges - 1 <= additional as usize
}

/// Only threshold comparisons consume incoming combat assignments. Capping
/// their sum preserves every representable lethal/loyalty threshold.
pub fn credit(previous: u64, packet: u64) -> (total: u64)
    ensures
        previous as int + packet as int <= u64::MAX ==> total as int == previous as int + packet as int,
        previous as int + packet as int > u64::MAX ==> total == u64::MAX,
{
    if u64::MAX - previous < packet { u64::MAX } else { previous + packet }
}

/// Exact amount of a generic cost payable out of one selected mana lane.
pub fn spend_lane(cost: u64, available: u64) -> (remaining: (u64, u64))
    ensures
        remaining.0 <= cost,
        remaining.1 <= available,
        cost as int - remaining.0 as int == available as int - remaining.1 as int,
        remaining.0 == 0 || remaining.1 == 0,
{
    if cost <= available { (0, available - cost) } else { (cost - available, 0) }
}

}
