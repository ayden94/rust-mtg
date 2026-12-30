use vstd::prelude::*;

verus! {

pub fn linked(source: u64, slot: u8, origin: u64, group: u8, exiled: bool) -> (yes: bool)
    ensures yes <==> source != 0 && exiled && source == origin && slot == group,
{
    source != 0 && exiled && source == origin && slot == group
}

pub fn match_count(each: bool, eligible: usize) -> (count: usize)
    ensures
        count <= eligible,
        each ==> count == eligible,
        !each ==> count <= 1,
        (count == 0) <==> eligible == 0,
{
    if each || eligible == 0 { eligible } else { 1 }
}

}
