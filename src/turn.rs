use crate::life::Player;
use crate::progression::{self, Pass, Step};
use vstd::prelude::*;

verus! {

// Little-endian base 256. The high part lets the carry invariant quantify
// over every possible continuation, including a final extra byte.
pub open spec fn digits(bytes: Seq<u8>, high: nat) -> nat
    decreases bytes.len(),
{
    if bytes.len() == 0 { high }
    else { digits(bytes.drop_last(), 256 * high + bytes.last() as nat) }
}

spec fn carried(bytes: Seq<u8>, h: nat, carry: bool) -> nat {
    digits(bytes, h + (if carry { 1nat } else { 0nat }))
}

pub fn increment(bytes: Vec<u8>) -> (out: Vec<u8>)
    ensures digits(out@, 0) == digits(bytes@, 0) + 1,
{
    let mut out = Vec::new();
    let mut carry = true;
    let mut i = 0usize;
    while i < bytes.len()
        invariant
            i <= bytes.len(),
            forall|h: nat| #[trigger] carried(out@, h, carry)
                == digits(bytes@.take(i as int), h) + 1,
        decreases bytes.len() - i,
    {
        let b = bytes[i];
        let ghost before = out@;
        let ghost incoming = carry;
        let digit = if !carry { b } else if b == 255 { 0u8 } else { b + 1 };
        carry = carry && b == 255;
        out.push(digit);
        i += 1;
        proof {
            assert(bytes@.take(i as int).drop_last() =~= bytes@.take(i - 1));
            assert(bytes@.take(i as int).last() == b);
            assert(out@.drop_last() =~= before);
            assert(out@.last() == digit);
            assert forall|h: nat| #[trigger] carried(out@, h, carry)
                == digits(bytes@.take(i as int), h) + 1 by {
                assert(carried(before, 256 * h + b as nat, incoming)
                    == digits(bytes@.take(i - 1), 256 * h + b as nat) + 1);
            }
        }
    }
    assert(bytes@.take(i as int) =~= bytes@);
    assert(carried(out@, 0, carry) == digits(bytes@, 0) + 1);
    if carry {
        assert(digits(out@, 1) == digits(bytes@, 0) + 1);
        let ghost before = out@;
        out.push(1);
        assert(out@.drop_last() =~= before);
        assert(out@.last() == 1);
    }
    out
}

proof fn low_digit(bytes: Seq<u8>, high: nat)
    requires bytes.len() > 0,
    ensures digits(bytes, high) == bytes[0] as nat + 256 * digits(bytes.drop_first(), high),
    decreases bytes.len(),
{
    assert(digits(bytes, high) == digits(bytes.drop_last(), 256 * high + bytes.last() as nat));
    if bytes.len() == 1 {
        assert(bytes.last() == bytes[0]);
        assert(bytes.drop_first().len() == 0);
        assert(bytes.drop_last().len() == 0);
        assert(digits(bytes.drop_first(), high) == high);
        assert(digits(bytes.drop_last(), 256 * high + bytes.last() as nat)
            == 256 * high + bytes.last() as nat);
    } else {
        low_digit(bytes.drop_last(), 256 * high + bytes.last() as nat);
        assert(bytes.drop_last()[0] == bytes[0]);
        assert(bytes.drop_first().drop_last() =~= bytes.drop_last().drop_first());
        assert(bytes.drop_first().last() == bytes.last());
        assert(digits(bytes.drop_first(), high)
            == digits(bytes.drop_last().drop_first(), 256 * high + bytes.last() as nat));
    }
}

fn small(bytes: &[u8]) -> (n: u8)
    ensures n == 0 <==> digits(bytes@, 0) == 0,
            n == 1 <==> digits(bytes@, 0) == 1,
{
    let mut i = bytes.len();
    let mut n = 0u8;
    while i > 0
        invariant
            i <= bytes.len(),
            n == 0 <==> digits(bytes@.skip(i as int), 0) == 0,
            n == 1 <==> digits(bytes@.skip(i as int), 0) == 1,
        decreases i,
    {
        i -= 1;
        proof {
            low_digit(bytes@.skip(i as int), 0);
            assert(bytes@.skip(i as int).drop_first() =~= bytes@.skip(i + 1));
            assert(bytes@.skip(i as int)[0] == bytes@[i as int]);
        }
        n = if n == 0 { bytes[i] } else { 2 };
    }
    assert(bytes@.skip(0) =~= bytes@);
    n
}

pub struct Turn {
    pub number: Vec<u8>,
    pub active: Player,
    pub step: Step,
    pub land_played: bool,
}

pub open spec fn other(p: Player) -> Player {
    match p { Player::One => Player::Two, Player::Two => Player::One }
}

pub open spec fn advances(t: Turn, next: Turn) -> bool {
    if t.step == Step::Cleanup {
        &&& digits(next.number@, 0) == digits(t.number@, 0) + 1
        &&& next.active == other(t.active)
        &&& next.step == Step::Untap
        &&& !next.land_played
    } else {
        &&& next.number == t.number
        &&& next.active == t.active
        &&& next.land_played == t.land_played
        &&& next.step == progression::successor(t.step, digits(t.number@, 0) == 1)
    }
}

pub fn advance_turn(t: Turn) -> (next: Turn)
    ensures advances(t, next),
{
    let step = progression::next_step(t.step, small(&t.number) == 1);
    match t.step {
        Step::Cleanup => Turn {
            number: increment(t.number),
            active: match t.active { Player::One => Player::Two, Player::Two => Player::One },
            step,
            land_played: false,
        },
        _ => Turn { step, ..t },
    }
}

#[derive(Clone, Copy)]
pub enum Outcome {
    Winner(Player),
    Draw,
}

pub enum Cursor {
    BeginStep,
    CheckSba(Player, bool),
    Priority(Player, bool),
    ResolveTop,
    ChooseCast(Player, Vec<u8>, bool),
    ChooseDiscard(Player, Vec<u8>),
    FinishCleanup,
    GameOver(Outcome),
}

pub struct Signed {
    pub negative: bool,
    pub magnitude: Vec<u8>,
}

pub struct Life {
    pub one: Signed,
    pub two: Signed,
    pub failed_draw: Option<Player>,
}

// The remaining game, catalog and tapped cards are opaque to these ticks.
// None is the empty pool; the old pool moves into the manaEmptied event.
pub struct State<P, M, S> {
    pub payload: P,
    pub life: Life,
    pub turn: Turn,
    pub cursor: Cursor,
    pub mana: Option<M>,
    pub stack: Vec<S>,
}

pub enum Event<M> {
    Passed(Player),
    StepEnded(Step),
    ManaEmptied(Option<M>),
    Checked(Option<Outcome>),
    Granted(Player, bool),
    Ended(Outcome),
}

pub struct Tick<P, M, S> {
    pub state: State<P, M, S>,
    pub events: Vec<Event<M>>,
}

pub open spec fn ended<P, M, S>(s: State<P, M, S>, r: Tick<P, M, S>, prefix: Seq<Event<M>>) -> bool {
    &&& advances(s.turn, r.state.turn)
    &&& r.state == (State { turn: r.state.turn, mana: None, cursor: Cursor::BeginStep, ..s })
    &&& r.events@ == prefix.push(Event::StepEnded(s.turn.step)).push(Event::ManaEmptied(s.mana))
}

pub fn end_step<P, M, S>(s: State<P, M, S>, mut events: Vec<Event<M>>) -> (r: Tick<P, M, S>)
    ensures ended(s, r, events@),
{
    events.push(Event::StepEnded(s.turn.step));
    events.push(Event::ManaEmptied(s.mana));
    Tick {
        state: State { turn: advance_turn(s.turn), mana: None, cursor: Cursor::BeginStep, ..s },
        events,
    }
}

pub enum Error {
    WrongPlayer,
    WrongCursor,
}

pub fn pass_priority<P, M, S>(s: State<P, M, S>, actor: Player)
    -> (result: Result<Tick<P, M, S>, Error>)
    ensures
        match s.cursor {
            Cursor::Priority(holder, passed) => if holder != actor {
                result == Err(Error::WrongPlayer)
            } else {
                match result {
                    Err(_) => false,
                    Ok(r) => {
                        let events = Seq::empty().push(Event::Passed(actor));
                        if passed && s.stack@.len() == 0 {
                            ended(s, r, events)
                        } else {
                            let cursor = if passed { Cursor::ResolveTop }
                                else { Cursor::CheckSba(other(actor), true) };
                            r.state == (State { cursor, ..s }) && r.events@ == events
                        }
                    }
                }
            },
            _ => result == Err(Error::WrongCursor),
        },
{
    let (holder, passed) = match s.cursor {
        Cursor::Priority(holder, passed) => (holder, passed),
        _ => return Err(Error::WrongCursor),
    };
    match (holder, actor) {
        (Player::One, Player::Two) | (Player::Two, Player::One) => return Err(Error::WrongPlayer),
        _ => {},
    }
    let events = vec![Event::Passed(actor)];
    assert(events@ =~= Seq::empty().push(Event::Passed(actor)));
    let cursor = match progression::pass(actor, passed, s.stack.is_empty()) {
        Pass::HandOff(next) => Cursor::CheckSba(next, true),
        Pass::Resolve => Cursor::ResolveTop,
        Pass::Advance => return Ok(end_step(s, events)),
    };
    Ok(Tick { state: State { cursor, ..s }, events })
}

pub open spec fn life_total(life: Signed) -> int {
    let n = digits(life.magnitude@, 0) as int;
    if life.negative { -n } else { n }
}

pub open spec fn loses(life: Life, player: Player) -> bool {
    let amount = match player { Player::One => life.one, Player::Two => life.two };
    life_total(amount) <= 0 || life.failed_draw == Some(player)
}

pub open spec fn outcome(life: Life) -> Option<Outcome> {
    match (loses(life, Player::One), loses(life, Player::Two)) {
        (true, true) => Some(Outcome::Draw),
        (true, false) => Some(Outcome::Winner(Player::Two)),
        (false, true) => Some(Outcome::Winner(Player::One)),
        (false, false) => None,
    }
}

pub fn loss_outcome(life: &Life) -> (result: Option<Outcome>)
    ensures result == outcome(*life),
{
    let one = life.one.negative || small(&life.one.magnitude) == 0
        || matches!(life.failed_draw, Some(Player::One));
    let two = life.two.negative || small(&life.two.magnitude) == 0
        || matches!(life.failed_draw, Some(Player::Two));
    match progression::settle_losses(one, two) {
        Some(progression::Outcome::Winner(player)) => Some(Outcome::Winner(player)),
        Some(progression::Outcome::Draw) => Some(Outcome::Draw),
        None => None,
    }
}

pub fn check_sba<P, M, S>(s: State<P, M, S>, priority: Option<(Player, bool)>)
    -> (r: Tick<P, M, S>)
    ensures
        ({
            let loss = outcome(s.life);
            let events = Seq::empty().push(Event::Checked(loss));
            match (loss, priority) {
                (Some(o), _) => {
                    &&& r.state == (State { cursor: Cursor::GameOver(o), ..s })
                    &&& r.events@ == events.push(Event::Ended(o))
                },
                (None, Some((p, passed))) => {
                    &&& r.state == (State { cursor: Cursor::Priority(p, passed), ..s })
                    &&& r.events@ == events.push(Event::Granted(p, passed))
                },
                (None, None) => ended(s, r, events),
            }
        }),
{
    let loss = loss_outcome(&s.life);
    let mut events = vec![Event::Checked(loss)];
    assert(events@ =~= Seq::empty().push(Event::Checked(loss)));
    let cursor = match (loss, priority) {
        (Some(o), _) => {
            events.push(Event::Ended(o));
            Cursor::GameOver(o)
        },
        (None, Some((p, passed))) => {
            events.push(Event::Granted(p, passed));
            Cursor::Priority(p, passed)
        },
        (None, None) => return end_step(s, events),
    };
    Tick { state: State { cursor, ..s }, events }
}

pub enum Status {
    InputRequired,
    ChoiceRequired,
    GameOver,
    Suspended,
}

pub open spec fn automatic(cursor: Cursor) -> bool {
    matches!(cursor, Cursor::BeginStep | Cursor::ResolveTop | Cursor::CheckSba(..)
        | Cursor::FinishCleanup)
}

pub fn status_for(cursor: &Cursor) -> (status: Status)
    ensures
        automatic(*cursor) <==> status == Status::Suspended,
        cursor is Priority ==> status == Status::InputRequired,
        cursor is ChooseCast || cursor is ChooseDiscard ==> status == Status::ChoiceRequired,
        cursor is GameOver ==> status == Status::GameOver,
{
    match cursor {
        Cursor::BeginStep | Cursor::CheckSba(..) | Cursor::ResolveTop | Cursor::FinishCleanup =>
            Status::Suspended,
        Cursor::Priority(..) => Status::InputRequired,
        Cursor::ChooseCast(..) | Cursor::ChooseDiscard(..) => Status::ChoiceRequired,
        Cursor::GameOver(_) => Status::GameOver,
    }
}

// Called after validation, before spending any fuel. Keep the accumulated
// trace on resumption; advance starts with the empty trace.
pub fn advance_from<P, M, S, E>(s: State<P, M, S>, prior: Option<Vec<E>>, fuel: Vec<u8>)
    -> (r: (State<P, M, S>, Vec<E>, Option<Status>))
    ensures
        r.0 == s,
        match prior { Some(events) => r.1 == events, None => r.1@ == Seq::<E>::empty() },
        r.2 == None <==> automatic(s.cursor) && digits(fuel@, 0) > 0,
        digits(fuel@, 0) == 0 && automatic(s.cursor) ==>
            r.2 == Some(Status::Suspended),
        digits(fuel@, 0) == 0 && automatic(s.cursor) && prior == None ==>
            r.0 == s && r.1@ == Seq::<E>::empty() && r.2 == Some(Status::Suspended),
        s.cursor is Priority ==> r.2 == Some(Status::InputRequired),
        s.cursor is ChooseCast || s.cursor is ChooseDiscard ==> r.2 == Some(Status::ChoiceRequired),
        s.cursor is GameOver ==> r.2 == Some(Status::GameOver),
{
    let status = status_for(&s.cursor);
    let stop = if matches!(status, Status::Suspended) && small(&fuel) != 0 {
        None
    } else {
        Some(status)
    };
    match prior {
        Some(events) => (s, events, stop),
        None => (s, Vec::new(), stop),
    }
}

}
