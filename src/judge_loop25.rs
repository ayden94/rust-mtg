//! Certified descent from a flat endpoint into a repeated native segment.
use crate::judge_loop;
use vstd::prelude::*;

verus! {

pub fn checkpoint(initial: &[u8], observed: &[u8], width: usize, times: u64,
    position: u64) -> (offset: Option<usize>)
    ensures
        offset.is_some() == (initial@ == observed@ && width > 0 && times > 0 &&
            position <= width as int * times as int),
        offset matches Some(i) ==> i < width && i == position as int % width as int &&
            forall|step: crate::loop_certificate::Step|
                crate::loop_certificate::prefix(step, initial@, width as nat) == Some(observed@) ==>
                #[trigger] judge_loop::at_checkpoint(step, initial@, width as nat,
                    (position as nat / width as nat) as nat, i as nat)
                    == crate::loop_certificate::prefix(step, initial@, i as nat),
{
    if width == 0 || times == 0 { return None; }
    let w = width as u64;
    let rounds = position / w;
    let index = (position % w) as usize;
    proof {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(position as int, w as int);
        if rounds < times {
            vstd::arithmetic::mul::lemma_mul_inequality((rounds + 1) as int, times as int, w as int);
        } else if rounds > times {
            vstd::arithmetic::mul::lemma_mul_inequality((times + 1) as int, rounds as int, w as int);
        }
        assert((position <= width as int * times as int) ==
            (rounds < times || (rounds == times && index == 0))) by(nonlinear_arith)
            requires position == w as int * rounds as int + index, index < w, w == width, w > 0,
                rounds < times ==> (rounds + 1) * w <= times * w,
                rounds > times ==> (times + 1) * w <= rounds * w;
    }
    if judge_loop::certify(initial, observed, width, times, rounds, index) {
        Some(index)
    } else { None }
}

pub open spec fn first_unanswered(live: Seq<u8>, declined: Seq<bool>, seat: u8) -> bool {
    exists|i: int| 0 <= i < live.len() && #[trigger] live[i] == seat
        && (forall|j: int| 0 <= j < i ==>
            live[j] < declined.len() && declined[live[j] as int])
        && (seat >= declined.len() || !declined[seat as int])
}

pub fn first_missing(live: &[u8], declined: &[bool]) -> (who: Option<u8>)
    ensures
        who.is_none() == (forall|i:int| 0 <= i < live.len() ==>
            live@[i] < declined.len() && declined@[live@[i] as int]),
        who matches Some(s) ==> live@.contains(s) &&
            (s >= declined.len() || !declined@[s as int]),
        who matches Some(s) ==> first_unanswered(live@, declined@, s),
{
    let mut i = 0;
    while i < live.len()
        invariant i <= live.len(), forall|j:int| 0 <= j < i ==>
            live@[j] < declined.len() && declined@[live@[j] as int],
        decreases live.len() - i,
    {
        let seat = live[i];
        if seat as usize >= declined.len() || !declined[seat as usize] {
            assert(live@[i as int] == seat);
            return Some(seat);
        }
        i += 1;
    }
    None
}

pub enum Mandatory { Open, Intervene(u8), Draw }

// The native action consumed one queue entry per choice receipt. A responder
// cannot replace an earlier player's answer or reuse the proposed answer.
pub fn alternative(original: &[usize], owners: &[u8], at: usize, actor: u8, suffix: &[usize])
    -> (result: Option<Vec<usize>>)
    ensures
        result.is_some() == (owners.len() == original.len() && at < original.len() &&
            owners@[at as int] == actor && (suffix.len() == 0 || suffix@[0] != original@[at as int])),
        result matches Some(q) ==> q@ == original@.take(at as int) + suffix@,
{
    if owners.len() != original.len() || at >= original.len() || owners[at] != actor ||
        (!suffix.is_empty() && suffix[0] == original[at]) { return None; }
    let mut q = Vec::new();
    let mut i = 0;
    while i < at
        invariant i <= at < original.len(), q@ == original@.take(i as int),
        decreases at - i,
    {
        q.push(original[i]);
        i += 1;
        assert(q@ =~= original@.take(i as int));
    }
    let mut j = 0;
    while j < suffix.len()
        invariant j <= suffix.len(), q@ == original@.take(at as int) + suffix@.take(j as int),
        decreases suffix.len() - j,
    {
        q.push(suffix[j]);
        j += 1;
        assert(q@ =~= original@.take(at as int) + suffix@.take(j as int));
    }
    assert(suffix@.take(j as int) =~= suffix@);
    Some(q)
}

pub fn mandatory(start: &[u8], observed: &[u8], edges: usize, live: &[u8], declines: &[bool])
    -> (r: Mandatory)
    ensures
        (r is Open) == (edges == 0 || live.len() < 2 || start@ != observed@),
        (r is Draw) == (edges > 0 && live.len() >= 2 && start@ == observed@ &&
            forall|j:int| 0 <= j < live.len() ==> live@[j] < declines.len() &&
                declines@[live@[j] as int]),
        r matches Mandatory::Intervene(s) ==> live@.contains(s)
            && (s >= declines.len() || !declines@[s as int]),
        r matches Mandatory::Intervene(s) ==> first_unanswered(live@, declines@, s),
        r is Draw ==> forall|step: crate::loop_certificate::Step, n:nat|
            crate::loop_certificate::prefix(step, start@, edges as nat) == Some(observed@) ==>
                #[trigger] crate::loop_certificate::repeat(step, start@, edges as nat, n)
                    == Some(start@),
{
    if edges == 0 || live.len() < 2 { return Mandatory::Open; }
    if crate::loop_certificate::close(observed, start).is_none() { return Mandatory::Open; }
    if let Some(s) = first_missing(live, declines) { return Mandatory::Intervene(s); }
    proof {
        assert forall|step: crate::loop_certificate::Step, n:nat|
            crate::loop_certificate::prefix(step, start@, edges as nat) == Some(observed@) implies
                #[trigger] crate::loop_certificate::repeat(step, start@, edges as nat, n)
                    == Some(start@) by {
            judge_loop::identity(step, start@, edges as nat, n);
        }
    }
    Mandatory::Draw
}
}
