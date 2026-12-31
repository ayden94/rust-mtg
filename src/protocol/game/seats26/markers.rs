use super::*;
use crate::judge_seats26::streams;
use std::mem::swap;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Schedule {
    pub focus: u8,
    pub others: Vec<Turn>,
    #[serde(default)]
    pub removals: Vec<u8>,
    #[serde(default)]
    pub deferred: Vec<Seat>,
}

// The focused turn lives directly in Game. Switching markers exchanges
// only turn-local data; never clone or replace the shared battlefield.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Turn {
    pub number: u8,
    pub active: Seat,
    pub priority: Seat,
    pub turn: u64,
    #[serde(skip_serializing_if = "attachments::zero")]
    pub casts: u64,
    #[serde(skip_serializing_if = "attachments::zero")]
    pub graves: u64,
    pub blocked: bool,
    pub step: Step,
    pub cleanup_priority: bool,
    pub range_seats: Vec<Seat>,
    pub passed: Vec<Seat>,
    pub stack: Vec<Frame>,
    pub combat: Combat,
    pub extra_turns: Vec<Seat>,
    pub skip_steps: Vec<Step>,
}

impl Turn {
    pub(super) fn start(number: u8, active: Seat, turn: u64) -> Self {
        Self {
            number,
            active,
            priority: active,
            turn,
            step: Step::Untap,
            ..Self::default()
        }
    }

    pub(super) fn exchange(&mut self, game: &mut Game, focus: &mut u8) {
        swap(&mut self.number, focus);
        swap(&mut self.active, &mut game.active);
        swap(&mut self.priority, &mut game.priority);
        swap(&mut self.turn, &mut game.turn);
        swap(&mut self.casts, &mut game.cast23.casts);
        swap(&mut self.graves, &mut game.cast23.graves);
        swap(&mut self.step, &mut game.step);
        swap(&mut self.cleanup_priority, &mut game.cleanup_priority);
        swap(&mut self.range_seats, &mut game.range_seats);
        swap(&mut self.passed, &mut game.passed);
        swap(&mut self.stack, &mut game.stack);
        swap(&mut self.combat, &mut game.combat);
        swap(&mut self.extra_turns, &mut game.extra_turns);
        swap(&mut self.skip_steps, &mut game.skip_steps);
    }
}

pub(super) fn schedule(game: &Game) -> Option<&Schedule> {
    match &game.seats26 {
        Some(Table::GrandMelee { markers }) => markers.as_ref(),
        _ => None,
    }
}

pub(super) fn take(game: &mut Game) -> Result<Schedule> {
    if let Some(Table::GrandMelee { markers }) = &mut game.seats26 {
        return markers.take().ok_or_else(|| invalid("missingMarkers"));
    }
    Err(invalid("notMelee"))
}

pub(super) fn put(game: &mut Game, s: Schedule) {
    game.seats26 = Some(Table::GrandMelee { markers: Some(s) });
}

pub(super) fn open(game: &mut Game) -> Result<()> {
    if game.turn != 1
        || game.step != Step::Untap
        || game.priority != game.active
        || !game.stack.is_empty()
        || game.players.iter().any(|p| p.lost)
    {
        return Err(invalid("meleeOpening"));
    }
    let n = game.players.len();
    let mut others = Vec::new();
    for i in 1..streams(n) {
        let seat =
            Seat::try_from((usize::from(game.active) + 4 * i) % n).map_err(|_| capacity())?;
        others.push(Turn::start(
            u8::try_from(i + 1).map_err(|_| capacity())?,
            seat,
            1,
        ));
    }
    put(
        game,
        Schedule {
            focus: 1,
            others,
            removals: vec![],
            deferred: vec![],
        },
    );
    Ok(())
}

pub(in crate::protocol::game) fn all_stacks(game: &Game) -> impl Iterator<Item = &Frame> {
    game.stack.iter().chain(
        schedule(game)
            .into_iter()
            .flat_map(|s| s.others.iter().flat_map(|t| &t.stack)),
    )
}

