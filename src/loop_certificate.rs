use vstd::prelude::*;

verus! {

// Full canonical Scenario encodings, not projections onto the growing counters.
pub type State = Seq<u8>;
pub type Step = spec_fn(State, nat) -> Option<State>;
pub type Shift = spec_fn(State, nat) -> State;

pub open spec fn prefix(step: Step, start: State, count: nat) -> Option<State>
    decreases count,
{
    if count == 0 { Some(start) } else {
        let i = (count - 1) as nat;
        match prefix(step, start, i) {
            Some(s) => step(s, i),
            None => None,
        }
    }
}

pub open spec fn repeat(step: Step, start: State, len: nat, rounds: nat) -> Option<State>
    decreases rounds,
{
    if rounds == 0 { Some(start) } else {
        match repeat(step, start, len, (rounds - 1) as nat) {
            Some(s) => prefix(step, s, len),
            None => None,
        }
    }
}

pub struct Closure {
    endpoints: Ghost<(State, State)>,
}

impl Closure {
    #[verifier::type_invariant]
    spec fn closed(&self) -> bool { self.endpoints@.0 == self.endpoints@.1 }
    pub closed spec fn observed(&self) -> State { self.endpoints@.0 }
    pub closed spec fn expected(&self) -> State { self.endpoints@.1 }

    pub fn endpoints(&self) -> (images: Ghost<(State, State)>)
        ensures images@ == (self.observed(), self.expected()), images@.0 == images@.1,
    {
        proof { use_type_invariant(self); }
        self.endpoints
    }
}

// Seal only after comparing every byte, including cursor, stack, and pending work.
pub fn close(observed: &[u8], expected: &[u8]) -> (result: Option<Closure>)
    ensures
        result.is_some() == (observed@ == expected@),
        result matches Some(c) ==> c.observed() == observed@ && c.expected() == expected@,
{
    if observed.len() != expected.len() { return None; }
    let mut i = 0;
    while i < observed.len()
        invariant
            i <= observed.len() == expected.len(),
            forall|j: int| 0 <= j < i ==> observed@[j] == expected@[j],
        decreases observed.len() - i,
    {
        if observed[i] != expected[i] { return None; }
        i += 1;
    }
    assert(observed@ =~= expected@);
    Some(Closure { endpoints: Ghost((observed@, expected@)) })
}

pub proof fn exact_jump(tracked c: &Closure, step: Step, len: nat, rounds: nat)
    requires prefix(step, c.expected(), len) == Some(c.observed()),
    ensures repeat(step, c.expected(), len, rounds) == Some(c.expected()),
    decreases rounds,
{
    use_type_invariant(c);
    if rounds > 0 { exact_jump(c, step, len, (rounds - 1) as nat); }
}

// The index fixes the action and fuel. Only the observed edges need a lift
// law. A timeout, illegal action, missing priority or choice has no such edge.
pub open spec fn guarded_edges(step: Step, shift: Shift, path: Seq<State>) -> bool {
    forall|i: nat, offset: nat| i + 1 < path.len() ==>
        #[trigger] step(shift(path[i as int], offset), i)
            == Some(shift(path[i as int + 1], offset))
}

pub proof fn lifted_prefix(step: Step, shift: Shift, path: Seq<State>, count: nat, offset: nat)
    requires count < path.len(), guarded_edges(step, shift, path),
    ensures prefix(step, shift(path[0], offset), count) == Some(shift(path[count as int], offset)),
    decreases count,
{
    if count > 0 {
        let i = (count - 1) as nat;
        lifted_prefix(step, shift, path, i, offset);
        assert(step(shift(path[i as int], offset), i) == Some(shift(path[count as int], offset)));
    }
}

pub proof fn growing_jump(tracked c: &Closure, step: Step, shift: Shift, path: Seq<State>,
    offset: nat, rounds: nat)
    requires
        path.len() >= 2,
        c.observed() == path.last(),
        c.expected() == shift(path[0], 1),
        forall|n: nat| #[trigger] shift(c.expected(), n) == shift(path[0], n + 1),
        guarded_edges(step, shift, path),
    ensures
        repeat(step, shift(path[0], offset), (path.len() - 1) as nat, rounds)
            == Some(shift(path[0], offset + rounds)),
    decreases rounds,
{
    use_type_invariant(c);
    if rounds > 0 {
        let n = (rounds - 1) as nat;
        growing_jump(c, step, shift, path, offset, n);
        lifted_prefix(step, shift, path, (path.len() - 1) as nat, offset + n);
        assert(shift(c.expected(), offset + n) == shift(path[0], offset + rounds));
    }
}

// Shorten uses the same action-indexed lift at an interior priority checkpoint.
pub proof fn growing_checkpoint(tracked c: &Closure, step: Step, shift: Shift, path: Seq<State>,
    rounds: nat, index: nat)
    requires
        index + 1 < path.len(),
        c.observed() == path.last(),
        c.expected() == shift(path[0], 1),
        shift(path[0], 0) == path[0],
        forall|n: nat| #[trigger] shift(c.expected(), n) == shift(path[0], n + 1),
        guarded_edges(step, shift, path),
    ensures
        match repeat(step, path[0], (path.len() - 1) as nat, rounds) {
            Some(s) => prefix(step, s, index) == Some(shift(path[index as int], rounds)),
            None => false,
        },
{
    growing_jump(c, step, shift, path, 0, rounds);
    lifted_prefix(step, shift, path, index, rounds);
}

#[derive(Clone, Copy)]
pub enum Evidence<'a> { Uncertified, Voluntary(&'a Closure), Mandatory(&'a Closure) }

// The adapter projects actions and trace entries. A trigger resolution
// never overrides a blocked entry elsewhere in the same segment.
#[derive(Clone, Copy)]
pub enum Signal { First, Second, Neutral, ResolvedTrigger, Blocked }

pub fn contains(signals: &[Signal], needle: Signal) -> (found: bool)
    ensures found == signals@.contains(needle),
{
    let mut i = 0;
    while i < signals.len()
        invariant
            i <= signals.len(),
            forall|j: int| 0 <= j < i ==> signals@[j] != needle,
        decreases signals.len() - i,
    {
        match (signals[i], needle) {
            (Signal::First, Signal::First)
            | (Signal::Second, Signal::Second)
            | (Signal::Neutral, Signal::Neutral)
            | (Signal::ResolvedTrigger, Signal::ResolvedTrigger)
            | (Signal::Blocked, Signal::Blocked) => {
                assert(signals@[i as int] == needle);
                return true;
            },
            _ => {},
        }
        i += 1;
    }
    false
}

pub fn classify<'a>(c: &'a Closure, signals: &[Signal]) -> (result: Evidence<'a>)
    ensures
        (result is Mandatory) == (!signals@.contains(Signal::First)
            && !signals@.contains(Signal::Second)
            && signals@.contains(Signal::ResolvedTrigger)
            && !signals@.contains(Signal::Blocked)),
        (result is Voluntary) == (signals@.contains(Signal::First) != signals@.contains(Signal::Second)),
        result matches Evidence::Mandatory(w) ==> w == c,
        result matches Evidence::Voluntary(w) ==> w == c,
{
    let one = contains(signals, Signal::First);
    let two = contains(signals, Signal::Second);
    let forced = contains(signals, Signal::ResolvedTrigger) && !contains(signals, Signal::Blocked);
    if one != two { Evidence::Voluntary(c) }
    else if !one && !two && forced { Evidence::Mandatory(c) }
    else { Evidence::Uncertified }
}

// Affordability and targets are deliberately absent: they may change at
// later priority points. Only a tap cost can make an ability unavailable.
pub fn cannot_activate(taps: &[bool], tapped: bool, creature: bool, sick: bool) -> (blocked: bool)
    ensures blocked == (forall|i: int| 0 <= i < taps.len() ==>
        taps@[i] && (tapped || (creature && sick))),
{
    let mut i = 0;
    while i < taps.len()
        invariant
            i <= taps.len(),
            forall|j: int| 0 <= j < i ==> taps@[j] && (tapped || (creature && sick)),
        decreases taps.len() - i,
    {
        if !taps[i] || !(tapped || (creature && sick)) {
            assert(!(taps@[i as int] && (tapped || (creature && sick))));
            return false;
        }
        i += 1;
    }
    true
}

#[derive(Clone, Copy)]
pub enum Answer { Accept, Shorten, Decline { both: bool } }

pub enum Stop<E> {
    InvalidInitialState, EmptySegment, ActionBudget, AutomaticBudget, PendingChoice, NoPriority,
    IllegalAction { reason: E }, NoInvariant, NotShortcuttable, InvalidResponse,
}

pub struct Input<P, A> {
    actor: P,
    action: A,
}

impl<P, A> Input<P, A> {
    pub closed spec fn decision(self) -> (P, A) {
        (self.actor, self.action)
    }
}

pub fn authorize<P, A, E>(holder: Option<P>, action: A, priority_action: bool)
    -> (r: Result<Input<P, A>, Stop<E>>)
    ensures
        (r is Ok) == (holder is Some && priority_action),
        r matches Ok(w) ==> holder == Some(w.decision().0) && action == w.decision().1,
        (r == Err(Stop::NoPriority)) == (holder is None),
        (r == Err(Stop::NotShortcuttable)) == (holder is Some && !priority_action),
{
    let Some(actor) = holder else { return Err(Stop::NoPriority) };
    if !priority_action { return Err(Stop::NotShortcuttable); }
    Ok(Input { actor, action })
}

pub enum Boundary { Priority, Suspended, Choice, End }

// A successful witness is exactly the already-authorized input paired
// with an actual successful callback result returning to priority.
pub fn record<P, A, S, T, E>(input: Input<P, A>, acted: Result<(S, T, Boundary), E>)
    -> (r: Result<(P, A, S, T), Stop<E>>)
    ensures
        (r is Ok) == (acted matches Ok((_, _, Boundary::Priority))),
        r matches Ok((p, a, s, t)) ==> (p, a) == input.decision()
            && acted == Ok((s, t, Boundary::Priority)),
        acted matches Ok((s, t, Boundary::Priority)) ==>
            r == Ok((input.decision().0, input.decision().1, s, t)),
        acted matches Ok((_, _, Boundary::Suspended)) ==> r == Err(Stop::AutomaticBudget),
        acted matches Ok((_, _, Boundary::Choice)) ==> r == Err(Stop::PendingChoice),
        acted matches Ok((_, _, Boundary::End)) ==> r == Err(Stop::NoPriority),
        acted matches Err(reason) ==> r == Err(Stop::IllegalAction { reason }),
{
    match acted {
        Ok((s, t, Boundary::Priority)) => Ok((input.actor, input.action, s, t)),
        Ok((_, _, Boundary::Suspended)) => Err(Stop::AutomaticBudget),
        Ok((_, _, Boundary::Choice)) => Err(Stop::PendingChoice),
        Ok((_, _, Boundary::End)) => Err(Stop::NoPriority),
        Err(reason) => Err(Stop::IllegalAction { reason }),
    }
}

// A failed certification has no constructor for a draw or a checkpoint.
pub enum Halt { Suspended, NotShortcuttable, Unknown, Rejected }

pub fn halt<E>(stop: &Stop<E>, analysis: bool) -> (h: Halt)
    ensures
        (h is Suspended) == (*stop is ActionBudget || *stop is AutomaticBudget),
        (h is NotShortcuttable) == (*stop is PendingChoice || *stop is NotShortcuttable),
        (h is Rejected) ==> !analysis,
        (*stop is NoInvariant) ==> h is Unknown,
        (h is Unknown) ==> (analysis || *stop is NoInvariant),
{
    match stop {
        Stop::ActionBudget | Stop::AutomaticBudget => Halt::Suspended,
        Stop::PendingChoice | Stop::NotShortcuttable => Halt::NotShortcuttable,
        Stop::NoInvariant => Halt::Unknown,
        _ if analysis => Halt::Unknown,
        _ => Halt::Rejected,
    }
}

pub struct CheckpointPermit { private: () }

pub fn before_end(round: &[u32], limit: &[u32]) -> (ok: bool)
    ensures ok == (crate::numbers::magnitude(round@) < crate::numbers::magnitude(limit@)),
{
    crate::numbers::unsigned(round, limit, true).is_none()
}

impl CheckpointPermit {
    pub fn permits_change(&self, proposed: &[u8], alternative: &[u8]) -> (allowed: bool)
        ensures allowed == (proposed@ != alternative@),
    {
        let CheckpointPermit { private: () } = self;
        close(proposed, alternative).is_none()
    }
}

pub enum Decision<'a> { Invalid, Finish, Checkpoint(CheckpointPermit), Draw(&'a Closure) }

pub fn decide(evidence: Evidence<'_>, possible: bool, responder_ok: bool, answer: Answer)
    -> (result: Decision<'_>)
    ensures
        (result is Draw) == (responder_ok && evidence is Mandatory && match answer {
            Answer::Decline { both } => both,
            _ => !possible,
        }),
        (result is Checkpoint) == (responder_ok && answer is Shorten
            && (!(evidence is Mandatory) || possible)),
        (result is Finish) == (responder_ok && answer is Accept
            && (!(evidence is Mandatory) || possible)),
        result matches Decision::Draw(c) ==> evidence == Evidence::Mandatory(c),
{
    if !responder_ok { return Decision::Invalid; }
    match (answer, evidence) {
        (Answer::Decline { both: true }, Evidence::Mandatory(c)) => Decision::Draw(c),
        (Answer::Decline { .. }, _) => Decision::Invalid,
        (_, Evidence::Mandatory(c)) if !possible => Decision::Draw(c),
        (Answer::Shorten, _) => Decision::Checkpoint(CheckpointPermit { private: () }),
        (Answer::Accept, _) => Decision::Finish,
    }
}

}
