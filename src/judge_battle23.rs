//! Executed declaration and combat-resource decisions.
use vstd::prelude::*;

verus! {

pub fn band(members: usize, bearers: usize) -> (legal: bool)
    ensures legal <==> 0 < bearers <= members && members as int <= bearers as int + 1,
{
    bearers != 0 && members >= bearers && members - bearers <= 1
}

pub fn rampage(n: u16, blockers: u32) -> (bonus: i64)
    ensures
        bonus >= 0,
        blockers <= 1 ==> bonus == 0,
        blockers > 1 ==> bonus as int == n as int * (blockers as int - 1),
{
    if blockers <= 1 { return 0; }
    let extra = (blockers - 1) as i64;
    assert(0 <= n as int * extra as int <= i64::MAX) by(nonlinear_arith)
        requires 0 <= extra <= 4294967295, 0 <= n <= 65535;
    (n as i64) * extra
}

pub fn carry(pool: u64, protected: u64, combat: bool) -> (split: (u64, u64))
    ensures
        split.0 as int + split.1 as int == pool as int,
        !combat ==> split.0 == 0,
        combat ==> split.0 <= protected && (split.0 == pool || split.0 == protected),
{
    let keep = if !combat { 0 } else if protected < pool { protected } else { pool };
    (keep, pool - keep)
}

}
