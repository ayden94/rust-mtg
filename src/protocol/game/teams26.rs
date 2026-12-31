use super::*;
use crate::judge_teams26;
use serde::Serialize;
use std::collections::BTreeSet;

mod decisions;
pub(super) use decisions::controlled;
pub use decisions::{Instruction, PerPlayer};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Shared {
    two_headed_giant: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    skip_turns: Vec<Seat>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    skip_steps: Vec<(Seat, Step)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    extra_combats: Vec<Seat>,
}

impl Tx {
    // Only the first team with outstanding decisions chooses now. Later
    // teams may base their order on the earlier players' public decisions.
    pub(super) fn next_decision(
        &mut self,
        participants: &mut Vec<Seat>,
        rule: &'static str,
    ) -> Result<Option<Seat>> {
        let Some(&first) = participants.first() else {
            return Ok(None);
        };
        let leader = self.game.representative(first);
        let options = participants
            .iter()
            .take_while(|&&p| self.game.same_side(leader, p))
            .map(|p| json!(p))
            .collect();
        let index = self.choose(leader, rule, options)?;
        Ok(Some(participants.remove(index)))
    }
}

impl Game {
    pub(super) fn pool_has(&self, seat: Seat, predicate: impl Fn(&Player) -> bool) -> Result<bool> {
        let player = self.player(seat)?;
        Ok(predicate(player)
            || self.giant()
                && self
                    .players
                    .iter()
                    .any(|p| p.team == player.team && predicate(p)))
    }

    pub(super) fn sync_pool(&mut self, seat: Seat) -> Result<()> {
        if self.giant() {
            let p = self.player(seat)?;
            let (team, life, poison) = (p.team, p.life, p.poison);
            for member in self.players.iter_mut().filter(|p| p.team == team) {
                member.life = life;
                member.poison = poison;
            }
        }
        Ok(())
    }

    pub(super) fn active_members(&self) -> Vec<Seat> {
        self.apnap()
            .into_iter()
            .filter(|&s| self.active_player(s))
            .collect()
    }

    pub(super) fn giant(&self) -> bool {
        self.teams26.as_ref().is_some_and(|s| s.two_headed_giant)
    }

    pub(super) fn same_side(&self, a: Seat, b: Seat) -> bool {
        a == b
            || self.teams26.is_some()
                && self
                    .player(a)
                    .is_ok_and(|p| self.player(b).is_ok_and(|q| p.team == q.team))
    }

    pub(super) fn active_player(&self, actor: Seat) -> bool {
        self.live(actor) && self.same_side(self.active, actor)
    }

    // Retain a departed seat only as the anchor of a now-empty team.
    pub(super) fn representative(&self, seat: Seat) -> Seat {
        if self.teams26.is_none() {
            return seat;
        }
        let Some(team) = self.players.get(usize::from(seat)).and_then(|p| p.team) else {
            return seat;
        };
        let mut roster = [None; MAX_SEATS];
        for (entry, player) in roster.iter_mut().zip(&self.players) {
            if !player.lost {
                *entry = player.team;
            }
        }
        judge_teams26::primary(&roster, team)
            .and_then(|i| Seat::try_from(i).ok())
            .unwrap_or(seat)
    }

    pub(super) fn leaders(&self) -> Vec<Seat> {
        self.apnap()
            .into_iter()
            .filter(|&s| self.representative(s) == s)
            .collect()
    }

    pub(super) fn next_priority(&self, seat: Seat) -> Result<Seat> {
        if seats26::melee(self) {
            return seats26::next_priority(self, seat);
        }
        if self.teams26.is_none() {
            return self.next(seat);
        }
        self.player(seat)?;
        let mut leaders = [false; MAX_SEATS];
        for s in self.leaders() {
            leaders[usize::from(s)] = true;
        }
        judge_teams26::successor(&leaders, usize::from(self.representative(seat)))
            .and_then(|i| Seat::try_from(i).ok())
            .ok_or(Stop::InvalidState { reason: "noTeams" })
    }
}

pub(super) fn validate(game: &Game) -> Result<()> {
    let Some(shared) = &game.teams26 else {
        return Ok(());
    };
    for &seat in shared
        .skip_turns
        .iter()
        .chain(&shared.extra_combats)
        .chain(shared.skip_steps.iter().map(|(seat, _)| seat))
    {
        game.player(seat)?;
    }
    let invalid = |reason| Stop::InvalidState { reason };
    if game.variant != Variant::Teams || game.players.len() < 3 {
        return Err(invalid("sharedTeamVariant"));
    }
    let mut seen = BTreeSet::new();
    let mut previous = None;
    for player in &game.players {
        if previous != player.team && !seen.insert(player.team) {
            return Err(invalid("adjacentTeams"));
        }
        previous = player.team;
    }
    if seen.len() < 2 {
        return Err(invalid("sharedTeamCount"));
    }
    if game.outcome.is_none() && game.leaders().len() < 2 {
        return Err(invalid("missingOpposingTeam"));
    }
    if game.giant() {
        if game.players.len() != 4
            || seen.len() != 2
            || !game.same_side(0, 1)
            || !game.same_side(2, 3)
        {
            return Err(invalid("giantPairs"));
        }
        for pair in game.players.as_chunks::<2>().0 {
            if pair[0].life != pair[1].life
                || pair[0].poison != pair[1].poison
                || pair[0].lost != pair[1].lost
            {
                return Err(invalid("giantPool"));
            }
        }
    }
    if [game.active, game.priority]
        .into_iter()
        .chain(game.passed.iter().copied())
        .any(|s| game.representative(s) != s)
    {
        return Err(invalid("teamRepresentative"));
    }
    Ok(())
}

pub(super) fn consume_turn(game: &mut Game, seat: Seat) -> bool {
    let Some(shared) = &game.teams26 else {
        return false;
    };
    let index = shared
        .skip_turns
        .iter()
        .position(|&s| game.same_side(seat, s));
    if let (Some(i), Some(shared)) = (index, &mut game.teams26) {
        shared.skip_turns.remove(i);
        return true;
    }
    false
}

pub(super) fn consume_step(game: &mut Game, step: Step) -> bool {
    let Some(shared) = &game.teams26 else {
        return false;
    };
    let index = shared
        .skip_steps
        .iter()
        .position(|&(s, pending)| pending == step && game.same_side(game.active, s));
    if let (Some(i), Some(shared)) = (index, &mut game.teams26) {
        shared.skip_steps.remove(i);
        return true;
    }
    false
}

pub(super) fn extra_combat(game: &mut Game) -> bool {
    let Some(shared) = &game.teams26 else {
        return false;
    };
    let index = shared
        .extra_combats
        .iter()
        .rposition(|&s| game.same_side(game.active, s));
    if let (Some(i), Some(shared)) = (index, &mut game.teams26) {
        shared.extra_combats.remove(i);
        return true;
    }
    false
}
