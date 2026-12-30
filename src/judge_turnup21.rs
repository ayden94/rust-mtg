use vstd::prelude::*;

verus! {

// A morph payment cannot retire the very battlefield identity that must
// turn up. Check the locked sacrifice list before any library payments.
pub fn preserves_source(source: u64, sacrifices: &[u64]) -> (ok: bool)
    ensures
        ok <==> forall|i: int| 0 <= i < sacrifices.len() ==> sacrifices@[i] != source,
{
    let mut i = 0usize;
    while i < sacrifices.len()
        invariant
            i <= sacrifices.len(),
            forall|j: int| 0 <= j < i ==> sacrifices@[j] != source,
        decreases sacrifices.len() - i,
    {
        if sacrifices[i] == source {
            assert(sacrifices@[i as int] == source);
            return false;
        }
        i += 1;
    }
    true
}

// The second result excludes the original's defining ability even if a
// retained or fixed stat happens to equal the original's printed number.
pub fn copy_stat(original: i64, prior: i64, retain: bool, fixed: Option<i64>)
    -> (result: Option<(i64, bool)>)
    ensures
        result.is_none() <==> retain && fixed.is_some(),
        result matches Some(pair) ==> {
            &&& pair.1 == (retain || fixed.is_some())
            &&& retain ==> pair.0 == prior
            &&& fixed matches Some(n) ==> pair.0 == n
            &&& !retain && fixed.is_none() ==> pair.0 == original
        },
{
    match fixed {
        Some(_) if retain => None,
        Some(n) => Some((n, true)),
        None if retain => Some((prior, true)),
        None => Some((original, false)),
    }
}

}
