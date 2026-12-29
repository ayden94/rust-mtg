use vstd::prelude::*;

verus! {

#[derive(Clone, Copy)]
pub struct LifeState {
    pub p1: i64,
    pub p2: i64,
}

#[derive(Clone, Copy)]
pub enum Player {
    One,
    Two,
}

pub fn apply_delta(state: LifeState, target: Player, delta: i64) -> (result: Option<LifeState>)
    ensures
        match target {
            Player::One => match result {
                Some(after) => after.p1 as int == state.p1 as int + delta as int
                    && after.p2 == state.p2,
                None => (state.p1 as int + delta as int) < (i64::MIN as int)
                    || (state.p1 as int + delta as int) > (i64::MAX as int),
            },
            Player::Two => match result {
                Some(after) => after.p2 as int == state.p2 as int + delta as int
                    && after.p1 == state.p1,
                None => (state.p2 as int + delta as int) < (i64::MIN as int)
                    || (state.p2 as int + delta as int) > (i64::MAX as int),
            },
        },
{
    let life = match target {
        Player::One => state.p1,
        Player::Two => state.p2,
    };
    if (delta > 0 && life > i64::MAX - delta)
        || (delta < 0 && life < i64::MIN - delta)
    {
        return None;
    }
    let changed = life + delta;
    Some(match target {
        Player::One => LifeState { p1: changed, p2: state.p2 },
        Player::Two => LifeState { p1: state.p1, p2: changed },
    })
}

}
