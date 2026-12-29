use vstd::prelude::*;

verus! {

pub open spec fn operand(base: Option<i64>) -> int {
    match base {
        Some(n) => n as int,
        None => 0,
    }
}

pub open spec fn fits(n: int) -> bool {
    i64::MIN as int <= n <= i64::MAX as int
}

// CR 208.2a: only the undetermined operand becomes zero. A representation
// failure is not a rules-level unknown and must not become a stat.
pub fn formula(base: Option<i64>, multiplier: i32, offset: i64) -> (stat: Option<i64>)
    ensures
        stat.is_some() <==> {
            let product = operand(base) * multiplier as int;
            fits(product) && fits(product + offset as int)
        },
        stat matches Some(n) ==> n as int == operand(base) * multiplier as int + offset as int,
{
    let n = base.unwrap_or(0);
    let product = n.checked_mul(multiplier as i64)?;
    product.checked_add(offset)
}

// CR 707.9d: an exception to either half excludes a joint ability as a
// whole. Two distinct abilities are tested independently.
pub fn keep_stats(power: bool, toughness: bool, fixed_power: bool, fixed_toughness: bool)
    -> (keep: bool)
    ensures
        keep <==> (!power || !fixed_power) && (!toughness || !fixed_toughness),
{
    !(power && fixed_power || toughness && fixed_toughness)
}

// A layer 7a definition supersedes its printed placeholder, independently
// per characteristic. A later layer 7b setter always wins.
pub fn stat(printed: i64, defined: Option<i64>, set: Option<i64>) -> (n: i64)
    ensures
        set matches Some(x) ==> n == x,
        set.is_none() && defined.is_some() ==> n == defined.unwrap(),
        set.is_none() && defined.is_none() ==> n == printed,
{
    match set {
        Some(value) => value,
        None => match defined {
            Some(value) => value,
            None => printed,
        },
    }
}

}
