#[path = "../src/life.rs"]
mod life;

use life::{apply_delta, LifeState, Player};
use std::time::Instant;

#[inline(never)]
fn step(state: LifeState, index: usize) -> Option<LifeState> {
    let (target, delta) = match index % 4 {
        0 => (Player::One, 1),
        1 => (Player::Two, 1),
        2 => (Player::One, -1),
        _ => (Player::Two, -1),
    };
    apply_delta(state, target, delta)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let count: usize = std::env::args()
        .nth(1)
        .ok_or("expected iteration count")?
        .parse()?;
    let mut state = LifeState { p1: 20, p2: 20 };
    let before = Instant::now();
    for index in 0..count {
        state = step(state, index).ok_or("life overflow")?;
    }
    let nanos = before.elapsed().as_nanos();
    println!("{} {} {nanos}", state.p1, state.p2);
    Ok(())
}
