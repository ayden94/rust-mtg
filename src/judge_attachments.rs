use vstd::prelude::*;

verus! {

pub enum Attachment {
    Aura,
    Equipment,
    Fortification,
    Other,
}

pub struct Link {
    pub attachment: Attachment,
    pub self_link: bool,
    pub item_creature: bool,
    pub host_creature: bool,
    pub host_land: bool,
    pub enchanted: bool,
    pub protected: bool,
}

// 301.5, 301.6, 303.4 and 702.16. Both objects are on the battlefield.
// The caller supplies the enchant restriction and protection predicates.
pub fn allowed(link: Link) -> (ok: bool)
    ensures ok <==> (!link.self_link && !link.item_creature && !link.protected &&
        ((link.attachment == Attachment::Aura && link.enchanted)
        || (link.attachment == Attachment::Equipment && link.host_creature)
        || (link.attachment == Attachment::Fortification && link.host_land))),
{
    if link.self_link || link.item_creature || link.protected {
        return false;
    }
    match link.attachment {
        Attachment::Aura => link.enchanted,
        Attachment::Equipment => link.host_creature,
        Attachment::Fortification => link.host_land,
        Attachment::Other => false,
    }
}

// Moving an attachment resets its timestamp; staying put does not.
pub fn reattach(current: &mut Option<u128>, host: u128, time: &mut u64, latest: u64)
    -> (ok: bool)
    ensures
        ok ==> *final(current) == Some(host),
        ok && *old(current) == Some(host) ==> *final(time) == *old(time),
        ok && *old(current) != Some(host) ==> *final(time) == latest + 1 && *final(time) > *old(time),
        !ok ==> *final(current) == *old(current) && *final(time) == *old(time),
        ok <==> (*old(current) == Some(host) || (*old(time) <= latest && latest < u64::MAX)),
{
    if matches!(*current, Some(id) if id == host) {
        return true;
    }
    if latest == u64::MAX || *time > latest {
        return false;
    }
    *current = Some(host);
    *time = latest + 1;
    true
}

}
