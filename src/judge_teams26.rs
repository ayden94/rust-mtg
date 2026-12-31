//! CR 805.2–5. Seats are listed right to left within adjacent teams.
use vstd::prelude::*;

verus! {

// None is a departed seat. Primary selection is independent of the
// teammate who submitted a command, including after the primary leaves.
pub fn primary(roster: &[Option<u8>], team: u8) -> (seat: Option<usize>)
    ensures
        match seat {
            Some(i) => i < roster.len() && roster@[i as int] == Some(team)
                && forall|j: int| 0 <= j < i ==> roster@[j] != Some(team),
            None => forall|j: int| 0 <= j < roster.len() ==> roster@[j] != Some(team),
        },
{
    let mut i = 0usize;
    while i < roster.len()
        invariant
            i <= roster.len(),
            forall|j: int| 0 <= j < i ==> roster@[j] != Some(team),
        decreases roster.len() - i,
    {
        if let Some(id) = roster[i] {
            if id == team {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

// A circular pass/turn walk visits only representatives. In particular,
// the successor need not be the next occupied seat.
pub fn successor(leaders: &[bool], anchor: usize) -> (seat: Option<usize>)
    requires anchor < leaders.len(),
    ensures
        match seat {
            Some(i) => i < leaders.len() && leaders@[i as int]
                && (i > anchor ==> forall|j: int| anchor < j < i ==> !leaders@[j])
                && (i <= anchor ==> forall|j: int|
                    (anchor < j < leaders.len() || 0 <= j < i) ==> !leaders@[j]),
            None => forall|j: int| 0 <= j < leaders.len() ==> !leaders@[j],
        },
{
    let start = if anchor + 1 == leaders.len() { 0usize } else { anchor + 1 };
    crate::judge_variants::surviving_priority(leaders, start)
}

} // verus!
