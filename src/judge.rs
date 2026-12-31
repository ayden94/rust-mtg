//! Commit boundary and priority invariants for the integrated adjudicator.
use vstd::prelude::*;

verus! {

// The adapter supplies a staged decision. A failure cannot publish its
// mutated snapshot or event suffix. Optional mana retention is a separate
// decision applied to the restored checkpoint, never to the failed stage.
pub struct Receipt<S, E, F> {
    pub state: S,
    pub events: Vec<E>,
    pub failure: Option<F>,
}

pub fn finish<S, E, F>(before: S, staged: Result<(S, Vec<E>), F>) -> (r: Receipt<S, E, F>)
    ensures
        match staged {
            Ok((after, events)) => r.failure == None && r.state == after && r.events == events,
            Err(reason) => r.failure == Some(reason) && r.state == before && r.events@.len() == 0,
        },
{
    match staged {
        Ok((state, events)) => Receipt { state, events, failure: None },
        Err(reason) => Receipt { state: before, events: Vec::new(), failure: Some(reason) },
    }
}

pub enum Pass {
    Invalid,
    HandOff,
    Resolve,
    EndStep,
}

// live and passed are identity masks, not counters: a departing seat
// cannot make another player's pass count twice.
pub fn pass(live: u32, passed: u32, actor: u32, empty: bool) -> (decision: Pass)
    ensures
        decision == Pass::Invalid <==>
            (actor == 0 || actor & actor.wrapping_sub(1) != 0 ||
             live & actor != actor || passed & live != passed || passed & actor != 0),
        decision != Pass::Invalid ==> (
            (decision == Pass::HandOff <==> passed | actor != live) &&
            (decision == Pass::Resolve <==> passed | actor == live && !empty) &&
            (decision == Pass::EndStep <==> passed | actor == live && empty)),
{
    if actor == 0 || actor & actor.wrapping_sub(1) != 0 || live & actor != actor
        || passed & live != passed || passed & actor != 0 {
        Pass::Invalid
    } else if passed | actor != live {
        Pass::HandOff
    } else if empty {
        Pass::EndStep
    } else {
        Pass::Resolve
    }
}

pub struct LandWindow {
    pub active: bool,
    pub main: bool,
    pub empty: bool,
    pub played: u64,
    pub additional: u64,
}

pub fn play_land(window: LandWindow) -> (accepted: bool)
    ensures accepted <==> window.active && window.main && window.empty
        && (window.played as int) < 1 + window.additional as int,
{
    window.active && window.main && window.empty && window.played <= window.additional
}

pub enum Reversal {
    Restore,
    Retain,
    Unavailable,
}

pub fn reversal(hidden_change: bool, retain: bool, independent: bool) -> (r: Reversal)
    ensures
        r == Reversal::Restore <==> !hidden_change && !retain,
        r == Reversal::Retain <==> !hidden_change && retain && independent,
        r == Reversal::Unavailable <==> hidden_change || (retain && !independent),
{
    if hidden_change || (retain && !independent) { Reversal::Unavailable }
    else if retain { Reversal::Retain }
    else { Reversal::Restore }
}

}
