use vstd::prelude::*;

verus! {

// CR 118.9a: a free casting window and keyword costs compete with
// explicitly indexed alternatives, but never with additional payments.
pub fn compatible_costs(indexed: bool, discover: bool, airbend: bool, mutate: bool) -> (ok: bool)
    ensures
        ok <==> (indexed as int) + (discover as int) + (airbend as int) + (mutate as int) <= 1,
{
    if indexed {
        !discover && !airbend && !mutate
    } else if discover {
        !airbend && !mutate
    } else {
        !airbend || !mutate
    }
}

}
