//! The protocol supplies checked steps; this module owns the fuel, event
//! ordering and reserve lifetime. No protocol types or JSON enter the proof.
use vstd::prelude::*;

pub mod reserve;

verus! {

#[derive(Clone, Copy)]
pub enum Phase {
    Priority,
    Automatic,
    StepEnded,
    Stopped,
}

pub struct State<S, M, D> {
    pub body: S,
    pub phase: Phase,
    pub mana: M,
    pub damage: D,
}

pub type Run<S, M, D, T, E> = Result<(State<S, M, D>, Vec<T>), E>;
pub type Outcome<S, M, D, T, E> = Result<(State<S, M, D>, Seq<T>), E>;
pub type Tick<S, M, D, T, E> = spec_fn(State<S, M, D>) -> Outcome<S, M, D, T, E>;

pub open spec fn view<S, M, D, T, E>(r: Run<S, M, D, T, E>) -> Outcome<S, M, D, T, E> {
    match r {
        Ok((s, events)) => Ok((s, events@)),
        Err(e) => Err(e),
    }
}

pub open spec fn once<S, M, D, T, E>(
    r: Outcome<S, M, D, T, E>, tick: Tick<S, M, D, T, E>,
) -> Outcome<S, M, D, T, E> {
    match r {
        Ok((s, events)) if s.phase == Phase::Automatic => match tick(s) {
            Ok((next, more)) => Ok((next, events + more)),
            Err(e) => Err(e),
        },
        _ => r,
    }
}

pub open spec fn resume<S, M, D, T, E>(
    r: Outcome<S, M, D, T, E>, fuel: nat, tick: Tick<S, M, D, T, E>,
) -> Outcome<S, M, D, T, E>
    decreases fuel,
{
    if fuel == 0 { r } else { resume(once(r, tick), (fuel - 1) as nat, tick) }
}

pub open spec fn prepend<S, M, D, T, E>(
    events: Seq<T>, r: Outcome<S, M, D, T, E>,
) -> Outcome<S, M, D, T, E> {
    match r {
        Ok((s, more)) => Ok((s, events + more)),
        Err(e) => Err(e),
    }
}

// Lean starts a fresh continuation, then concatenates on success. The
// iterative runner instead carries the previous trace across the boundary.
pub open spec fn resume_result<S, M, D, T, E>(
    r: Outcome<S, M, D, T, E>, fuel: nat, tick: Tick<S, M, D, T, E>,
) -> Outcome<S, M, D, T, E> {
    match r {
        Ok((s, events)) => prepend(events, resume(Ok((s, Seq::empty())), fuel, tick)),
        Err(e) => Err(e),
    }
}

proof fn resume_prefix<S, M, D, T, E>(
    events: Seq<T>, r: Outcome<S, M, D, T, E>, fuel: nat, tick: Tick<S, M, D, T, E>,
)
    ensures resume(prepend(events, r), fuel, tick) == prepend(events, resume(r, fuel, tick)),
    decreases fuel,
{
    if fuel > 0 {
        if let Ok((s, prefix)) = r {
            if let Ok((_, more)) = tick(s) {
                assert((events + prefix) + more =~= events + (prefix + more));
            }
        }
        assert(once(prepend(events, r), tick) == prepend(events, once(r, tick)));
        resume_prefix(events, once(r, tick), (fuel - 1) as nat, tick);
    }
}

pub proof fn continue_add<S, M, D, T, E>(
    r: Outcome<S, M, D, T, E>, first: nat, extra: nat, tick: Tick<S, M, D, T, E>,
)
    ensures
        resume(r, first + extra, tick) == resume(resume(r, first, tick), extra, tick),
        resume(r, first + extra, tick) == resume_result(resume(r, first, tick), extra, tick),
    decreases first,
{
    if first > 0 {
        continue_add(once(r, tick), (first - 1) as nat, extra, tick);
    } else {
        match r {
            Ok((s, events)) => {
                assert(events + Seq::empty() =~= events);
                resume_prefix(events, Ok((s, Seq::empty())), extra, tick);
            },
            Err(_) => stopped(r, extra, tick),
        }
    }
}

proof fn stopped<S, M, D, T, E>(
    r: Outcome<S, M, D, T, E>, fuel: nat, tick: Tick<S, M, D, T, E>,
)
    requires once(r, tick) == r,
    ensures resume(r, fuel, tick) == r,
    decreases fuel,
{
    if fuel > 0 { stopped(r, (fuel - 1) as nat, tick); }
}

// Little-endian digits let the executable countdown cover arbitrary Nat fuel.
pub open spec fn weight(i: nat) -> nat
    decreases i,
{
    if i == 0 { 1 } else { 256 * weight((i - 1) as nat) }
}

pub open spec fn budget(bytes: Seq<u8>) -> nat
    decreases bytes.len(),
{
    if bytes.len() == 0 { 0 } else {
        budget(bytes.drop_last()) + bytes.last() as nat * weight((bytes.len() - 1) as nat)
    }
}

proof fn write_digit(bytes: Seq<u8>, i: int, digit: u8)
    requires 0 <= i < bytes.len(),
    ensures budget(bytes.update(i, digit)) + bytes[i] as nat * weight(i as nat)
        == budget(bytes) + digit as nat * weight(i as nat),
    decreases bytes.len(),
{
    let changed = bytes.update(i, digit);
    if i + 1 == bytes.len() {
        assert(changed.drop_last() =~= bytes.drop_last());
    } else {
        assert(changed.drop_last() =~= bytes.drop_last().update(i, digit));
        write_digit(bytes.drop_last(), i, digit);
    }
}

proof fn decrement_digit(digit: nat, place: nat)
    requires digit > 0,
    ensures digit * place == ((digit - 1) as nat) * place + place,
{
    assert(digit * place == (digit - 1) * place + place) by (nonlinear_arith);
}

fn spend(bytes: &mut Vec<u8>) -> (paid: bool)
    ensures
        paid ==> budget(old(bytes)@) == 1 + budget(final(bytes)@),
        !paid ==> budget(old(bytes)@) == 0,
{
    let mut i = 0;
    while i < bytes.len()
        invariant
            i <= bytes.len(),
            bytes.len() == old(bytes).len(),
            budget(bytes@) + 1 == budget(old(bytes)@) + weight(i as nat),
            budget(old(bytes)@.take(i as int)) == 0,
            forall|j: int| i <= j < bytes.len() ==> #[trigger] bytes@[j] == old(bytes)@[j],
        decreases bytes.len() - i,
    {
        let digit = bytes[i];
        if digit > 0 {
            proof {
                write_digit(bytes@, i as int, (digit - 1) as u8);
                decrement_digit(digit as nat, weight(i as nat));
                assert(budget(bytes@.update(i as int, (digit - 1) as u8)) + weight(i as nat)
                    == budget(bytes@));
            }
            bytes.set(i, digit - 1);
            return true;
        }
        proof {
            write_digit(bytes@, i as int, 255);
            assert(budget(bytes@.update(i as int, 255)) == budget(bytes@) + 255 * weight(i as nat));
            assert(old(bytes)@.take(i + 1).drop_last() =~= old(bytes)@.take(i as int));
            assert(weight(i as nat + 1) == 256 * weight(i as nat));
        }
        bytes.set(i, 255);
        i += 1;
    }
    assert(old(bytes)@.take(i as int) =~= old(bytes)@);
    false
}

#[verifier::prophetic]
pub open spec fn models<S, M, D, T, E, F: Fn(State<S, M, D>) -> Run<S, M, D, T, E>>(
    f: F, step: Tick<S, M, D, T, E>,
) -> bool {
    forall|s, r| #[trigger] f.ensures((s,), r) ==> view(r) == step(s)
}

pub fn continue_from<S, M, D, T, E, F: Fn(State<S, M, D>) -> Run<S, M, D, T, E>>(
    initial: Run<S, M, D, T, E>, bytes: Vec<u8>, tick: F,
) -> (result: Run<S, M, D, T, E>)
    requires forall|s| #[trigger] tick.requires((s,)),
    ensures
        forall|step| #[trigger] models(tick, step) ==>
            view(result) == resume(view(initial), budget(bytes@), step),
        forall|step| #[trigger] models(tick, step) ==>
            view(result) == resume_result(view(initial), budget(bytes@), step),
{
    proof {
        assert forall|step| #[trigger] models(tick, step) implies
            resume(view(initial), budget(bytes@), step)
                == resume_result(view(initial), budget(bytes@), step) by {
            continue_add(view(initial), 0, budget(bytes@), step);
        }
    }
    let mut fuel = bytes;
    let mut current = initial;
    loop
        invariant
            forall|s| #[trigger] tick.requires((s,)),
            forall|step| #[trigger] models(tick, step) ==>
                resume(view(current), budget(fuel@), step)
                    == resume(view(initial), budget(bytes@), step),
            forall|step| #[trigger] models(tick, step) ==>
                resume(view(initial), budget(bytes@), step)
                    == resume_result(view(initial), budget(bytes@), step),
        decreases budget(fuel@),
    {
        let ghost before = current;
        let (s, mut events) = match current {
            Ok((s, events)) if matches!(s.phase, Phase::Automatic) => (s, events),
            _ => {
                proof {
                    assert forall|step| #[trigger] models(tick, step) implies
                        resume(view(current), budget(fuel@), step) == view(current) by {
                        stopped(view(current), budget(fuel@), step);
                    }
                }
                return current;
            },
        };
        let ghost remaining = budget(fuel@);
        if !spend(&mut fuel) { return Ok((s, events)); }
        let next = tick(s);
        current = match next {
            Ok((state, mut more)) => {
                events.append(&mut more);
                Ok((state, events))
            },
            Err(e) => Err(e),
        };
        proof {
            assert forall|step| #[trigger] models(tick, step) implies
                resume(view(current), budget(fuel@), step) == resume(view(before), remaining, step) by {
                assert(view(next) == step(s));
                assert(view(current) == once(view(before), step));
            }
        }
    }
}

}
