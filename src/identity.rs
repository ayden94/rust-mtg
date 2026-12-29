use vstd::prelude::*;

verus! {

pub fn advance_cursor(cursor: u64) -> (next: Option<u64>)
    ensures
        match next {
            Some(value) => value as int == cursor as int + 1,
            None => cursor == u64::MAX,
        },
{
    if cursor == u64::MAX {
        None
    } else {
        Some(cursor + 1)
    }
}

}
