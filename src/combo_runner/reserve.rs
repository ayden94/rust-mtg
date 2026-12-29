use super::{Outcome, Phase, Run, State, Tick};
use vstd::prelude::*;

verus! {

// A lane is indexed by player and colour. The protocol projects its twelve
// BigUint balances here; neither amounts nor object identifiers are bounded.
pub enum Colour { White, Blue, Black, Red, Green, Colourless }
pub type Mana = spec_fn(bool, Colour) -> nat;
pub type Mark = (nat, nat);
pub type Damage = Seq<Mark>;
pub type Board<S> = State<S, Mana, Damage>;
pub type Answer<S, T, E> = Outcome<S, Mana, Damage, T, E>;

pub open spec fn plus(a: Mana, b: Mana) -> Mana {
    |p, c| a(p, c) + b(p, c)
}

pub open spec fn within(demand: Mana, balance: Mana) -> bool {
    forall|p, c| #[trigger] demand(p, c) <= balance(p, c)
}

pub open spec fn cap(a: Mana, demand: Mana) -> Mana {
    |p, c| if a(p, c) < demand(p, c) { a(p, c) } else { demand(p, c) }
}

pub open spec fn surplus(a: Mana, demand: Mana) -> Mana {
    |p, c| (a(p, c) - cap(a, demand)(p, c)) as nat
}

pub proof fn partition(balance: Mana, demand: Mana, extra: Mana)
    requires within(demand, balance),
    ensures
        cap(balance, demand) == demand,
        within(demand, plus(balance, extra)),
        cap(plus(balance, extra), demand) == demand,
        surplus(plus(balance, extra), demand) == plus(surplus(balance, demand), extra),
        plus(demand, surplus(balance, demand)) == balance,
{
    assert(cap(balance, demand) =~= demand);
    assert(cap(plus(balance, extra), demand) =~= demand);
    assert(surplus(plus(balance, extra), demand) =~= plus(surplus(balance, demand), extra));
    assert(plus(demand, surplus(balance, demand)) =~= balance);
}

pub proof fn mana_monoid(a: Mana, b: Mana, c: Mana)
    ensures
        plus(a, plus(b, c)) == plus(plus(a, b), c),
        plus(a, |_, _| 0nat) == a,
{
    assert(plus(a, plus(b, c)) =~= plus(plus(a, b), c));
    assert(plus(a, |_, _| 0nat) =~= a);
}

pub open spec fn add_mark(d: Damage, m: Mark) -> Damage {
    Seq::new(d.len(), |i: int|
        if d[i].0 == m.0 { (m.0, d[i].1 + m.1) } else { d[i] })
}

pub open spec fn split_mark(d: Damage, protected: bool) -> (Damage, Option<Mark>) {
    if protected && d.len() == 1 && d[0].1 > 0 {
        (seq![(d[0].0, 1nat)], Some((d[0].0, (d[0].1 - 1) as nat)))
    } else { (d, None) }
}

pub open spec fn restore<S, T, E>(r: Answer<S, T, E>, bank: Mana, mark: Option<Mark>)
    -> Answer<S, T, E>
{
    match r {
        Err(e) => Err(e),
        Ok((s, events)) => Ok((State {
            mana: if s.phase == Phase::StepEnded { s.mana } else { plus(s.mana, bank) },
            damage: match mark { Some(m) => add_mark(s.damage, m), None => s.damage },
            ..s
        }, events)),
    }
}

#[verifier::reject_recursive_types(S)]
pub struct Action<S, T, E> {
    pub demand: Mana,
    pub protected: bool,
    pub core: Tick<S, Mana, Damage, T, E>,
}

pub open spec fn act<S, T, E>(s: Board<S>, action: Action<S, T, E>) -> Answer<S, T, E> {
    if s.phase == Phase::Priority {
        let (damage, mark) = split_mark(s.damage, action.protected);
        let core = State { mana: cap(s.mana, action.demand), damage, ..s };
        restore((action.core)(core), surplus(s.mana, action.demand), mark)
    } else { (action.core)(s) }
}

pub proof fn act_add_mana_reserve<S, T, E>(s: Board<S>, a: Action<S, T, E>, extra: Mana)
    requires
        s.phase == Phase::Priority,
        forall|p, c| #[trigger] (a.demand)(p, c) <= (s.mana)(p, c),
    ensures
        act(State { mana: plus(s.mana, extra), ..s }, a) == restore(act(s, a), extra, None),
{
    partition(s.mana, a.demand, extra);
    let bank = surplus(s.mana, a.demand);
    let (damage, mark) = split_mark(s.damage, a.protected);
    let r = (a.core)(State { mana: cap(s.mana, a.demand), damage, ..s });
    if let Ok((out, _)) = r {
        mana_monoid(out.mana, bank, extra);
    }
}

pub proof fn act_add_mark_reserve<S, T, E>(
    s: Board<S>, a: Action<S, T, E>, id: nat, amount: nat, extra: nat,
)
    requires
        s.phase == Phase::Priority,
        a.protected,
        s.damage == seq![(id, amount)],
        amount > 0,
    ensures
        act(State { damage: add_mark(s.damage, (id, extra)), ..s }, a)
            == match act(s, a) {
                Err(e) => Err(e),
                Ok((out, events)) => Ok((State {
                    damage: add_mark(out.damage, (id, extra)), ..out
                }, events)),
            },
{
    assert(add_mark(s.damage, (id, extra)) =~= seq![(id, amount + extra)]);
    let core = State { mana: cap(s.mana, a.demand), damage: seq![(id, 1nat)], ..s };
    if let Ok((out, _)) = (a.core)(core) {
        let reserved = (amount - 1) as nat;
        assert(add_mark(out.damage, (id, reserved + extra))
            =~= add_mark(add_mark(out.damage, (id, reserved)), (id, extra)));
    }
}

pub proof fn act_add_mana_not_ended<S, T, E>(
    s: Board<S>, a: Action<S, T, E>, extra: Mana, out: Board<S>, events: Seq<T>,
)
    requires
        s.phase == Phase::Priority,
        forall|p, c| #[trigger] (a.demand)(p, c) <= (s.mana)(p, c),
        act(s, a) == Ok((out, events)),
        out.phase != Phase::StepEnded,
    ensures
        act(State { mana: plus(s.mana, extra), ..s }, a)
            == Ok((State { mana: plus(out.mana, extra), ..out }, events)),
{
    act_add_mana_reserve(s, a, extra);
}

pub proof fn deleted_mark(d: Damage, id: nat, extra: nat)
    requires forall|i: int| 0 <= i < d.len() ==> (#[trigger] d[i]).0 != id,
    ensures add_mark(d, (id, extra)) == d,
{
    assert(add_mark(d, (id, extra)) =~= d);
}

// The concrete bridge is deliberately conditional: only the resource fields
// are projected. The rest of the state, errors and event values are exact.
#[verifier::reject_recursive_types(S)]
#[verifier::reject_recursive_types(M)]
#[verifier::reject_recursive_types(D)]
#[verifier::reject_recursive_types(R)]
pub struct Contract<S, M, D, R, T, E> {
    pub mana: spec_fn(M) -> Mana,
    pub damage: spec_fn(D) -> Damage,
    pub mark: spec_fn(R) -> Mark,
    pub action: Action<S, T, E>,
}

impl<S, M, D, R, T, E> Contract<S, M, D, R, T, E> {
    pub open spec fn board(self, s: State<S, M, D>) -> Board<S> {
        State {
            body: s.body, phase: s.phase,
            mana: (self.mana)(s.mana), damage: (self.damage)(s.damage),
        }
    }

    pub open spec fn answer(self, r: Run<S, M, D, T, E>) -> Answer<S, T, E> {
        match r {
            Err(e) => Err(e),
            Ok((s, events)) => Ok((self.board(s), events@)),
        }
    }

    #[verifier::prophetic]
    pub open spec fn matches_callbacks<
        P: FnOnce(M) -> (M, M), Q: FnOnce(D) -> (D, Option<R>),
        F: FnOnce(State<S, M, D>) -> Run<S, M, D, T, E>,
        A: FnOnce(M, M) -> M, B: FnOnce(D, R) -> D,
    >(self, pay: P, protect: Q, core: F, credit: A, bump: B) -> bool {
        &&& forall|m, pair| #[trigger] pay.ensures((m,), pair) ==> (
            (self.mana)(pair.0) == cap((self.mana)(m), self.action.demand)
            && (self.mana)(pair.1) == surplus((self.mana)(m), self.action.demand))
        &&& forall|d, pair| #[trigger] protect.ensures((d,), pair) ==> (
            (self.damage)(pair.0),
            match pair.1 { Some(r) => Some((self.mark)(r)), None => None },
        ) == split_mark((self.damage)(d), self.action.protected)
        &&& forall|s, r| #[trigger] core.ensures((s,), r) ==>
            self.answer(r) == (self.action.core)(self.board(s))
        &&& forall|m, bank, out| #[trigger] credit.ensures((m, bank), out) ==>
            (self.mana)(out) == plus((self.mana)(m), (self.mana)(bank))
        &&& forall|d, mark, out| #[trigger] bump.ensures((d, mark), out) ==>
            (self.damage)(out) == add_mark((self.damage)(d), (self.mark)(mark))
    }
}

