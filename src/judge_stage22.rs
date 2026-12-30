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

// The frame type is opaque to this kernel. Unlike clearing or swapping a
// slot, ordered removal preserves all other entries in resolution order.
pub fn take_ability<T>(frames: &mut Vec<T>, index: usize, source: u64, ability: Option<u64>) -> (out: Option<T>)
    ensures
        out.is_some() <==> index < old(frames).len() && ability == Some(source),
        out.is_none() ==> final(frames)@ == old(frames)@,
        out.is_some() ==> out == Some(old(frames)@[index as int]),
        out.is_some() ==> final(frames)@ == old(frames)@.remove(index as int),
{
    if let Some(id) = ability {
        if index < frames.len() && source == id {
            return Some(frames.remove(index));
        }
    }
    None
}

}
