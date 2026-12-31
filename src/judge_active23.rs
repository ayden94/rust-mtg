//! Signed power thresholds, permanent designations and counter conversion.
use vstd::prelude::*;

verus! {

pub open spec fn power_sum(xs: Seq<i64>) -> int
    decreases xs.len()
{
    if xs.len() == 0 { 0 } else { power_sum(xs.drop_last()) + xs.last() }
}

pub fn sufficient(powers: &[i64], minimum: u64) -> (meets: bool)
    ensures meets <==> power_sum(powers@) >= minimum,
{
    let mut total = 0i128;
    let mut i = 0usize;
    while i < powers.len()
        invariant
            i <= powers.len(),
            i * (i64::MIN as int) <= total <= i * (i64::MAX as int),
            total == power_sum(powers@.take(i as int)),
        decreases powers.len() - i,
    {
        proof {
            let next = powers@.take(i as int + 1);
            assert(next.drop_last() =~= powers@.take(i as int));
            assert(next.last() == powers@[i as int]);
            assert(i < 18446744073709551615int);
        }
        total += powers[i] as i128;
        i += 1;
    }
    assert(powers@.take(i as int) =~= powers@);
    total >= minimum as i128
}

pub fn counters(existing: u64, power: i64) -> (result: Option<u64>)
    ensures
        power <= 0 ==> result == Some(existing),
        power > 0 ==> (result.is_some() <==> existing as int + power <= u64::MAX),
        result matches Some(n) ==> n as int == existing as int + if power > 0 { power as int } else { 0 },
{
    if power <= 0 { Some(existing) } else { existing.checked_add(power as u64) }
}

pub fn acquire_story(already: bool, enabled: bool, count: usize) -> (gain: bool)
    ensures
        gain ==> !already,
        (already || gain) <==> (already || (enabled && count >= 3)),
{
    !already && enabled && count >= 3
}

}
