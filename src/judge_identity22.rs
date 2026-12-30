use vstd::prelude::*;

verus! {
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
