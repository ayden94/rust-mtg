//! Checked accumulation of numeric answers to a singular mill reference.
use vstd::prelude::*;

verus! {
pub fn add_answer(total: u64, answer: u64) -> (result: Option<u64>)
    ensures
        result.is_some() <==> total as int + answer <= u64::MAX,
        result matches Some(sum) ==> sum as int == total as int + answer,
{
    total.checked_add(answer)
}
}
