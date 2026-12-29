use vstd::prelude::*;

verus! {

// Little-endian base 2^32, including noncanonical encodings with high zeroes.
pub type Amount = Vec<u32>;
pub type Pool = [Amount; 6];
pub open spec fn value(s: Seq<u32>) -> nat {
    crate::numbers::magnitude(s) as nat
}

// A negative final carry is a borrow out of the most significant column.
fn combine(a: &Amount, b: &Amount, subtract: bool) -> (result: Option<Amount>)
    ensures match result {
        Some(r) => value(r@) == value(a@) + (if subtract { -(value(b@) as int) } else { value(b@) as int }),
        None => subtract && value(a@) < value(b@),
    },
{
    crate::numbers::unsigned(a.as_slice(), b.as_slice(), subtract)
}

pub fn add(a: &Amount, b: &Amount) -> (r: Amount)
    ensures value(r@) == value(a@) + value(b@),
{
    combine(a, b, false).unwrap()
}

pub fn within(a: &Amount, b: &Amount) -> (ok: bool)
    ensures ok == (value(a@) <= value(b@)),
{
    combine(b, a, true).is_some()
}

fn equal(a: &Amount, b: &Amount) -> (ok: bool)
    ensures ok == (value(a@) == value(b@)),
{
    within(a, b) && within(b, a)
}

pub open spec fn total(p: Pool) -> nat {
    value(p[0]@) + value(p[1]@) + value(p[2]@)
        + value(p[3]@) + value(p[4]@) + value(p[5]@)
}

fn sum(p: &Pool) -> (r: Amount)
    ensures value(r@) == total(*p),
{
    let left = add(&add(&p[0], &p[1]), &p[2]);
    let right = add(&add(&p[3], &p[4]), &p[5]);
    add(&left, &right)
}

fn pay_lane(required: &Amount, available: &Amount, payment: &Amount) -> (r: Option<Amount>)
    ensures match r {
        Some(v) => value(required@) <= value(payment@)
            && value(v@) + value(payment@) == value(available@),
        None => value(required@) > value(payment@) || value(payment@) > value(available@),
    },
{
    if !within(required, payment) { return None; }
    combine(available, payment, true)
}

pub struct Cost {
    pub required: Pool,
    pub generic: Amount,
}

pub open spec fn accepts(cost: Cost, available: Pool, payment: Pool) -> bool {
    &&& total(payment) == total(cost.required) + value(cost.generic@)
    &&& forall|i: int| 0 <= i < 6 ==>
        value(cost.required[i]@) <= value(#[trigger] payment[i]@) <= value(available[i]@)
}

pub fn pay(cost: &Cost, available: &Pool, payment: &Pool) -> (remaining: Option<Pool>)
    ensures
        remaining.is_some() == accepts(*cost, *available, *payment),
        remaining matches Some(p) ==> {
            &&& total(p) + total(*payment) == total(*available)
            &&& forall|i: int| 0 <= i < 6 ==>
                value(#[trigger] p[i]@) + value(payment[i]@) == value(available[i]@)
        },
{
    let required = &cost.required;
    if !equal(&sum(payment), &add(&sum(required), &cost.generic)) { return None; }
    let p = [
        pay_lane(&required[0], &available[0], &payment[0])?,
        pay_lane(&required[1], &available[1], &payment[1])?,
        pay_lane(&required[2], &available[2], &payment[2])?,
        pay_lane(&required[3], &available[3], &payment[3])?,
        pay_lane(&required[4], &available[4], &payment[4])?,
        pay_lane(&required[5], &available[5], &payment[5])?,
    ];
    assert forall|i: int| 0 <= i < 6 implies
        value(required[i]@) <= value(payment[i]@)
        && value(#[trigger] p[i]@) + value(payment[i]@) == value(available[i]@)
    by {
        assert(i == 0 || i == 1 || i == 2 || i == 3 || i == 4 || i == 5);
    }
    Some(p)
}

pub struct Casting {
    pub normal: Option<Cost>,
    pub alternatives: Vec<(Amount, Cost)>,
    pub optional: Vec<(Amount, Cost)>,
    pub required: Vec<Cost>,
    pub increases: Vec<Cost>,
    pub reduction: Amount,
    pub floor: Amount,
    pub alternative: Option<Amount>,
    pub additional: Vec<(Amount, ())>,
}

spec fn ordered<T>(entries: Seq<(Amount, T)>, n: int) -> bool {
    forall|i: int, j: int| 0 <= i < j < n ==>
        value(#[trigger] entries[i].0@) < value(#[trigger] entries[j].0@)
}

// The adapter supplies entries in ID order. Check it here, so even malformed
// inputs cannot introduce duplicate IDs or ambiguous lookup results.
fn unique<T>(entries: &[(Amount, T)]) -> (ok: bool)
    ensures ok ==> ordered(entries@, entries.len() as int),
{
    let mut j = 1usize;
    while j < entries.len()
        invariant 1 <= j, ordered(entries@, j as int),
        decreases entries.len() - j,
    {
        if within(&entries[j].0, &entries[j - 1].0) { return false; }
        assert forall|i: int, k: int| 0 <= i < k < j + 1 implies
            value(#[trigger] entries@[i].0@) < value(#[trigger] entries@[k].0@)
        by {
            if k == j && i < j - 1 {
                assert(value(entries@[i].0@) < value(entries@[j - 1].0@));
            }
        }
        j += 1;
    }
    true
}

spec fn offered(options: Seq<(Amount, Cost)>, id: Amount) -> bool {
    exists|i: int| 0 <= i < options.len() && value(#[trigger] options[i].0@) == value(id@)
}

spec fn selected(options: Seq<(Amount, Cost)>, id: Amount) -> Cost {
    let i = choose|i: int| 0 <= i < options.len() && value(#[trigger] options[i].0@) == value(id@);
    options[i].1
}

fn find<'a>(options: &'a [(Amount, Cost)], id: &Amount) -> (r: Option<&'a Cost>)
    requires ordered(options@, options.len() as int),
    ensures r matches Some(c) ==> offered(options@, *id) && *c == selected(options@, *id),
{
    let mut i = 0usize;
    while i < options.len()
        invariant ordered(options@, options.len() as int),
        decreases options.len() - i,
    {
        if equal(&options[i].0, id) {
            proof {
                assert(offered(options@, *id));
                let j = choose|j: int| 0 <= j < options.len()
                    && value(#[trigger] options@[j].0@) == value(id@);
                assert(i == j);
            }
            return Some(&options[i].1);
        }
        i += 1;
    }
    None
}

// Lane six is the generic component, not colorless mana.
spec fn lane(c: Cost, i: int) -> nat {
    if i == 6 { value(c.generic@) } else { value(c.required[i]@) }
}

fn plus(a: &Cost, b: &Cost) -> (c: Cost)
    ensures forall|i: int| 0 <= i <= 6 ==> #[trigger] lane(c, i) == lane(*a, i) + lane(*b, i),
{
    let x = &a.required;
    let y = &b.required;
    let c = Cost {
        generic: add(&a.generic, &b.generic),
        required: [
            add(&x[0], &y[0]), add(&x[1], &y[1]), add(&x[2], &y[2]),
            add(&x[3], &y[3]), add(&x[4], &y[4]), add(&x[5], &y[5]),
        ],
    };
    assert forall|i: int| 0 <= i <= 6 implies #[trigger] lane(c, i) == lane(*a, i) + lane(*b, i)
    by {
        assert(i == 0 || i == 1 || i == 2 || i == 3 || i == 4 || i == 5 || i == 6);
    }
    c
}

spec fn subtotal(costs: Seq<Cost>, n: nat, i: int) -> nat
    decreases n,
{
    if n == 0 { 0 } else { subtotal(costs, (n - 1) as nat, i) + lane(costs[n - 1], i) }
}

fn accumulate(base: Cost, costs: &[Cost]) -> (r: Cost)
    ensures forall|i: int| 0 <= i <= 6 ==> #[trigger] lane(r, i)
        == lane(base, i) + subtotal(costs@, costs@.len(), i),
{
    let mut c = base;
    let mut n = 0usize;
    while n < costs.len()
        invariant
            n <= costs.len(),
            forall|i: int| 0 <= i <= 6 ==> #[trigger] lane(c, i)
                == lane(base, i) + subtotal(costs@, n as nat, i),
        decreases costs.len() - n,
    {
        c = plus(&c, &costs[n]);
        n += 1;
    }
    c
}

spec fn extras(p: Casting, n: nat, i: int) -> nat
    decreases n,
{
    if n == 0 { 0 } else {
        extras(p, (n - 1) as nat, i) + lane(selected(p.optional@, p.additional@[n - 1].0), i)
    }
}

spec fn available_extras(p: Casting, n: int) -> bool {
    forall|j: int| 0 <= j < n ==> offered(p.optional@, #[trigger] p.additional@[j].0)
}

fn optional_costs(p: &Casting, base: Cost) -> (result: Option<Cost>)
    requires ordered(p.optional@, p.optional.len() as int),
    ensures result matches Some(c) ==> {
        &&& available_extras(*p, p.additional.len() as int)
        &&& forall|i: int| 0 <= i <= 6 ==> #[trigger] lane(c, i)
            == lane(base, i) + extras(*p, p.additional@.len(), i)
    },
{
    let mut c = base;
    let mut n = 0usize;
    while n < p.additional.len()
        invariant
            ordered(p.optional@, p.optional.len() as int),
            n <= p.additional.len(),
            available_extras(*p, n as int),
            forall|i: int| 0 <= i <= 6 ==> #[trigger] lane(c, i)
                == lane(base, i) + extras(*p, n as nat, i),
        decreases p.additional.len() - n,
    {
        let extra = find(&p.optional, &p.additional[n].0)?;
        c = plus(&c, extra);
        n += 1;
    }
    Some(c)
}

spec fn raw(p: Casting, i: int) -> nat {
    let base = match p.alternative {
        None => p.normal.unwrap(),
        Some(id) => selected(p.alternatives@, id),
    };
    lane(base, i) + subtotal(p.required@, p.required@.len(), i)
        + extras(p, p.additional@.len(), i) + subtotal(p.increases@, p.increases@.len(), i)
}

pub open spec fn difference(a: nat, b: nat) -> nat {
    if a >= b { (a - b) as nat } else { 0 }
}

spec fn adjusted(generic: nat, reduction: nat, floor: nat, required: nat) -> nat {
    let reduced = difference(generic, reduction);
    let minimum = difference(floor, required);
    if minimum > reduced { minimum } else { reduced }
}

pub fn reduce(a: &Amount, b: &Amount) -> (r: Amount)
    ensures value(r@) == difference(value(a@), value(b@)),
{
    let Some(r) = combine(a, b, true) else { return Vec::new() };
    r
}

pub fn cap(a: &Amount, demand: &Amount) -> (r: Amount)
    ensures
        value(r@) == if value(a@) < value(demand@) { value(a@) } else { value(demand@) },
        value(r@) + difference(value(a@), value(demand@)) == value(a@),
{
    if within(a, demand) { a.clone() } else { demand.clone() }
}

pub closed spec fn locked(p: Casting, c: Cost) -> bool {
    &&& ordered(p.alternatives@, p.alternatives.len() as int)
    &&& ordered(p.optional@, p.optional.len() as int)
    &&& ordered(p.additional@, p.additional.len() as int)
    &&& match p.alternative {
        None => p.normal.is_some(),
        Some(id) => offered(p.alternatives@, id),
    }
    &&& available_extras(p, p.additional.len() as int)
    &&& forall|i: int| 0 <= i < 6 ==> #[trigger] lane(c, i) == raw(p, i)
    &&& value(c.generic@) == adjusted(raw(p, 6), value(p.reduction@), value(p.floor@), total(c.required))
    &&& total(c.required) + value(c.generic@) >= value(p.floor@)
}

pub fn lock(p: &Casting) -> (result: Option<Cost>)
    ensures result matches Some(c) ==> locked(*p, c),
{
    if !unique(&p.alternatives) || !unique(&p.optional) || !unique(&p.additional) {
        return None;
    }
    let base = match &p.alternative {
        Some(id) => find(&p.alternatives, id)?,
        None => p.normal.as_ref()?,
    };
    let zero = Cost {
        required: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
        generic: Vec::new(),
    };
    assert forall|i: int| 0 <= i <= 6 implies #[trigger] lane(zero, i) == 0 by {
        assert(i == 0 || i == 1 || i == 2 || i == 3 || i == 4 || i == 5 || i == 6);
    }
    let mandatory = accumulate(plus(base, &zero), &p.required);
    let chosen = optional_costs(p, mandatory)?;
    let cost = accumulate(chosen, &p.increases);
    assert forall|i: int| 0 <= i <= 6 implies #[trigger] lane(cost, i) == raw(*p, i) by {}
    let reduced = reduce(&cost.generic, &p.reduction);
    let minimum = reduce(&p.floor, &sum(&cost.required));
    let generic = if within(&minimum, &reduced) { reduced } else { minimum };
    let c = Cost { generic, required: cost.required };
    assert(lane(cost, 6) == raw(*p, 6));
    assert forall|i: int| 0 <= i < 6 implies #[trigger] lane(c, i) == raw(*p, i) by {
        assert(lane(cost, i) == raw(*p, i));
    }
    Some(c)
}

}
