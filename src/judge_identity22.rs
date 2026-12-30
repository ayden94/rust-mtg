use vstd::prelude::*;

verus! {
pub open spec fn count_spells(kinds: Seq<bool>) -> nat
    decreases kinds.len(),
{
    if kinds.len() == 0 { 0 } else {
        count_spells(kinds.drop_last()) + if kinds.last() { 1nat } else { 0nat }
    }
}

// Each position is one distinct, successfully exiled subject, not one
// physical successor. A separated permanent is never counted as a spell.
pub fn airbent_spells(kinds: &[bool]) -> (n: usize)
    ensures n == count_spells(kinds@), n <= kinds.len(),
{
    let mut i = 0usize;
    let mut n = 0usize;
    while i < kinds.len()
        invariant i <= kinds.len(), n <= i, n == count_spells(kinds@.take(i as int)),
        decreases kinds.len() - i,
    {
        assert(kinds@.take(i + 1).drop_last() =~= kinds@.take(i as int));
        if kinds[i] { n += 1; }
        i += 1;
    }
    assert(kinds@.take(i as int) =~= kinds@);
    n
}

pub fn may_cast(marked: bool, exiled: bool, token: bool, actor: u8, owner: u8) -> (allowed: bool)
    ensures allowed <==> marked && exiled && !token && actor == owner,
{
    marked && exiled && !token && actor == owner
}

pub struct HalfIdentity {
    pub pair: u64,
    pub primary: bool,
    pub owner: u8,
    pub card: u64,
    pub token: bool,
}

pub fn can_meld(a: HalfIdentity, b: HalfIdentity) -> (ok: bool)
    ensures ok <==> a.pair == b.pair && a.primary != b.primary && a.owner == b.owner &&
        a.card != b.card && !a.token && !b.token,
{
    a.pair == b.pair && a.primary != b.primary && a.owner == b.owner &&
        a.card != b.card && !a.token && !b.token
}
}