pub fn perform<S, M, D, R, T, E,
    P: FnOnce(M) -> (M, M), Q: FnOnce(D) -> (D, Option<R>),
    F: FnOnce(State<S, M, D>) -> Run<S, M, D, T, E>,
    A: FnOnce(M, M) -> M, B: FnOnce(D, R) -> D,
>(
    s: State<S, M, D>, pay: P, protect: Q, core: F, credit: A, bump: B,
) -> (result: Run<S, M, D, T, E>)
    requires
        forall|m| #[trigger] pay.requires((m,)),
        forall|d| #[trigger] protect.requires((d,)),
        forall|x| #[trigger] core.requires((x,)),
        forall|m, bank| #[trigger] credit.requires((m, bank)),
        forall|d, mark| #[trigger] bump.requires((d, mark)),
    ensures
        forall|c: Contract<S, M, D, R, T, E>|
            #[trigger] c.matches_callbacks(pay, protect, core, credit, bump) ==>
                c.answer(result) == act(c.board(s), c.action),
{
    if !matches!(s.phase, Phase::Priority) {
        return core(s);
    }
    let (mana, bank) = pay(s.mana);
    let (damage, mark) = protect(s.damage);
    let prepared = State { mana, damage, ..s };
    let (mut out, events) = core(prepared)?;
    if !matches!(out.phase, Phase::StepEnded) {
        out.mana = credit(out.mana, bank);
    }
    if let Some(m) = mark {
        out.damage = bump(out.damage, m);
    }
    Ok((out, events))
}

}
