use vstd::prelude::*;

verus! {

// CR 303.4, 702.5d: a player or nonpermanent can never wear Equipment.
pub fn nonpermanent_link(aura: bool, creature: bool, battle: bool, restriction: bool,
    protected: bool) -> (allowed: bool)
    ensures
        allowed <==> aura && !creature && !battle && restriction && !protected,
{
    if creature || battle || protected { false } else { aura && restriction }
}

// 702.16n,p: this is one grant, not a waiver of any independent grant.
pub fn bars_attachment(matches: bool, staying: bool, this_aura: bool, all_auras: bool,
    already_attached: bool) -> (barred: bool)
    ensures
        !staying ==> barred == matches,
        staying ==> barred == (matches && !this_aura && !all_auras && !already_attached),
        barred ==> matches,
{
    matches && !(staying && (this_aura || all_auras || already_attached))
}

// 310.9a and 310.12a. Range affects choices, not continuing eligibility.
pub fn eligible(siege: bool, live: bool, controller: bool, opponent: bool) -> (ok: bool)
    ensures
        ok ==> live,
        siege ==> ok == (live && opponent && !controller),
        !siege ==> ok == (live && controller),
{
    live && if siege { opponent && !controller } else { controller }
}

pub fn bury_at_zero(siege: bool, pending_trigger: bool) -> (bury: bool)
    ensures
        !bury <==> siege && pending_trigger,
        !siege ==> bury,
{
    !siege || !pending_trigger
}

}
