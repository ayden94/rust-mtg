use vstd::prelude::*;

verus! {

// Same base-2^32 representation as life totals, mana and token allocation.
pub type Id = Vec<u32>;

pub open spec fn number(s: Seq<u32>) -> nat {
    crate::numbers::magnitude(s) as nat
}

fn successor(id: &Id) -> (next: Id)
    ensures number(next@) == number(id@) + 1,
{
    crate::numbers::successor(id.as_slice())
}

fn same_id(a: &Id, b: &Id) -> (same: bool)
    ensures same == (a@ == b@),
{
    if a.len() != b.len() { return false; }
    let mut i = 0;
    while i < a.len()
        invariant
            i <= a.len() == b.len(),
            forall |j: int| 0 <= j < i ==> a@[j] == b@[j],
        decreases a.len() - i,
    {
        if a[i] != b[i] { return false; }
        i += 1;
    }
    assert(a@ =~= b@);
    true
}

#[derive(Clone, Copy)]
pub enum Place {
    Library(bool), Hand(bool), Graveyard(bool), Battlefield, Stack, Exile, Command,
}

impl Place {
    pub open spec fn legal(self, owner: bool, controller: Option<bool>) -> bool {
        match self {
            Place::Library(p) | Place::Hand(p) | Place::Graveyard(p) =>
                p == owner && controller.is_none(),
            Place::Battlefield | Place::Stack => controller.is_some(),
            _ => controller.is_none(),
        }
    }

    fn accepts(self, owner: bool, controller: Option<bool>) -> (ok: bool)
        ensures ok == self.legal(owner, controller),
    {
        match self {
            Place::Library(p) | Place::Hand(p) | Place::Graveyard(p) =>
                p == owner && controller.is_none(),
            Place::Battlefield | Place::Stack => controller.is_some(),
            _ => controller.is_none(),
        }
    }

    fn same(self, other: Place) -> (equal: bool)
        ensures equal == (self == other),
    {
        match (self, other) {
            (Place::Library(p), Place::Library(q)) | (Place::Hand(p), Place::Hand(q))
            | (Place::Graveyard(p), Place::Graveyard(q)) => p == q,
            (Place::Battlefield, Place::Battlefield) | (Place::Stack, Place::Stack)
            | (Place::Exile, Place::Exile) | (Place::Command, Place::Command) => true,
            _ => false,
        }
    }
}

pub struct Card<C> {
    pub id: Id,
    pub owner: bool,
    pub payload: C,
}

pub struct Object<C, K> {
    pub id: Id,
    pub card: Card<C>,
    pub zone: Place,
    pub controller: Option<bool>,
    pub counters: Vec<K>,
}

pub struct Board<C, K> {
    pub cursor: Id,
    pub objects: Vec<Object<C, K>>,
}

pub enum Error { Missing, Illegal, BadOrder }

pub struct Move {
    pub source: Id,
    pub destination: Place,
    pub bottom: bool,
    pub controller: Option<bool>,
}

pub struct Moved {
    pub old_id: Id,
    pub new_id: Id,
    pub card_id: Id,
    pub from: Place,
    pub to: Place,
}

pub open spec fn cards<C, K>(s: Seq<Object<C, K>>) -> vstd::multiset::Multiset<Card<C>> {
    s.map_values(|o: Object<C, K>| o.card).to_multiset()
}

// Payload validity is parameterized: the proof works for any invariant on
// physical cards and any counter invariant admitting an empty counter list.
pub open spec fn well_formed<C, K>(s: Seq<Object<C, K>>, cursor: nat,
    valid_card: spec_fn(Card<C>) -> bool, valid_counters: spec_fn(Seq<K>) -> bool) -> bool {
    &&& forall |i: int| 0 <= i < s.len() ==> {
        let o = #[trigger] s[i];
        &&& number(o.id@) < cursor
        &&& o.zone.legal(o.card.owner, o.controller)
        &&& valid_card(o.card)
        &&& valid_counters(o.counters@)
    }
    &&& forall |i: int, j: int| 0 <= i < j < s.len() ==>
        (#[trigger] s[i]).id@ != (#[trigger] s[j]).id@ && s[i].card.id@ != s[j].card.id@
}

fn locate<C, K>(objects: &[Object<C, K>], id: &Id) -> (result: Option<usize>)
    ensures match result {
        Some(i) => i < objects.len() && objects@[i as int].id@ == id@
            && forall |j: int| 0 <= j < i ==> (#[trigger] objects@[j]).id@ != id@,
        None => forall |j: int| 0 <= j < objects.len() ==> (#[trigger] objects@[j]).id@ != id@,
    },
{
    let mut i = 0;
    while i < objects.len()
        invariant
            i <= objects.len(),
            forall |j: int| 0 <= j < i ==> (#[trigger] objects@[j]).id@ != id@,
        decreases objects.len() - i,
    {
        if same_id(&objects[i].id, id) { return Some(i); }
        i += 1;
    }
    None
}

pub proof fn extract_perm<A>(s: Seq<A>, i: int)
    requires 0 <= i < s.len(),
    ensures s.to_multiset() == s.remove(i).to_multiset().insert(s[i]),
{
    let r = s.remove(i);
    assert(s =~= r.insert(i, s[i]));
    vstd::seq_lib::to_multiset_insert(r, i, s[i]);
}

pub proof fn place_perm<A>(s: Seq<A>, i: int, x: A)
    requires 0 <= i <= s.len(),
    ensures
        s.insert(i, x).to_multiset() == s.to_multiset().insert(x),
        s.insert(i, x).to_multiset() == (seq![x] + s).to_multiset(),
{
    assert(seq![x] + s =~= s.insert(0, x));
    vstd::seq_lib::to_multiset_insert(s, 0, x);
    vstd::seq_lib::to_multiset_insert(s, i, x);
}

proof fn insert_map<A, B>(s: Seq<A>, i: int, x: A, f: spec_fn(A) -> B)
    requires 0 <= i <= s.len(),
    ensures s.insert(i, x).map_values(f).to_multiset() == s.map_values(f).to_multiset().insert(f(x)),
{
    assert(s.insert(i, x).map_values(f) =~= s.map_values(f).insert(i, f(x)));
    place_perm(s.map_values(f), i, f(x));
}

pub open spec fn preserves<C, K>(before: Board<C, K>, after: Board<C, K>) -> bool {
    &&& cards(before.objects@) == cards(after.objects@)
    &&& forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
        vk(Seq::empty()) && well_formed(before.objects@, number(before.cursor@), vc, vk)
        ==> #[trigger] well_formed(after.objects@, number(after.cursor@), vc, vk)
}

proof fn relocation<C, K>(before: Board<C, K>, after: Board<C, K>, i: int, j: int,
    moved: Object<C, K>)
    requires
        0 <= i < before.objects.len(), 0 <= j < before.objects.len(),
        moved.card == before.objects@[i].card,
        moved.id@ == before.cursor@, moved.counters@ == Seq::<K>::empty(),
        moved.zone.legal(moved.card.owner, moved.controller),
        number(after.cursor@) == number(before.cursor@) + 1,
        after.objects@ == before.objects@.remove(i).insert(j, moved),
    ensures
        preserves(before, after),
        forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
            #[trigger] well_formed(before.objects@, number(before.cursor@), vc, vk)
            ==> forall |k: int| 0 <= k < after.objects.len()
                ==> (#[trigger] after.objects@[k]).id@ != before.objects@[i].id@,
{
    let a = before.objects@;
    let b = after.objects@;
    let r = a.remove(i);
    assert(a =~= r.insert(i, a[i]));
    let f = |o: Object<C, K>| o.card;
    insert_map(r, i, a[i], f);
    insert_map(r, j, moved, f);
    let origin = |k: int| {
        let p = if k < j { k } else { k - 1 };
        if p < i { p } else { p + 1 }
    };
    assert forall |k: int| 0 <= k < b.len() && k != j implies
        0 <= origin(k) < a.len() && origin(k) != i && #[trigger] b[k] == a[origin(k)] by {};
    assert forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
        #[trigger] well_formed(a, number(before.cursor@), vc, vk) implies
        (forall |k: int| 0 <= k < b.len() ==> (#[trigger] b[k]).id@ != a[i].id@)
        && (vk(Seq::empty()) ==> well_formed(b, number(after.cursor@), vc, vk)) by {
        assert(a[i].id@ != before.cursor@);
        assert forall |k: int| 0 <= k < b.len() implies (#[trigger] b[k]).id@ != a[i].id@ by {
            if k != j { assert(b[k] == a[origin(k)]); }
        }
        if vk(Seq::empty()) {
            assert forall |k: int| 0 <= k < b.len() implies {
                let o = #[trigger] b[k];
                &&& number(o.id@) < number(after.cursor@)
                &&& o.zone.legal(o.card.owner, o.controller)
                &&& vc(o.card)
                &&& vk(o.counters@)
            } by {
                if k != j { assert(b[k] == a[origin(k)]); }
            }
            assert forall |k: int, l: int| 0 <= k < l < b.len() implies
                (#[trigger] b[k]).id@ != (#[trigger] b[l]).id@ && b[k].card.id@ != b[l].card.id@ by {
                if k != j { assert(b[k] == a[origin(k)]); }
                if l != j { assert(b[l] == a[origin(l)]); }
                if k != j && l != j { assert(origin(k) < origin(l)); }
            }
        }
    }
}

pub open spec fn allowed<C, K>(a: Move, o: Object<C, K>) -> bool {
    &&& a.destination != o.zone
    &&& a.destination.legal(o.card.owner, a.controller)
    &&& !a.bottom || a.destination is Library
}

pub open spec fn moved_spec<C, K>(b: Board<C, K>, a: Move, d: Board<C, K>, e: Moved) -> bool {
    let j = if a.bottom { b.objects.len() - 1 } else { 0int };
    let m = d.objects@[j];
    &&& preserves(b, d)
    &&& number(d.cursor@) == number(b.cursor@) + 1
    &&& d.objects.len() == b.objects.len()
    &&& e.new_id@ == b.cursor@ && m.id@ == b.cursor@
    &&& e.old_id@ == a.source@
    &&& e.card_id@ == m.card.id@
    &&& e.to == m.zone && m.zone == a.destination
    &&& m.controller == a.controller
    &&& m.counters@ == Seq::<K>::empty()
    &&& exists |i: int| 0 <= i < b.objects.len() && {
        let o = #[trigger] b.objects@[i];
        &&& o.id@ == a.source@ && o.card == m.card && o.zone == e.from
        &&& allowed(a, o)
        &&& d.objects@ == b.objects@.remove(i).insert(j, m)
    }
    &&& forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
        #[trigger] well_formed(b.objects@, number(b.cursor@), vc, vk) ==> {
            &&& forall |k: int| 0 <= k < b.objects.len() ==> (#[trigger] b.objects@[k]).id@ != e.new_id@
            &&& forall |k: int| 0 <= k < d.objects.len() ==> (#[trigger] d.objects@[k]).id@ != e.old_id@
        }
}

pub fn move_one<C, K>(board: &mut Board<C, K>, action: &Move) -> (result: Result<Moved, Error>)
    ensures match result {
        Ok(e) => moved_spec(*old(board), *action, *final(board), e),
        Err(err) => *final(board) == *old(board) && match err {
            Error::Missing => forall |i: int| 0 <= i < old(board).objects.len()
                ==> (#[trigger] old(board).objects@[i]).id@ != action.source@,
            Error::Illegal => exists |i: int| 0 <= i < old(board).objects.len()
                && (#[trigger] old(board).objects@[i]).id@ == action.source@ && !allowed(*action, old(board).objects@[i]),
            _ => false,
        },
    },
{
    let i = match locate(&board.objects, &action.source) {
        Some(i) => i,
        None => return Err(Error::Missing),
    };
    let source = &board.objects[i];
    if source.zone.same(action.destination)
        || !action.destination.accepts(source.card.owner, action.controller)
        || (action.bottom && !matches!(action.destination, Place::Library(_))) {
        assert(!allowed(*action, *source));
        return Err(Error::Illegal);
    }
    let next = successor(&board.cursor);
    let mut object = board.objects.remove(i);
    let event = Moved {
        old_id: object.id, new_id: board.cursor.clone(), card_id: object.card.id.clone(),
        from: object.zone, to: action.destination,
    };
    object.id = board.cursor.clone();
    board.cursor = next;
    object.zone = action.destination;
    object.controller = action.controller;
    object.counters = Vec::new();
    let j = if action.bottom { board.objects.len() } else { 0 };
    let ghost moved = object;
    board.objects.insert(j, object);
    proof {
        relocation(*old(board), *board, i as int, j as int, moved);
        assert(board.objects@[j as int] == moved);
        assert(old(board).objects@[i as int].card == moved.card);
    }
    Ok(event)
}

pub open spec fn in_zone<C, K>(s: Seq<Object<C, K>>, zone: Place) -> Seq<Object<C, K>> {
    s.filter(|o: Object<C, K>| o.zone == zone)
}

pub open spec fn permutation<C, K>(b: Board<C, K>, d: Board<C, K>, lib: Place) -> bool {
    &&& b.cursor == d.cursor
    &&& b.objects.len() == d.objects.len()
    &&& b.objects@.to_multiset() == d.objects@.to_multiset()
    &&& preserves(b, d)
    &&& outside(b.objects@, lib) == outside(d.objects@, lib)
    &&& in_zone(b.objects@, lib).to_multiset() == in_zone(d.objects@, lib).to_multiset()
}

pub open spec fn outside<C, K>(s: Seq<Object<C, K>>, z: Place) -> Seq<Object<C, K>> {
    s.filter(|o: Object<C, K>| o.zone != z)
}

proof fn filter_insert<A>(s: Seq<A>, i: int, o: A, p: spec_fn(A) -> bool)
    requires 0 <= i <= s.len(),
    ensures
        !p(o) ==> s.insert(i, o).filter(p) == s.filter(p),
        p(o) ==> s.insert(i, o).filter(p).to_multiset() == s.filter(p).to_multiset().insert(o),
{
    let l = s.take(i);
    let r = s.skip(i);
    assert(s =~= l + r);
    assert(s.insert(i, o) =~= l.push(o) + r);
    l.lemma_filter_push(o, p);
    Seq::filter_distributes_over_add(l, r, p);
    Seq::filter_distributes_over_add(l.push(o), r, p);
    if p(o) {
        let k = l.filter(p).len() as int;
        assert(s.insert(i, o).filter(p) =~= s.filter(p).insert(k, o));
        place_perm(s.filter(p), k, o);
    }
}

proof fn shift<C, K>(b: Board<C, K>, d: Board<C, K>, i: int, j: int)
    requires
        0 <= j <= i < b.objects.len(),
        d.objects@ == b.objects@.remove(i).insert(j, b.objects@[i]),
        d.cursor == b.cursor,
    ensures permutation(b, d, b.objects@[i].zone),
{
    let a = b.objects@;
    let r = a.remove(i);
    let t = d.objects@;
    assert(a =~= r.insert(i, a[i]));
    extract_perm(a, i);
    place_perm(r, j, a[i]);
    let f = |o: Object<C, K>| o.card;
    insert_map(r, i, a[i], f);
    insert_map(r, j, a[i], f);
    let outside_lib = |o: Object<C, K>| o.zone != a[i].zone;
    filter_insert(r, i, a[i], outside_lib);
    filter_insert(r, j, a[i], outside_lib);
    let inside_lib = |o: Object<C, K>| o.zone == a[i].zone;
    filter_insert(r, i, a[i], inside_lib);
    filter_insert(r, j, a[i], inside_lib);
    assert(in_zone(t, a[i].zone).to_multiset() == in_zone(a, a[i].zone).to_multiset());
    assert forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
        well_formed(a, number(b.cursor@), vc, vk) implies
        #[trigger] well_formed(t, number(d.cursor@), vc, vk) by {
        transport_validity(a, t, number(b.cursor@), vc, vk);
    }
}

// On a structurally valid board, a foreign-zone witness cannot alias a
// library ID. The remaining witnesses are a missing, repeated or omitted ID.
pub open spec fn wrong_id<C, K>(s: Seq<Object<C, K>>, lib: Place, order: Seq<Id>, i: int) -> bool {
    let id = order[i];
    ||| forall |k: int| 0 <= k < s.len() ==> (#[trigger] s[k]).id@ != id@
    ||| exists |k: int| 0 <= k < s.len() && (#[trigger] s[k]).id@ == id@ && s[k].zone != lib
    ||| exists |j: int| 0 <= j < i && (#[trigger] order[j])@ == id@
}

pub open spec fn omitted<C, K>(o: Object<C, K>, lib: Place, order: Seq<Id>) -> bool {
    o.zone == lib && forall |i: int| 0 <= i < order.len() ==> (#[trigger] order[i])@ != o.id@
}

pub open spec fn bad_order<C, K>(s: Seq<Object<C, K>>, lib: Place, order: Seq<Id>) -> bool {
    ||| exists |i: int| 0 <= i < order.len() && #[trigger] wrong_id(s, lib, order, i)
    ||| exists |k: int| 0 <= k < s.len() && #[trigger] omitted(s[k], lib, order)
}

pub proof fn partition_perm<A>(s: Seq<A>, p: spec_fn(A) -> bool)
    ensures (s.filter(p) + s.filter(|x: A| !p(x))).to_multiset() == s.to_multiset(),
    decreases s.len(),
{
    let not_p = |x: A| !p(x);
    if s.len() == 0 {
        reveal(Seq::filter);
        assert(s.filter(p) + s.filter(not_p) =~= s);
    } else {
        let r = s.drop_last();
        let x = s.last();
        assert(s =~= r.push(x));
        partition_perm(r, p);
        r.lemma_filter_push(x, p);
        r.lemma_filter_push(x, not_p);
        let split = r.filter(p) + r.filter(not_p);
        let i = if p(x) { r.filter(p).len() } else { split.len() };
        assert(s.filter(p) + s.filter(not_p) =~= split.insert(i as int, x));
        place_perm(split, i as int, x);
        vstd::seq_lib::to_multiset_build(r, x);
    }
}

#[verifier::opaque]
pub open spec fn shuffled<C, K>(b: Board<C, K>, d: Board<C, K>, lib: Place, order: Seq<Id>) -> bool {
    &&& permutation(b, d, lib)
    &&& forall |z: Place| z != lib ==> #[trigger] in_zone(d.objects@, z) == in_zone(b.objects@, z)
    &&& d.objects@ == in_zone(d.objects@, lib) + outside(b.objects@, lib)
    &&& (in_zone(d.objects@, lib) + outside(d.objects@, lib))
        .to_multiset() == b.objects@.to_multiset()
    &&& in_zone(d.objects@, lib) == d.objects@.take(order.len() as int)
    &&& in_zone(d.objects@, lib).map_values(|o: Object<C, K>| o.id@)
        == order.map_values(|id: Id| id@)
}

proof fn member<A>(a: Seq<A>, b: Seq<A>, i: int) -> (j: int)
    requires a.to_multiset() == b.to_multiset(), 0 <= i < a.len(),
    ensures 0 <= j < b.len(), b[j] == a[i],
{
    assert(a.contains(a[i]));
    vstd::seq_lib::to_multiset_contains(a, a[i]);
    vstd::seq_lib::to_multiset_contains(b, a[i]);
    choose |j: int| 0 <= j < b.len() && b[j] == a[i]
}

// A permutation transports both validity and uniqueness. For a second
// occurrence, remove the matched pair first so it cannot be used twice.
proof fn transport_validity<C, K>(a: Seq<Object<C, K>>, b: Seq<Object<C, K>>, cursor: nat,
    vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool)
    requires a.to_multiset() == b.to_multiset(), well_formed(a, cursor, vc, vk),
    ensures well_formed(b, cursor, vc, vk),
{
    assert forall |i: int| 0 <= i < b.len() implies {
        let o = #[trigger] b[i];
        &&& number(o.id@) < cursor
        &&& o.zone.legal(o.card.owner, o.controller)
        &&& vc(o.card)
        &&& vk(o.counters@)
    } by {
        let k = member(b, a, i);
        assert(a[k] == b[i]);
    }
    assert forall |i: int, j: int| 0 <= i < j < b.len() implies
        (#[trigger] b[i]).id@ != (#[trigger] b[j]).id@ && b[i].card.id@ != b[j].card.id@ by {
        let k = member(b, a, i);
        vstd::seq_lib::to_multiset_remove(b, i);
        vstd::seq_lib::to_multiset_remove(a, k);
        let h = member(b.remove(i), a.remove(k), j - 1);
        let l = if h < k { h } else { h + 1 };
        assert(b[j] == a[l] && k != l);
    }
}

proof fn outside_projection<C, K>(s: Seq<Object<C, K>>, lib: Place, z: Place)
    ensures in_zone(outside(s, lib), z) == if z == lib { Seq::empty() } else { in_zone(s, z) },
    decreases s.len(),
{
    if s.len() == 0 {
        reveal(Seq::filter);
    } else {
        let r = s.drop_last();
        let x = s.last();
        assert(s =~= r.push(x));
        outside_projection(r, lib, z);
        r.lemma_filter_push(x, |o: Object<C, K>| o.zone != lib);
        r.lemma_filter_push(x, |o: Object<C, K>| o.zone == z);
        outside(r, lib).lemma_filter_push(x, |o: Object<C, K>| o.zone == z);
    }
}

// No ID, validation or execution premise: even equal IDs may be permuted.
pub proof fn after_shuffle<C, K>(s: Seq<Object<C, K>>, lib: Place, ordered: Seq<Object<C, K>>)
    requires ordered.to_multiset() == in_zone(s, lib).to_multiset(),
    ensures
        forall |i: int| 0 <= i < ordered.len() ==> (#[trigger] ordered[i]).zone == lib,
        in_zone(ordered + outside(s, lib), lib) == ordered,
        forall |z: Place| z != lib ==> #[trigger] in_zone(ordered + outside(s, lib), z) == in_zone(s, z),
        (ordered + outside(s, lib)).to_multiset() == s.to_multiset(),
        forall |n: nat, vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
            well_formed(s, n, vc, vk) ==> #[trigger] well_formed(ordered + outside(s, lib), n, vc, vk),
{
    let p = |o: Object<C, K>| o.zone == lib;
    let rest = outside(s, lib);
    assert forall |i: int| 0 <= i < ordered.len() implies (#[trigger] ordered[i]).zone == lib by {
        let k = member(ordered, in_zone(s, lib), i);
        s.lemma_filter_pred(p, k);
    }
    library_prefix(ordered, ordered.len() as int, lib);
    assert(ordered.take(ordered.len() as int) =~= ordered);
    outside_projection(s, lib, lib);
    Seq::filter_distributes_over_add(ordered, rest, p);
    assert(ordered + Seq::empty() =~= ordered);
    assert forall |z: Place| z != lib implies #[trigger] in_zone(ordered + rest, z) == in_zone(s, z) by {
        let q = |o: Object<C, K>| o.zone == z;
        outside_projection(s, lib, z);
        Seq::filter_distributes_over_add(ordered, rest, q);
        ordered.lemma_all_neg_filter_empty(q);
        assert(ordered.filter(q) + in_zone(s, z) =~= in_zone(s, z));
    }
    partition_perm(s, p);
    assert((|o: Object<C, K>| !p(o)) =~= (|o: Object<C, K>| o.zone != lib));
    vstd::seq_lib::lemma_multiset_commutative(s.filter(p), rest);
    vstd::seq_lib::lemma_multiset_commutative(ordered, rest);
    assert forall |n: nat, vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
        well_formed(s, n, vc, vk) implies #[trigger] well_formed(ordered + rest, n, vc, vk) by {
        transport_validity(s, ordered + rest, n, vc, vk);
    }
}

proof fn library_prefix<C, K>(s: Seq<Object<C, K>>, n: int, lib: Place)
    requires
        0 <= n <= s.len(),
        forall |i: int| 0 <= i < s.len() ==> ((#[trigger] s[i]).zone == lib) == (i < n),
    ensures in_zone(s, lib) == s.take(n), outside(s, lib) == s.skip(n),
    decreases s.len(),
{
    if s.len() == 0 {
        reveal(Seq::filter);
        assert(s =~= s.take(n));
        assert(s =~= s.skip(n));
    } else {
        let r = s.drop_last();
        assert(s =~= r.push(s.last()));
        r.lemma_filter_push(s.last(), |o: Object<C, K>| o.zone == lib);
        r.lemma_filter_push(s.last(), |o: Object<C, K>| o.zone != lib);
        if n == s.len() {
            library_prefix(r, n - 1, lib);
            assert(r.take(n - 1) =~= r);
            assert(s.take(n) =~= s);
            assert(s.skip(n) =~= r.skip(n - 1));
        } else {
            library_prefix(r, n, lib);
            assert(s.take(n) =~= r.take(n));
            assert(s.skip(n) =~= r.skip(n).push(s.last()));
        }
    }
}

proof fn finish_shuffle<C, K>(initial: Board<C, K>, board: Board<C, K>, lib: Place, order: Seq<Id>)
    requires
        permutation(initial, board, lib),
        order.len() <= board.objects.len(),
        forall |i: int| 0 <= i < order.len() ==> (#[trigger] board.objects@[i]).zone == lib
            && board.objects@[i].id@ == order[i]@,
        forall |i: int| order.len() <= i < board.objects.len() ==> (#[trigger] board.objects@[i]).zone != lib,
    ensures shuffled(initial, board, lib, order),
{
    // Use the proved projections, not recursive filter unfolding on the
    // same sequence expressed as the concatenation of its projections.
    hide(in_zone);
    hide(outside);
    let s = board.objects@;
    let n = order.len() as int;
    library_prefix(s, n, lib);
    assert(in_zone(s, lib).map_values(|o: Object<C, K>| o.id@)
        =~= order.map_values(|id: Id| id@));
    assert(s =~= s.take(n) + s.skip(n));
    after_shuffle(initial.objects@, lib, s.take(n));
    reveal(shuffled);
}

// Rejected boards are consumed, never handed back as a partial shuffle.
pub fn shuffle<C, K>(initial: Board<C, K>, player: bool, order: &[Id])
    -> (result: Result<Board<C, K>, Error>)
    ensures match result {
        Ok(d) => preserves(initial, d) && shuffled(initial, d, Place::Library(player), order@),
        Err(e) => e == Error::BadOrder && forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
            #[trigger] well_formed(initial.objects@, number(initial.cursor@), vc, vk) && vk(Seq::empty())
            ==> bad_order(initial.objects@, Place::Library(player), order@),
    },
{
    let lib = Place::Library(player);
    let mut board = initial;
    let mut j = 0;
    while j < order.len()
        invariant
            lib == Place::Library(player),
            j <= order.len(), j <= board.objects.len(),
            permutation(initial, board, lib),
            forall |k: int| 0 <= k < j ==> (#[trigger] board.objects@[k]).zone == lib
                && board.objects@[k].id@ == order@[k]@,
        decreases order.len() - j,
    {
        let ghost a = initial.objects@;
        let ghost s = board.objects@;
        let i = match locate(&board.objects, &order[j]) {
            Some(i) => i,
            None => {
                proof {
                    assert forall |k: int| 0 <= k < a.len() implies
                        (#[trigger] a[k]).id@ != order@[j as int]@ by {
                        let l = member(a, s, k);
                        assert(s[l].id@ != order@[j as int]@);
                    }
                    assert(wrong_id(a, lib, order@, j as int));
                    assert(bad_order(a, lib, order@));
                }
                return Err(Error::BadOrder);
            }
        };
        if i < j {
            assert(order@[i as int]@ == order@[j as int]@);
            assert(wrong_id(a, lib, order@, j as int));
            return Err(Error::BadOrder);
        }
        if !board.objects[i].zone.same(lib) {
            proof {
                let k = member(s, a, i as int);
                assert(a[k].id@ == order@[j as int]@ && a[k].zone != lib);
                assert(wrong_id(a, lib, order@, j as int));
                assert(bad_order(a, lib, order@));
            }
            return Err(Error::BadOrder);
        }
        let ghost prev = board;
        let object = board.objects.remove(i);
        board.objects.insert(j, object);
        proof {
            shift(prev, board, i as int, j as int);
            assert(board.objects@[j as int] == s[i as int]);
        }
        j += 1;
    }
    let mut k = j;
    while k < board.objects.len()
        invariant
            lib == Place::Library(player),
            j == order.len(), j <= k <= board.objects.len(),
            permutation(initial, board, lib),
            forall |l: int| 0 <= l < j ==> (#[trigger] board.objects@[l]).zone == lib
                && board.objects@[l].id@ == order@[l]@,
            forall |l: int| j <= l < k ==> (#[trigger] board.objects@[l]).zone != lib,
        decreases board.objects.len() - k,
    {
        if board.objects[k].zone.same(lib) {
            proof {
                let a = initial.objects@;
                let i = member(board.objects@, a, k as int);
                assert(a[i].zone == lib);
                assert forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
                    #[trigger] well_formed(a, number(initial.cursor@), vc, vk) && vk(Seq::empty())
                    implies bad_order(a, lib, order@) by {
                    assert(well_formed(board.objects@, number(board.cursor@), vc, vk));
                    assert forall |l: int| 0 <= l < order.len() implies
                        (#[trigger] order@[l])@ != a[i].id@ by {
                        assert(board.objects@[l].id@ != board.objects@[k as int].id@);
                    }
                    assert(omitted(a[i], lib, order@));
                }
            }
            return Err(Error::BadOrder);
        }
        k += 1;
    }
    proof {
        finish_shuffle(initial, board, lib, order@);
    }
    Ok(board)
}

pub open spec fn visible_to(zone: Place, viewer: bool) -> bool {
    match zone {
        Place::Library(_) => false,
        Place::Hand(p) => p == viewer,
        _ => true,
    }
}

pub struct Description<'a, C, K> {
    pub id: &'a Id,
    pub owner: bool,
    pub payload: &'a C,
    pub zone: Place,
    pub controller: Option<bool>,
    pub counters: &'a Vec<K>,
}

pub open spec fn describes<C, K>(d: Description<C, K>, o: Object<C, K>) -> bool {
    &&& *d.id == o.id && d.owner == o.card.owner && *d.payload == o.card.payload
    &&& d.zone == o.zone && d.controller == o.controller && *d.counters == o.counters
}

pub open spec fn shown<C, K>(s: Seq<Object<C, K>>, viewer: bool) -> Seq<Object<C, K>> {
    s.filter(|o: Object<C, K>| visible_to(o.zone, viewer))
}

pub fn descriptions<C, K>(objects: &[Object<C, K>], viewer: bool)
    -> (out: Vec<Description<'_, C, K>>)
    ensures
        out.len() == shown(objects@, viewer).len(),
        forall |j: int| 0 <= j < out.len() ==> {
            &&& describes(#[trigger] out@[j], shown(objects@, viewer)[j])
            &&& visible_to(out@[j].zone, viewer)
        },
{
    let mut out = Vec::new();
    let mut i = 0;
    proof { reveal(Seq::filter); }
    while i < objects.len()
        invariant
            i <= objects.len(),
            out.len() == shown(objects@.take(i as int), viewer).len(),
            forall |j: int| 0 <= j < out.len() ==> {
                &&& describes(#[trigger] out@[j], shown(objects@.take(i as int), viewer)[j])
                &&& visible_to(out@[j].zone, viewer)
            },
        decreases objects.len() - i,
    {
        let object = &objects[i];
        proof {
            objects@.lemma_take_succ_push(i as int);
            objects@.take(i as int).lemma_filter_push(*object, |o: Object<C, K>| visible_to(o.zone, viewer));
        }
        let visible = match object.zone {
            Place::Library(_) => false,
            Place::Hand(p) => p == viewer,
            _ => true,
        };
        if visible {
            out.push(Description {
                id: &object.id, owner: object.card.owner, payload: &object.card.payload,
                zone: object.zone, controller: object.controller, counters: &object.counters,
            });
        }
        i += 1;
    }
    assert(objects@.take(i as int) =~= objects@);
    out
}

pub fn count<C, K>(objects: &[Object<C, K>], zone: Place) -> (n: usize)
    ensures n == in_zone(objects@, zone).len(),
{
    let mut n = 0;
    let mut i = 0;
    proof { reveal(Seq::filter); }
    while i < objects.len()
        invariant
            n <= i <= objects.len(),
            n == in_zone(objects@.take(i as int), zone).len(),
        decreases objects.len() - i,
    {
        proof {
            objects@.lemma_take_succ_push(i as int);
            objects@.take(i as int).lemma_filter_len_push(
                |o: Object<C, K>| o.zone == zone, objects@[i as int]);
        }
        if objects[i].zone.same(zone) { n += 1; }
        i += 1;
    }
    assert(objects@.take(i as int) =~= objects@);
    n
}

pub enum Action {
    Move(Move),
    Shuffle(bool, Vec<Id>),
}

pub enum Event<'a> {
    Moved(Moved),
    Shuffled(bool, &'a Vec<Id>),
}

pub struct Failure {
    pub index: usize,
    pub reason: Error,
}

pub struct Success<'a, L, C, K> {
    pub life: L,
    pub board: Board<C, K>,
    pub events: Vec<Event<'a>>,
}

pub open spec fn step<C, K>(b: Board<C, K>, a: Action, d: Board<C, K>, e: Event) -> bool {
    &&& preserves(b, d)
    &&& match (a, e) {
        (Action::Move(m), Event::Moved(event)) => moved_spec(b, m, d, event),
        (Action::Shuffle(p, ids), Event::Shuffled(q, order)) =>
            p == q && ids == *order && shuffled(b, d, Place::Library(p), ids@),
        _ => false,
    }
}

pub open spec fn rejected<C, K>(b: Board<C, K>, a: Action, reason: Error) -> bool {
    match (a, reason) {
        (Action::Move(m), Error::Missing) =>
            forall |i: int| 0 <= i < b.objects.len() ==> (#[trigger] b.objects@[i]).id@ != m.source@,
        (Action::Move(m), Error::Illegal) =>
            exists |i: int| 0 <= i < b.objects.len() && (#[trigger] b.objects@[i]).id@ == m.source@
                && !allowed(m, b.objects@[i]),
        (Action::Shuffle(p, ids), Error::BadOrder) =>
            forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
                #[trigger] well_formed(b.objects@, number(b.cursor@), vc, vk) && vk(Seq::empty())
                ==> bad_order(b.objects@, Place::Library(p), ids@),
        _ => false,
    }
}

pub open spec fn trace<C, K>(initial: Board<C, K>, actions: Seq<Action>,
    after: Board<C, K>, events: Seq<Event>) -> bool
    decreases actions.len(),
{
    &&& actions.len() == events.len()
    &&& preserves(initial, after)
    &&& if actions.len() == 0 { initial == after } else {
        exists |prev: Board<C, K>|
            trace(initial, actions.drop_last(), prev, events.drop_last())
            && #[trigger] step(prev, actions.last(), after, events.last())
    }
}

pub open spec fn first_failure<C, K>(initial: Board<C, K>, actions: Seq<Action>, f: Failure) -> bool {
    &&& f.index < actions.len()
    &&& exists |prev: Board<C, K>, events: Seq<Event>|
        #[trigger] trace(initial, actions.take(f.index as int), prev, events)
        && rejected(prev, actions[f.index as int], f.reason)
}

fn apply<'a, C, K>(before: Board<C, K>, action: &'a Action)
    -> (result: Result<(Board<C, K>, Event<'a>), Error>)
    ensures match result {
        Ok((after, e)) => step(before, *action, after, e),
        Err(reason) => rejected(before, *action, reason),
    },
{
    match action {
        Action::Move(m) => {
            let mut board = before;
            match move_one(&mut board, m) {
                Ok(e) => Ok((board, Event::Moved(e))),
                Err(reason) => Err(reason),
            }
        },
        Action::Shuffle(p, order) => match shuffle(before, *p, order) {
            Ok(board) => Ok((board, Event::Shuffled(*p, order))),
            Err(reason) => Err(reason),
        },
    }
}

proof fn extend_trace<C, K>(initial: Board<C, K>, actions: Seq<Action>, prev: Board<C, K>,
    events: Seq<Event>, after: Board<C, K>, event: Event)
    requires
        events.len() < actions.len(),
        trace(initial, actions.take(events.len() as int), prev, events),
        step(prev, actions[events.len() as int], after, event),
    ensures trace(initial, actions.take(events.len() as int + 1), after, events.push(event)),
{
    let prefix = actions.take(events.len() as int + 1);
    assert(prefix.drop_last() =~= actions.take(events.len() as int));
    assert(events.push(event).drop_last() =~= events);
    assert(step(prev, prefix.last(), after, events.push(event).last()));
    assert forall |vc: spec_fn(Card<C>) -> bool, vk: spec_fn(Seq<K>) -> bool|
        vk(Seq::empty()) && well_formed(initial.objects@, number(initial.cursor@), vc, vk)
        implies #[trigger] well_formed(after.objects@, number(after.cursor@), vc, vk) by {
        assert(well_formed(prev.objects@, number(prev.cursor@), vc, vk));
    }
}

// Only the successful branch can expose a state or an event prefix.
pub fn replay<L, C, K>(life: L, initial: Board<C, K>, actions: &[Action])
    -> (result: Result<Success<'_, L, C, K>, Failure>)
    ensures match result {
        Ok(s) => s.life == life && trace(initial, actions@, s.board, s.events@),
        Err(f) => first_failure(initial, actions@, f),
    },
{
    let mut board = initial;
    let mut events = Vec::with_capacity(actions.len());
    while events.len() < actions.len()
        invariant
            events.len() <= actions.len(),
            trace(initial, actions@.take(events.len() as int), board, events@),
        decreases actions.len() - events.len(),
    {
        let index = events.len();
        let ghost prev = board;
        match apply(board, &actions[index]) {
            Ok((after, event)) => {
                proof { extend_trace(initial, actions@, prev, events@, after, event); }
                events.push(event);
                board = after;
            },
            Err(reason) => {
                assert(rejected(prev, actions@[index as int], reason));
                return Err(Failure { index, reason });
            },
        }
    }
    assert(actions@.take(events.len() as int) =~= actions@);
    Ok(Success { life, board, events })
}

}
