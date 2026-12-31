use super::super::markers::Turn;
use super::*;

// Increasing seats run to the left. A departed active player remains an
// anchor, but only live seats count toward the gap (807.4c–d).
pub(super) fn clear_left(game: &Game, seat: Seat, holders: impl Iterator<Item = Seat>) -> bool {
    let live = game.apnap();
    let key = |p: Seat| (p <= seat, p);
    let gaps: Vec<_> = holders
        .map(|other| {
            if other == seat {
                0
            } else {
                live.iter().filter(|&&p| key(p) <= key(other)).count()
            }
        })
        .collect();
    crate::judge_seats26::clear(&gaps)
}

pub(super) fn next_focus(game: &Game, turns: &[Turn], parked: Option<Seat>) -> Result<usize> {
    if let Some(index) = turns.iter().position(|t| !t.blocked) {
        return Ok(index);
    }
    // Only waiting turns remain. A newly parked marker still occupies its
    // seat; a retired one does not. Exclude the candidate by number, not seat.
    turns
        .iter()
        .position(|candidate| {
            let others = turns
                .iter()
                .filter(|t| t.number != candidate.number)
                .map(|t| t.active)
                .chain(parked);
            clear_left(game, candidate.active, others)
        })
        .ok_or_else(|| unsupported("807.4d", "markerDeadlock"))
}
