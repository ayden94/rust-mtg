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

pub struct Price {
    pub base: u64,
    pub variable: u64,
    pub increase: u64,
    pub command_tax: u64,
    pub reduction: u64,
    pub minimum: u64,
    pub required: [u64; 6],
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
