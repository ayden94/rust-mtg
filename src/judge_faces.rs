use vstd::prelude::*;

verus! {

// Count, rather than orientation, detects even a pair of intervening flips.
pub fn next_transform(current: u64, at_creation: Option<u64>) -> (next: Option<u64>)
    ensures
        next.is_some() <==> current < u64::MAX
            && (at_creation == None || at_creation == Some(current)),
        next matches Some(n) ==> n as int == current as int + 1,
{
    if matches!(at_creation, Some(seen) if seen != current) {
        return None;
    }
    current.checked_add(1)
}

pub struct Permission {
    pub actor: u8,
    pub controller: Option<u8>,
    pub priority: u8,
    pub has_turn_up_cost: bool,
    pub paid: bool,
}

// Control is determined before turning up; the cost is determined as if face up.
pub fn turn_up(
    permission: Permission,
    face_down: &mut bool, timestamp: &mut u64, latest: u64,
) -> (ok: bool)
    ensures
        ok <==> (permission.controller == Some(permission.actor)
            && permission.actor == permission.priority && *old(face_down)
            && permission.has_turn_up_cost && permission.paid && *old(timestamp) <= latest && latest < u64::MAX),
        ok ==> !*final(face_down) && *final(timestamp) == latest + 1
            && *final(timestamp) > *old(timestamp),
        !ok ==> *final(face_down) == *old(face_down) && *final(timestamp) == *old(timestamp),
{
    if !matches!(permission.controller, Some(seat) if seat == permission.actor)
        || permission.actor != permission.priority || !*face_down || !permission.has_turn_up_cost
        || !permission.paid || *timestamp > latest || latest == u64::MAX {
        return false;
    }
    *face_down = false;
    *timestamp = latest + 1;
    true
}

}
