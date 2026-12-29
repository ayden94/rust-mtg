use crate::life::{apply_delta, LifeState, Player};
use vstd::prelude::*;

verus! {

pub const BASE: i64 = 4294967296;

// Little-endian base 2^32. The high part may be negative while borrowing.
pub open spec fn extend(low: Seq<u32>, high: int) -> int
    decreases low.len(),
{
    if low.len() == 0 { high }
    else { low[0] as int + BASE as int * extend(low.drop_first(), high) }
}

pub open spec fn magnitude(words: Seq<u32>) -> int {
    extend(words, 0)
}

pub open spec fn canonical(words: Seq<u32>) -> bool {
    words.len() == 0 || words.last() != 0
}

proof fn push_high(low: Seq<u32>, digit: u32, high: int)
    ensures
        extend(low.push(digit), high) == extend(low, digit as int + BASE as int * high),
    decreases low.len(),
{
    if low.len() > 0 {
        push_high(low.drop_first(), digit, high);
        assert(low.push(digit).drop_first() =~= low.drop_first().push(digit));
    } else {
        assert(low.push(digit).drop_first().len() == 0);
        reveal_with_fuel(extend, 2);
    }
}

proof fn high_sign(low: Seq<u32>, high: int)
    ensures
        (extend(low, high) < 0) == (high < 0),
        high >= 0 ==> extend(low, high) >= high,
    decreases low.len(),
{
    if low.len() > 0 {
        high_sign(low.drop_first(), high);
    }
}

fn normalize(input: Vec<u32>) -> (out: Vec<u32>)
    ensures
        canonical(out@),
        magnitude(out@) == magnitude(input@),
{
    let mut words = input;
    while !words.is_empty()
        invariant magnitude(words@) == magnitude(input@),
        decreases words.len(),
    {
        let last = words[words.len() - 1];
        if last != 0 {
            return words;
        }
        let ghost prior = words@;
        words.pop();
        proof {
            assert(words@.push(0) =~= prior);
            push_high(words@, 0, 0);
        }
    }
    words
}

spec fn rest(words: Seq<u32>, i: int) -> int {
    if i >= words.len() { 0 } else { magnitude(words.skip(i)) }
}

fn digit_at(words: &[u32], i: usize) -> (digit: i64)
    ensures
        0 <= digit < BASE,
        rest(words@, i as int) == digit as int + BASE as int * rest(words@, i + 1),
{
    if i < words.len() {
        proof {
            assert(words@.skip(i as int).drop_first() =~= words@.skip(i + 1));
            assert(words@.skip(i as int)[0] == words@[i as int]);
            reveal_with_fuel(extend, 2);
        }
        words[i] as i64
    } else {
        0
    }
}

pub open spec fn combine(a: int, b: int, subtract: bool) -> int {
    if subtract { a - b } else { a + b }
}

// A final borrow means that the difference is negative, not that it wrapped.
pub fn unsigned(a: &[u32], b: &[u32], subtract: bool) -> (result: Option<Vec<u32>>)
    ensures
        magnitude(a@) >= 0, magnitude(b@) >= 0,
        match result {
            Some(out) => canonical(out@)
                && magnitude(out@) == combine(magnitude(a@), magnitude(b@), subtract)
                && magnitude(out@) >= 0,
            None => combine(magnitude(a@), magnitude(b@), subtract) < 0,
        },
{
    let mut out = Vec::new();
    let mut carry = 0i64;
    let mut i = 0usize;
    let n = if a.len() > b.len() { a.len() } else { b.len() };
    proof {
        high_sign(a@, 0);
        high_sign(b@, 0);
        assert(a@.skip(0) =~= a@);
        assert(b@.skip(0) =~= b@);
    }
    while i < n
        invariant
            i <= n,
            n >= a.len(), n >= b.len(),
            if subtract { -1 <= carry <= 0 } else { 0 <= carry <= 1 },
            extend(out@, combine(rest(a@, i as int), rest(b@, i as int), subtract) + carry)
                == combine(magnitude(a@), magnitude(b@), subtract),
        decreases n - i,
    {
        let x = digit_at(a, i);
        let y = digit_at(b, i);
        let sum = (if subtract { x - y } else { x + y }) + carry;
        carry = if sum < 0 { -1 } else if sum >= BASE { 1 } else { 0 };
        let digit = (sum - carry * BASE) as u32;
        proof {
            push_high(out@, digit, combine(rest(a@, i + 1), rest(b@, i + 1), subtract) + carry);
        }
        out.push(digit);
        i += 1;
    }
    proof { high_sign(out@, carry as int); }
    if carry < 0 {
        return None;
    }
    if carry > 0 {
        proof { push_high(out@, 1, 0); }
        out.push(1);
    }
    Some(normalize(out))
}

fn significant_len(words: &[u32]) -> (n: usize)
    ensures n <= words.len(), rest(words@, n as int) == 0,
{
    let mut n = words.len();
    while n > 0
        invariant n <= words.len(), rest(words@, n as int) == 0,
        decreases n,
    {
        if digit_at(words, n - 1) != 0 {
            break;
        }
        n -= 1;
    }
    n
}

proof fn distribute_digit(x: int, y: int, tail: int)
    ensures x * (y + BASE as int * tail) == x * y + BASE as int * (x * tail),
{
    assert(x * (y + 4294967296 * tail) == x * y + 4294967296 * (x * tail))
        by(nonlinear_arith);
}

// Emit the low limb of x*b + pending. The quotient overwrites pending one
// slot behind the read cursor, so every row reuses the same scratch space.
fn product_row(x: u32, b: &[u32], pending: &mut Vec<u32>) -> (low: u32)
    requires
        0 < old(pending).len() <= b.len(),
        rest(b@, old(pending).len() as int) == 0,
    ensures
        final(pending).len() == old(pending).len(),
        low as int + BASE as int * magnitude(final(pending)@)
            == x as int * magnitude(b@) + magnitude(old(pending)@),
{
    let n = pending.len();
    let mut low = 0u32;
    let mut carry = 0u64;
    let mut i = 0usize;
    proof {
        assert(b@.skip(0) =~= b@);
        assert(pending@.skip(0) =~= pending@);
    }
    while i < n
        invariant
            i <= n, n == pending.len(), n == old(pending).len(),
            n <= b.len(), rest(b@, n as int) == 0,
            carry < BASE,
            ({
                let high = x as int * rest(b@, i as int) + rest(pending@, i as int) + carry;
                (if i == 0 { high } else {
                    low as int + BASE as int * extend(pending@.take(i - 1), high)
                }) == x as int * magnitude(b@) + magnitude(old(pending)@)
            }),
        decreases n - i,
    {
        let y = digit_at(b, i) as u64;
        let addend = digit_at(pending.as_slice(), i) as u64;
        proof {
            assert(0 <= x as int * y as int <= 4294967295 * 4294967295)
                by(nonlinear_arith) requires x <= 4294967295, y <= 4294967295;
            distribute_digit(x as int, y as int, rest(b@, i + 1));
        }
        let sum = x as u64 * y + addend + carry;
        carry = sum / BASE as u64;
        let digit = (sum % BASE as u64) as u32;
        proof {
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod(sum as int, 4294967296);
            vstd::arithmetic::div_mod::lemma_mod_bound(sum as int, 4294967296);
            assert(sum as int == digit as int + 4294967296 * carry);
            assert(carry < BASE);
        }
        if i == 0 {
            low = digit;
        } else {
            let ghost before = pending@;
            proof {
                push_high(before.take(i - 1), digit,
                    x as int * rest(b@, i + 1) + rest(before, i + 1) + carry);
            }
            pending.set(i - 1, digit);
            proof {
                assert(pending@.take(i as int) =~= before.take(i - 1).push(digit));
                assert(pending@.skip(i + 1) =~= before.skip(i + 1));
            }
        }
        i += 1;
    }
    let ghost prefix = pending@.take(n - 1);
    pending.set(n - 1, carry as u32);
    proof {
        assert(pending@ =~= prefix.push(carry as u32));
        push_high(prefix, carry as u32, 0);
    }
    low
}

proof fn append_high(low: Seq<u32>, high: Seq<u32>)
    ensures magnitude(low + high) == extend(low, magnitude(high)),
    decreases low.len(),
{
    if low.len() == 0 {
        assert(low + high =~= high);
    } else {
        append_high(low.drop_first(), high);
        assert((low + high).drop_first() =~= low.drop_first() + high);
    }
}

pub fn multiply(a: &[u32], b: &[u32]) -> (result: Vec<u32>)
    ensures
        canonical(result@),
        magnitude(result@) == magnitude(a@) * magnitude(b@),
{
    let mut out = Vec::new();
    proof {
        assert(a@.skip(0) =~= a@);
        assert(b@.skip(0) =~= b@);
        vstd::arithmetic::mul::lemma_mul_basics(magnitude(a@));
        vstd::arithmetic::mul::lemma_mul_basics(magnitude(b@));
    }
    if a.is_empty() || b.is_empty() {
        return out;
    }
    let m = significant_len(a);
    if m == 0 {
        return out;
    }
    let n = significant_len(b);
    if n == 0 {
        return out;
    }
    let mut pending = Vec::with_capacity(n);
    while pending.len() < n
        invariant pending.len() <= n, magnitude(pending@) == 0,
        decreases n - pending.len(),
    {
        proof { push_high(pending@, 0, 0); }
        pending.push(0);
    }
    let mut i = 0usize;
    proof {
        assert(rest(a@, 0) == magnitude(a@));
        vstd::arithmetic::mul::lemma_mul_is_commutative(magnitude(a@), magnitude(b@));
    }
    while i < m
        invariant
            i <= m, m <= a.len(), rest(a@, m as int) == 0,
            0 < n <= b.len(), pending.len() == n, rest(b@, n as int) == 0,
            extend(out@, magnitude(b@) * rest(a@, i as int) + magnitude(pending@))
                == magnitude(a@) * magnitude(b@),
        decreases m - i,
    {
        let x = digit_at(a, i) as u32;
        let low = product_row(x, b, &mut pending);
        proof {
            distribute_digit(magnitude(b@), x as int, rest(a@, i + 1));
            vstd::arithmetic::mul::lemma_mul_is_commutative(magnitude(b@), x as int);
            push_high(out@, low, magnitude(b@) * rest(a@, i + 1) + magnitude(pending@));
        }
        out.push(low);
        i += 1;
    }
    proof {
        vstd::arithmetic::mul::lemma_mul_basics(magnitude(b@));
        append_high(out@, pending@);
        assert(magnitude(out@ + pending@) == magnitude(a@) * magnitude(b@));
    }
    out.append(&mut pending);
    normalize(out)
}

pub struct Signed {
    pub negative: bool,
    pub words: Vec<u32>,
}

impl Signed {
    pub open spec fn value(&self) -> int {
        if self.negative { -magnitude(self.words@) } else { magnitude(self.words@) }
    }

    pub open spec fn normalized(&self) -> bool {
        canonical(self.words@) && (self.words.len() == 0 ==> !self.negative)
    }

    pub fn calculate(&self, rhs: &Self, subtract: bool) -> (out: Self)
        ensures
            out.normalized(),
            out.value() == combine(self.value(), rhs.value(), subtract),
    {
        let difference = self.negative != (rhs.negative != subtract);
        proof {
            high_sign(self.words@, 0);
            high_sign(rhs.words@, 0);
        }
        let (words, negative) = match unsigned(self.words.as_slice(), rhs.words.as_slice(), difference) {
            Some(words) => (words, self.negative),
            None => (unsigned(rhs.words.as_slice(), self.words.as_slice(), true).unwrap(), !self.negative),
        };
        Signed { negative: negative && !words.is_empty(), words }
    }
}

pub fn successor(words: &[u32]) -> (out: Vec<u32>)
    ensures
        canonical(out@),
        magnitude(out@) == magnitude(words@) + 1,
        magnitude(out@) > 0,
{
    let one = [1u32];
    proof {
        high_sign(words@, 0);
        assert(one@.drop_first().len() == 0);
        reveal_with_fuel(extend, 2);
        assert(magnitude(one@) == 1);
    }
    unsigned(words, one.as_slice(), false).unwrap()
}

proof fn suffix_bound(words: Seq<u32>, i: int)
    requires 0 <= i <= words.len(),
    ensures rest(words, i) <= magnitude(words),
    decreases i,
{
    if i == 0 {
        assert(words.skip(0) =~= words);
    } else {
        suffix_bound(words.drop_first(), i - 1);
        high_sign(words.drop_first(), 0);
        assert(words.drop_first().skip(i - 1) =~= words.skip(i));
    }
}

pub open spec fn fits(value: int) -> bool {
    i64::MIN <= value <= i64::MAX
}

impl Signed {
    fn narrow(&self) -> (out: Option<i64>)
        ensures
            match out {
                Some(small) => small as int == self.value(),
                None => !fits(self.value()),
            },
    {
        let mut i = self.words.len();
        let mut acc = 0i128;
        while i > 0
            invariant
                i <= self.words.len(),
                acc == rest(self.words@, i as int),
                0 <= acc <= -(i64::MIN as int),
                fits(if self.negative { -acc } else { acc as int }),
            decreases i,
        {
            i -= 1;
            assert(0 <= acc * (BASE as int) <= i128::MAX - BASE as int);
            acc = acc * BASE as i128 + digit_at(self.words.as_slice(), i) as i128;
            let signed = if self.negative { -acc } else { acc };
            if signed < i64::MIN as i128 || signed > i64::MAX as i128 {
                proof { suffix_bound(self.words@, i as int); }
                return None;
            }
        }
        proof { assert(self.words@.skip(0) =~= self.words@); }
        Some((if self.negative { -acc } else { acc }) as i64)
    }
}

pub enum LifeResult {
    Checked(LifeState),
    Exact(Signed, Signed),
}

impl LifeResult {
    pub open spec fn life(&self, player: Player) -> int {
        match self {
            Self::Checked(s) => match player { Player::One => s.p1 as int, Player::Two => s.p2 as int },
            Self::Exact(a, b) => match player { Player::One => a.value(), Player::Two => b.value() },
        }
    }
}

pub fn apply_effect(p1: Signed, p2: Signed, target: Player, lose: bool, amount: Vec<u32>)
    -> (out: LifeResult)
    ensures
        ({
            let delta = if lose { -magnitude(amount@) } else { magnitude(amount@) };
            let before = match target { Player::One => p1.value(), Player::Two => p2.value() };
            &&& out.life(target) == before + delta
            &&& match target {
                Player::One => out.life(Player::Two) == p2.value(),
                Player::Two => out.life(Player::One) == p1.value(),
            }
            &&& (out is Checked) == (fits(p1.value()) && fits(p2.value())
                && fits(delta) && fits(before + delta))
        }),
{
    let delta = Signed { negative: lose, words: amount };
    if let (Some(a), Some(b), Some(d)) = (p1.narrow(), p2.narrow(), delta.narrow()) {
        if let Some(after) = apply_delta(LifeState { p1: a, p2: b }, target, d) {
            return LifeResult::Checked(after);
        }
    }
    let natural = Signed { negative: false, words: delta.words };
    match target {
        Player::One => LifeResult::Exact(p1.calculate(&natural, lose), p2),
        Player::Two => LifeResult::Exact(p1, p2.calculate(&natural, lose)),
    }
}

}
