use vstd::prelude::*;

verus! {
/// A payment cannot consume a partial library; the remainder is exact.
pub fn library_remainder(size: usize, required: u16) -> (result: Option<usize>)
    ensures
        result.is_some() <==> required <= size,
        result.is_some() ==> result.unwrap() + required == size,
{
    let n = required as usize;
    if n > size { None } else { Some(size - n) }
}

pub fn eligible_pair(source: u64, other: u64, controller: u8, left: Option<u8>,
    right: Option<u8>, creatures: bool, free: bool) -> (eligible: bool)
    ensures eligible <==> source != other && left == Some(controller)
        && right == Some(controller) && creatures && free,
{
    source != other && creatures && free &&
        matches!(left, Some(x) if x == controller) &&
        matches!(right, Some(x) if x == controller)
}

pub open spec fn surplus(pool: Seq<u64>, need: Seq<u64>, n: nat) -> int
    decreases n,
{
    if n == 0 { 0 } else {
        surplus(pool, need, (n-1) as nat) + pool[n-1] - need[n-1]
    }
}

/// Reserve the specific symbols first. Six maximal pools need more than
/// 64 bits, but fewer than 128, when testing the remaining generic cost.
pub fn can_pay(pool: &[u64;6], need: &[u64;6], generic: u64) -> (ok:bool)
    ensures ok <==> (forall|j:int| 0 <= j < 6 ==> pool@[j] >= need@[j])
        && surplus(pool@,need@,6) >= generic,
{
    let mut i:usize=0;
    let mut remaining:u128=0;
    while i<6
        invariant
            i<=6, remaining==surplus(pool@,need@,i as nat),
            remaining <= i * u64::MAX,
            forall|j:int| 0 <= j < i ==> pool@[j] >= need@[j],
        decreases 6-i,
    {
        if pool[i]<need[i] {return false;}
        remaining+=(pool[i]-need[i]) as u128;
        assert(surplus(pool@,need@,(i+1) as nat) == surplus(pool@,need@,i as nat)+pool@[i as int]-need@[i as int]);
        i+=1;
    }
    remaining>=generic as u128
}
}
