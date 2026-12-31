//! CR 905.1a-b and 704.6e-f: physical pack movement and outstanding sources.
use vstd::prelude::*;

verus! {

pub fn pick<T>(pack: &mut Vec<T>, index: usize) -> (card: Option<T>)
    ensures
        card.is_some() <==> index < old(pack).len(),
        card.is_none() ==> final(pack)@ == old(pack)@,
        card.is_some() ==> card.unwrap() == old(pack)@[index as int]
            && final(pack)@ == old(pack)@.remove(index as int),
{
    if index < pack.len() { Some(pack.remove(index)) } else { None }
}

pub fn pass_packs<T>(packs: &mut Vec<T>, round: u8) -> (ok: bool)
    ensures
        ok <==> 1 <= round <= 3 && old(packs).len() >= 3,
        final(packs).len() == old(packs).len(),
        !ok ==> final(packs)@ == old(packs)@,
        ok ==> forall|i: int| 0 <= i < final(packs).len() ==>
            #[trigger] final(packs)@[i] == old(packs)@[
                if round == 2 { if i + 1 == old(packs).len() { 0 } else { i + 1 } }
                else { if i == 0 { old(packs).len() - 1 } else { i - 1 } }],
{
    let n = packs.len();
    if n < 3 || round == 0 || round > 3 { return false; }
    if round == 2 {
        let first = packs.remove(0);
        packs.push(first);
    } else {
        let last = packs.remove(n - 1);
        packs.insert(0, last);
    }
    true
}

// A phenomenon waits only for itself. Any scheme's trigger holds all schemes.
pub fn held(sources: &[u64], phenomenon: Option<u64>) -> (yes: bool)
    ensures
        phenomenon.is_none() ==> (yes <==> sources.len() > 0),
        phenomenon.is_some() ==> (yes <==> exists|i: int| 0 <= i < sources.len()
            && #[trigger] sources@[i] == phenomenon.unwrap()),
{
    let id = match phenomenon {
        Some(id) => id,
        None => return !sources.is_empty(),
    };
    let mut i = 0usize;
    while i < sources.len()
        invariant
            i <= sources.len(),
            phenomenon == Some(id),
            forall|j: int| 0 <= j < i ==> #[trigger] sources@[j] != id,
        decreases sources.len() - i,
    {
        if sources[i] == id {
            assert(sources@[i as int] == id);
            return true;
        }
        i += 1;
    }
    false
}
}
