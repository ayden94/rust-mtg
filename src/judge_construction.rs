use vstd::prelude::*;

verus! {

// Check the mathematical total, not a wrapping machine sum. None as a
// maximum means unbounded; None as a result means the sum cannot be stored.
pub fn count_with_limit(current: u64, additional: u64, maximum: Option<u64>)
    -> (result: Option<(u64, bool)>)
    ensures
        result.is_some() <==> current as int + additional as int <= u64::MAX as int,
        match result {
            Some((total, allowed)) => {
                &&& total as int == current as int + additional as int
                &&& allowed == match maximum {
                    Some(limit) => current as int + additional as int <= limit as int,
                    None => true,
                }
            },
            None => true,
        },
{
    if additional > u64::MAX - current {
        return None;
    }
    let total = current + additional;
    let allowed = match maximum {
        Some(limit) => total <= limit,
        None => true,
    };
    Some((total, allowed))
}

}
