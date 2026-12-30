use vstd::prelude::*;

verus! {

// Each chosen target consumes a positive part of the announced total. The
// caller accepts a complete division only when the remainder reaches zero.
pub fn allocate_share(remaining: u64, share: u64) -> (rest: Option<u64>)
    ensures
        rest.is_some() <==> 0 < share <= remaining,
        rest matches Some(n) ==> n as int + share as int == remaining as int && n < remaining,
{
    if share == 0 || share > remaining {
        None
    } else {
        Some(remaining - share)
    }
}

pub open spec fn share_total(parts: Seq<u64>) -> nat
    decreases parts.len(),
{
    if parts.len() == 0 { 0nat } else { share_total(parts.drop_last()) + parts.last() as nat }
}

pub open spec fn partition(parts: Seq<u64>, amount: int) -> bool {
    &&& share_total(parts) == amount
    &&& forall|j: int| 0 <= j < parts.len() ==> #[trigger] parts[j] > 0
}

// Work backwards so the invariant covers both rejected and accepted splits.
pub fn exact_division(amount: u64, parts: &[u64]) -> (ok: bool)
    ensures ok <==> partition(parts@, amount as int),
{
    let mut remaining = amount;
    let mut i = parts.len();
    assert(parts@.take(i as int) =~= parts@);
    while i > 0
        invariant
            i <= parts.len(),
            partition(parts@, amount as int) <==> partition(parts@.take(i as int), remaining as int),
        decreases i,
    {
        let ghost prefix = parts@.take(i as int);
        let ghost shorter = parts@.take(i - 1);
        assert(prefix.drop_last() =~= shorter);
        assert(prefix.last() == parts@[i - 1]);
        assert(forall|j:int| 0 <= j < i - 1 ==> #[trigger] shorter[j] == prefix[j]);
        let share = parts[i - 1];
        if let Some(rest) = allocate_share(remaining, share) {
            assert(partition(prefix, remaining as int) <==> partition(shorter, rest as int)) by {
                if partition(shorter, rest as int) {
                    assert forall|j: int| 0 <= j < prefix.len() implies #[trigger] prefix[j] > 0 by {
                        if j == i - 1 { assert(prefix[j] == share); }
                        else { assert(shorter[j] > 0); }
                    }
                }
            }
            remaining = rest;
        } else {
            assert(prefix[i - 1] == share);
            return false;
        }
        i -= 1;
    }
    remaining == 0
}

pub struct Price {
    pub base: u64,
    pub variable: u64,
    pub increase: u64,
    pub command_tax: u64,
    pub reduction: u64,
    pub minimum: u64,
    pub required: [u64; 6],
}

pub fn matches_parity(base: u64, x: u64, even: bool) -> (ok: bool)
    ensures ok <==> (((base as int + x) % 2 == 0) == even),
{
    (base % 2 == x % 2) == even
}

// The admission check establishes consecutive, nondecreasing group IDs.
// A nonempty slice spans exactly one run iff neither boundary cuts a run.
pub fn entire_group(ids: &[usize], first: usize, n: usize) -> (ok: bool)
    ensures
        ok ==> 0 < n && first as int + n <= ids.len(),
        ok ==> ids@[first as int] == ids@[first as int + n - 1],
        ok && first > 0 ==> ids@[first - 1] != ids@[first as int],
        ok && first as int + n < ids.len() ==> ids@[first as int + n] != ids@[first as int],
{
    if first >= ids.len() || n == 0 || n > ids.len() - first {
        return false;
    }
    let end = first + n;
    let id = ids[first];
    ids[end - 1] == id
        && (first == 0 || ids[first - 1] != id)
        && (end == ids.len() || ids[end] != id)
}

pub fn cast_access(granted: bool, prohibited: bool, visible: bool) -> (ok: bool)
    ensures ok <==> granted && !prohibited && visible,
{
    granted && !prohibited && visible
}

pub open spec fn increased(p: Price) -> int {
    p.base as int + p.variable + p.increase + p.command_tax
}

// The caller has already folded the selected base and all additions.
// Only generic mana can be reduced here; colored and C lanes count
// towards the floor and must never be charged a second time.
pub fn generic(p: Price) -> (result: Option<u64>)
    ensures
        result.is_some() <==> increased(p) <= u64::MAX as int,
        result matches Some(g) ==> {
            let reduced = if increased(p) < p.reduction { 0int }
                else { increased(p) - p.reduction };
            let fixed = crate::progression::total_view(p.required@);
            &&& g >= reduced
            &&& g as int + fixed >= p.minimum
            &&& (g == reduced || g as int + fixed == p.minimum)
        },
{
    let x = p.base.checked_add(p.variable)?;
    let y = x.checked_add(p.increase)?;
    let z = y.checked_add(p.command_tax)?;
    let reduced = z.saturating_sub(p.reduction);
    let fixed = crate::progression::total(&p.required);
    let floor = (p.minimum as u128).saturating_sub(fixed) as u64;
    if reduced < floor { Some(floor) } else { Some(reduced) }
}

pub fn affordable(life: i64, price: u64) -> (ok: bool)
    ensures ok <==> price == 0 || price as int <= life as int,
{
    price == 0 || (life >= 0 && price <= life as u64)
}

pub fn spend_life(life: i64, price: u64) -> (remaining: Option<i64>)
    ensures
        remaining.is_some() <==> price == 0 || price as int <= life as int,
        remaining matches Some(n) ==> n as int + price == life as int,
{
    if affordable(life, price) { Some(life - price as i64) } else { None }
}

pub struct Settlement {
    pub pool: [u64; 6],
    pub paid: [u64; 6],
    pub required: [u64; 6],
    pub generic: u64,
    pub life: i64,
    pub life_cost: u64,
}

pub enum Debit {
    Mana,
    Life,
    Paid([u64; 6]),
}

// The life debit itself is a replaceable event, not an unconditional
// subtraction. Legality depends on affordability *before* the replacement.
pub fn debit(s: Settlement) -> (result: Debit)
    ensures
        result is Paid <==> (
            (s.life_cost == 0 || s.life_cost as int <= s.life as int)
            && crate::progression::total_view(s.paid@) ==
                crate::progression::total_view(s.required@) + s.generic as int
            && forall |i: int| 0 <= i < 6 ==>
                s.required@[i] <= (#[trigger] s.paid@[i]) <= s.pool@[i]),
        result matches Debit::Paid(pool) ==> {
            &&& forall |i: int| 0 <= i < 6 ==>
                (#[trigger] pool@[i]) as int + s.paid@[i] == s.pool@[i] as int
            &&& crate::progression::total_view(pool@) + crate::progression::total_view(s.paid@)
                == crate::progression::total_view(s.pool@)
        },
{
    match crate::progression::pay_exact(&s.required, &s.pool, &s.paid, s.generic) {
        None => Debit::Mana,
        Some(pool) => if affordable(s.life, s.life_cost) { Debit::Paid(pool) } else { Debit::Life },
    }
}

}