pub(in crate::protocol::game) fn priority_seats(game: &Game) -> Vec<Seat> {
    let mut order = game.leaders();
    if melee(game) {
        order.retain(|&seat| {
            range::in_range(game, seat, game.active)
                || game
                    .stack
                    .iter()
                    .any(|f| range::in_range(game, seat, f.controller))
        });
    }
    order
}

pub(in crate::protocol::game) fn next_priority(game: &Game, after: Seat) -> Result<Seat> {
    priority_seats(game)
        .into_iter()
        .min_by_key(|&p| (p <= after, p))
        .ok_or_else(|| unsupported("807.5a", "noLocalPriority"))
}

// The focused turn and stored turns have the same local voter contract.
pub(super) fn retain_passes(
    voters: &[Seat],
    priority: &mut Seat,
    passed: &mut Vec<Seat>,
) -> Result<()> {
    *priority = voters
        .iter()
        .copied()
        .min_by_key(|&p| (p < *priority, p))
        .ok_or_else(|| unsupported("807.5a", "noLocalPriority"))?;
    passed.retain(|p| voters.contains(p));
    if passed.contains(priority) {
        passed.clear();
    }
    Ok(())
}

pub(super) fn focus(game: &mut Game, number: u8) -> Result<()> {
    let mut s = take(game)?;
    if number != s.focus {
        let turn = s
            .others
            .iter_mut()
            .find(|t| t.number == number)
            .ok_or_else(|| illegal("807.4", "unknownMarker"))?;
        if turn.blocked {
            return Err(illegal("807.4d", "waitingMarker"));
        }
        turn.exchange(game, &mut s.focus);
    }
    put(game, s);
    Ok(())
}

pub(in crate::protocol::game) fn restore_focus(game: &mut Game, selected: &Game) -> Result<()> {
    if let Some(s) = schedule(selected) {
        focus(game, s.focus)?
    }
    Ok(())
}

pub(in crate::protocol::game) fn choose_stack(
    tx: &mut Tx,
    actor: Seat,
    selection: (Option<u8>, &Action),
) -> Result<()> {
    let (marker, action) = selection;
    let Some(s) = schedule(&tx.game) else {
        return if marker.is_some() {
            Err(Stop::InvalidRequest { reason: "notMelee" })
        } else {
            Ok(())
        };
    };
    let current = s.focus;
    let number = if let Some(requested) = marker {
        requested
    } else if matches!(
        action,
        Action::Pass {}
            | Action::PassWithCast { .. }
            | Action::Origin23 { .. }
            | Action::Cast { .. }
            | Action::Activate { .. }
            | Action::Play { .. }
            | Action::Face { .. }
            | Action::Mana { .. }
            | Action::PlayLand { .. }
    ) {
        priority_choice(tx, actor)?.unwrap_or(current)
    } else {
        current
    };
    focus(&mut tx.game, number)?;
    tx.emit(
        &["807.4", "807.5"],
        "markerSelected",
        json!({"marker":number,"active":tx.game.active}),
    );
    Ok(())
}

pub(super) fn priority_choice(tx: &mut Tx, actor: Seat) -> Result<Option<u8>> {
    let Some(s) = schedule(&tx.game) else {
        return Ok(None);
    };
    let mut options = Vec::new();
    if tx.game.priority == actor && !tx.game.waiting_for_turn_action() {
        options.push(s.focus)
    }
    for turn in &s.others {
        if !turn.blocked && turn.priority == actor && !turn.waiting_for_action() {
            options.push(turn.number)
        }
    }
    if options.is_empty() {
        return Ok(None);
    }
    options.sort_unstable();
    Ok(Some(
        options[tx.choose(
            actor,
            "807.5b",
            options.iter().map(|n| json!({"marker":n})).collect(),
        )?],
    ))
}

impl Turn {
    pub(super) fn reaches(&self, n: usize, observer: Seat) -> bool {
        let local = |seat| range::within_ring(n, &self.range_seats, (observer, seat));
        local(self.active) || self.stack.iter().any(|f| local(f.controller))
    }

    fn waiting_for_action(&self) -> bool {
        super::super::admission::waiting(self.step, &self.combat, self.cleanup_priority)
    }
}
