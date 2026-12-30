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

pub fn regeneration_options(shields: u64, repeatable: bool, forbidden: bool) -> (options: (bool, bool))
    ensures
        options.0 <==> repeatable && !forbidden,
        options.1 <==> shields > 0 && !forbidden,
        !options.0 && !options.1 <==> forbidden || (!repeatable && shields == 0),
{
    (!forbidden && repeatable, !forbidden && shields != 0)
}

pub fn remaining_shields(shields: u64, use_shield: bool) -> (remaining: Option<u64>)
    ensures
        remaining.is_none() <==> use_shield && shields == 0,
        remaining matches Some(n) ==> n as int + (if use_shield { 1int } else { 0int }) == shields as int,
{
    if use_shield { shields.checked_sub(1) } else { Some(shields) }
}

}
