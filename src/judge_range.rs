use vstd::prelude::*;

verus! {

pub open spec fn clockwise(n: int, a: int, b: int) -> int {
    if a <= b { b - a } else { n - a + b }
}

// Walk clockwise in each direction. In the wrap case b < a, so the
// intermediate sum cannot exceed the circumference.
fn walk(n: usize, a: usize, b: usize) -> (d: usize)
    requires a < n, b < n,
    ensures d == clockwise(n as int, a as int, b as int), d < n,
{
    if a <= b { b - a } else { (n - a) + b }
}

fn distance(n: usize, a: usize, b: usize) -> (d: usize)
    requires a < n, b < n,
    ensures
        d <= clockwise(n as int, a as int, b as int),
        d <= clockwise(n as int, b as int, a as int),
        d == clockwise(n as int, a as int, b as int)
            || d == clockwise(n as int, b as int, a as int),
        2 * (d as int) <= n as int,
        d == 0 <==> a == b,
{
    let gap = walk(n, a, b);
    let wrap = walk(n, b, a);
    if gap <= wrap { gap } else { wrap }
}

pub fn within(n: usize, a: usize, b: usize, radius: usize) -> (reaches: bool)
    ensures
        reaches <==> a < n && b < n && (
            clockwise(n as int, a as int, b as int) <= radius
                || clockwise(n as int, b as int, a as int) <= radius),
        a < n && a == b ==> reaches,
        a < n && b < n && n as int <= 2 * (radius as int) ==> reaches,
{
    a < n && b < n && distance(n, a, b) <= radius
}

}
