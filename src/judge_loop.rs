//! Exact native cycles. The adapter supplies the two complete game encodings
//! and witnesses the successful prefix by actually running the fixed commands.
use crate::loop_certificate as cert;
use vstd::prelude::*;

verus! {

pub open spec fn at_checkpoint(step: cert::Step, initial: cert::State, len: nat,
    rounds: nat, index: nat) -> Option<cert::State>
{
    match cert::repeat(step, initial, len, rounds) {
        Some(s) => cert::prefix(step, s, index),
        None => None,
    }
}

pub(crate) proof fn identity(step: cert::Step, initial: cert::State, len: nat, rounds: nat)
    requires cert::prefix(step, initial, len) == Some(initial),
    ensures cert::repeat(step, initial, len, rounds) == Some(initial),
    decreases rounds,
{
    if rounds > 0 {
        identity(step, initial, len, (rounds - 1) as nat);
    }
}

// Equality at the round boundary suffices even when the requested endpoint
// lies inside a round. No claim is made for a failed or undecided replay.
pub fn certify(initial: &[u8], observed: &[u8], len: usize, limit: u64,
    rounds: u64, index: usize) -> (ok: bool)
    ensures
        ok == (initial@ == observed@ && len > 0 && limit > 0 &&
            ((rounds < limit && index < len) || (rounds == limit && index == 0))),
        ok ==> forall|step: cert::Step|
            cert::prefix(step, initial@, len as nat) == Some(observed@) ==>
                #[trigger] at_checkpoint(step, initial@, len as nat, rounds as nat, index as nat)
                    == cert::prefix(step, initial@, index as nat),
{
    if len == 0 || limit == 0 ||
        !((rounds < limit && index < len) || (rounds == limit && index == 0)) {
        return false;
    }
    if cert::close(observed, initial).is_none() {
        return false;
    }
    proof {
        assert forall|step: cert::Step|
            cert::prefix(step, initial@, len as nat) == Some(observed@) implies
                #[trigger] at_checkpoint(step, initial@, len as nat, rounds as nat, index as nat)
                    == cert::prefix(step, initial@, index as nat) by {
            identity(step, initial@, len as nat, rounds as nat);
        }
    }
    true
}

pub fn earlier(round: u64, index: usize, end_round: u64, end_index: usize) -> (ok: bool)
    ensures ok == (round < end_round || (round == end_round && index < end_index)),
{
    round < end_round || (round == end_round && index < end_index)
}

pub enum Verdict {
    Unproven,
    Ask,
    Draw,
}

// The adapter must establish the provenance and mandatory vocabulary of the
// replay. Missing intervention decisions never authorize a terminal result.
pub fn forced(initial: &[u8], observed: &[u8], mandatory: bool, declined: &[bool; 2])
    -> (decision: Verdict)
    ensures
        decision is Draw <==> initial@ == observed@ && mandatory && declined@[0] && declined@[1],
        decision is Ask <==> initial@ == observed@ && mandatory && !(declined@[0] && declined@[1]),
        decision is Unproven <==> initial@ != observed@ || !mandatory,
        decision is Draw ==> forall |step: cert::Step, n: nat|
            cert::prefix(step, initial@, 2) == Some(observed@) ==>
                #[trigger] cert::repeat(step, initial@, 2, n) == Some(initial@),
{
    if !mandatory || cert::close(observed, initial).is_none() {
        return Verdict::Unproven;
    }
    if !declined[0] || !declined[1] {
        return Verdict::Ask;
    }
    assert forall |step: cert::Step, n: nat|
        cert::prefix(step, initial@, 2) == Some(observed@) implies
        #[trigger] cert::repeat(step, initial@, 2, n) == Some(initial@) by {
        identity(step, initial@, 2, n);
    }
    Verdict::Draw
}

}
