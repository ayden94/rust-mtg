//! Reserve component of a guarded native shortcut. The adapter establishes
//! that the other components recur and that only resolution credits the lane.
use vstd::prelude::*;

verus! {

pub open spec fn after(base: u64, credit: u64, rounds: nat) -> int {
    base as int + credit as int * rounds as int
}

pub fn reserve(base: u64, credit: u64, rounds: u64) -> (result: Option<u64>)
    ensures
        result.is_some() <==> after(base, credit, rounds as nat) <= u64::MAX,
        result matches Some(n) ==> n == after(base, credit, rounds as nat),
        forall|i: nat| i < rounds ==> #[trigger] after(base, credit, i + 1)
            == after(base, credit, i) + credit,
{
    assert forall|i: nat| i < rounds implies #[trigger] after(base, credit, i + 1)
        == after(base, credit, i) + credit by {
        assert(credit as int * (i + 1) == credit as int * i + credit) by(nonlinear_arith);
    }
    let growth = credit.checked_mul(rounds)?;
    base.checked_add(growth)
}

pub fn checkpoint(limit: u64, rounds: u64, index: usize) -> (ok: bool)
    ensures ok == (limit > 0 &&
        ((rounds == limit && index == 0) || (rounds < limit && index == 2))),
{
    limit > 0 && ((rounds == limit && index == 0) || (rounds < limit && index == 2))
}

}
