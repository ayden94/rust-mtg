//! Signed layer-7c increments; neither multiplication sets base characteristics.
use vstd::prelude::*;

verus! {

pub fn increment(value: i64, triple: bool) -> (delta: Option<i64>)
    ensures
        delta matches Some(n) ==> n as int == if triple { value as int + value as int } else { value as int },
        delta.is_none() <==> triple && ((value as int + value as int) < i64::MIN || (value as int + value as int) > i64::MAX),
{
    if triple { value.checked_add(value) } else { Some(value) }
}

pub fn goad_score(count: usize, player: bool, goader: bool) -> (n: u128)
    ensures n == count as int + if player { if goader && count > 0 { count as int - 1 } else { count as int } } else { 0int },
{
    let other = if player { if goader && count > 0 { count - 1 } else { count } } else { 0 };
    count as u128 + other as u128
}

}
