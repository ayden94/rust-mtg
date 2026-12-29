//! From the guards on a single v4 replay to all offsets used by v5.
//! The codec and the deterministic action bodies are parameters. In
//! particular, this does not assume that the shortcut result is correct.
use crate::combo_runner::{self, reserve};
use crate::loop_certificate as cert;
use vstd::prelude::*;

verus! {

pub enum Growth {
    Mana(reserve::Mana),
    Damage(nat, nat),
}

pub open spec fn scale(delta: reserve::Mana, n: nat) -> reserve::Mana {
    |p, c| delta(p, c) * n
}

pub type Board<S> = combo_runner::State<S, reserve::Mana, reserve::Damage>;

pub open spec fn shift<S>(s: Board<S>, growth: Growth, n: nat) -> Board<S> {
    match growth {
        Growth::Mana(delta) => combo_runner::State { mana: reserve::plus(s.mana, scale(delta, n)), ..s },
        Growth::Damage(id, delta) => combo_runner::State { damage: reserve::add_mark(s.damage, (id, delta * n)), ..s },
    }
}

proof fn distribute(k: nat, i: nat, j: nat)
    ensures k * (i + j) == k * i + k * j,
{
    assert(k * (i + j) == k * i + k * j) by(nonlinear_arith);
}

pub proof fn scale_add(delta: reserve::Mana, i: nat, j: nat)
    ensures
        scale(delta, 0) == (|_: bool, _: reserve::Colour| 0nat),
        scale(delta, i + j) == reserve::plus(scale(delta, i), scale(delta, j)),
{
    assert(scale(delta, 0) =~= (|_: bool, _: reserve::Colour| 0nat));
    assert forall|p, c| #[trigger] scale(delta, i + j)(p, c)
        == reserve::plus(scale(delta, i), scale(delta, j))(p, c) by {
        distribute(delta(p, c), i, j);
    }
    assert(scale(delta, i + j) =~= reserve::plus(scale(delta, i), scale(delta, j)));
}

pub proof fn shift_laws<S>(s: Board<S>, growth: Growth, i: nat, j: nat)
    ensures
        shift(s, growth, 0) == s,
        shift(s, growth, i).phase == s.phase,
        shift(shift(s, growth, i), growth, j) == shift(s, growth, i + j),
{
    match growth {
        Growth::Mana(delta) => {
            scale_add(delta, i, j);
            reserve::mana_monoid(s.mana, scale(delta, i), scale(delta, j));
        },
        Growth::Damage(id, delta) => {
            distribute(delta, i, j);
            assert(reserve::add_mark(s.damage, (id, 0)) =~= s.damage);
            assert(reserve::add_mark(reserve::add_mark(s.damage, (id, delta * i)), (id, delta * j))
                =~= reserve::add_mark(s.damage, (id, delta * (i + j))));
        },
    }
}

pub open spec fn guard<S, T, E>(s: Board<S>, a: reserve::Action<S, T, E>, growth: Growth) -> bool {
    match growth {
        Growth::Mana(_) => forall|p, c| #[trigger] (a.demand)(p, c) <= (s.mana)(p, c),
        Growth::Damage(id, _) =>
            a.protected && s.damage.len() == 1 && s.damage[0].0 == id && s.damage[0].1 > 0,
    }
}

// Preserve the exact trace as well as the complete state, including the
// opaque payload. Only a priority-to-priority action can be a replay edge.
pub proof fn lift<S, T, E>(
    s: Board<S>, a: reserve::Action<S, T, E>, out: Board<S>, trace: Seq<T>, growth: Growth, n: nat,
)
    requires
        s.phase == combo_runner::Phase::Priority, out.phase == combo_runner::Phase::Priority,
        reserve::act(s, a) == Ok((out, trace)), guard(s, a, growth),
    ensures reserve::act(shift(s, growth, n), a) == Ok((shift(out, growth, n), trace)),
{
    match growth {
        Growth::Mana(delta) => reserve::act_add_mana_not_ended(s, a, scale(delta, n), out, trace),
        Growth::Damage(id, delta) => {
            assert(s.damage =~= seq![(id, s.damage[0].1)]);
            reserve::act_add_mark_reserve(s, a, id, s.damage[0].1, delta * n);
        },
    }
}

#[verifier::reject_recursive_types(S)]
pub struct Codec<S> {
    pub encode: spec_fn(Board<S>) -> cert::State,
    pub decode: spec_fn(cert::State) -> Board<S>,
}

impl<S> Codec<S> {
    pub open spec fn offset(self, growth: Growth) -> cert::Shift {
        |raw, n| (self.encode)(shift((self.decode)(raw), growth, n))
    }

    pub open spec fn step<T, E>(self, actions: Seq<reserve::Action<S, T, E>>) -> cert::Step {
        |raw, i: nat| {
            let s = (self.decode)(raw);
            if i >= actions.len() || s.phase != combo_runner::Phase::Priority { None }
            else {
                match reserve::act(s, actions[i as int]) {
                    Ok((out, _)) if out.phase == combo_runner::Phase::Priority => Some((self.encode)(out)),
                    _ => None,
                }
            }
        }
    }

    // A left inverse is needed only on the states in this run and their
    // shifts, not on arbitrary byte strings or unrepresentable payloads.
    pub open spec fn round_trip(self, raw: cert::State, growth: Growth) -> bool {
        let s = (self.decode)(raw);
        &&& (self.encode)(s) == raw
        &&& forall|n: nat| #[trigger] (self.decode)((self.offset(growth))(raw, n)) == shift(s, growth, n)
    }
}

pub open spec fn observed<S, T, E>(
    codec: Codec<S>, actions: Seq<reserve::Action<S, T, E>>, path: Seq<cert::State>, growth: Growth,
) -> bool {
    &&& actions.len() > 0 && path.len() == actions.len() + 1
    &&& forall|i: int| 0 <= i < path.len() ==> codec.round_trip(#[trigger] path[i], growth)
    &&& forall|i: int| 0 <= i < actions.len() ==> {
        let s = (codec.decode)(path[i]);
        let out = (codec.decode)(path[i + 1]);
        let a = #[trigger] actions[i];
        &&& s.phase == combo_runner::Phase::Priority && out.phase == combo_runner::Phase::Priority
        &&& guard(s, a, growth)
        &&& exists|events: Seq<T>| reserve::act(s, a) == Ok((out, events))
    }
}

pub proof fn guarded_replay<S, T, E>(
    codec: Codec<S>, actions: Seq<reserve::Action<S, T, E>>, path: Seq<cert::State>, growth: Growth,
)
    requires observed(codec, actions, path, growth),
    ensures cert::guarded_edges(codec.step(actions), codec.offset(growth), path),
{
    let step = codec.step(actions);
    let offset = codec.offset(growth);
    assert forall|i: nat, n: nat| i + 1 < path.len() implies
        #[trigger] step(offset(path[i as int], n), i) == Some(offset(path[i as int + 1], n)) by {
        let s = (codec.decode)(path[i as int]);
        let out = (codec.decode)(path[i as int + 1]);
        let a = actions[i as int];
        let events = choose|events: Seq<T>| reserve::act(s, a) == Ok((out, events));
        assert(codec.round_trip(path[i as int], growth));
        assert((codec.decode)(offset(path[i as int], n)) == shift(s, growth, n));
        lift(s, a, out, events, growth, n);
    }
}

pub proof fn certified_jump<S, T, E>(
    tracked seal: &cert::Closure, codec: Codec<S>, actions: Seq<reserve::Action<S, T, E>>,
    path: Seq<cert::State>, growth: Growth, start: nat, rounds: nat, index: nat,
)
    requires
        observed(codec, actions, path, growth),
        seal.observed() == path.last(),
        seal.expected() == (codec.offset(growth))(path[0], 1),
        index < actions.len(),
    ensures
        cert::repeat(codec.step(actions), (codec.offset(growth))(path[0], start), actions.len(), rounds)
            == Some((codec.offset(growth))(path[0], start + rounds)),
        cert::repeat(codec.step(actions), path[0], actions.len(), rounds)
            == Some((codec.offset(growth))(path[0], rounds)),
        cert::prefix(codec.step(actions), (codec.offset(growth))(path[0], rounds), index)
            == Some((codec.offset(growth))(path[index as int], rounds)),
{
    let s = (codec.decode)(path[0]);
    let offset = codec.offset(growth);
    guarded_replay(codec, actions, path, growth);
    assert(codec.round_trip(path[0], growth));
    shift_laws(s, growth, 0, 0);
    assert((codec.decode)(offset(path[0], 1)) == shift(s, growth, 1));
    assert forall|n: nat| #[trigger] offset(seal.expected(), n) == offset(path[0], n + 1) by {
        shift_laws(s, growth, 1, n);
    }
    cert::growing_jump(seal, codec.step(actions), offset, path, start, rounds);
    cert::growing_jump(seal, codec.step(actions), offset, path, 0, rounds);
    cert::growing_checkpoint(seal, codec.step(actions), offset, path, rounds, index);
}

}
