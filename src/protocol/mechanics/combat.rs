use super::{Keyword, Seat};
use crate::protocol::state::{Int, Nat, ObjectId};
use num_bigint::{BigInt, BigUint};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub(super) struct Combatant {
    pub(super) object: ObjectId,
    pub(super) controller: Seat,
    pub(super) power: Int,
    pub(super) toughness: Int,
    pub(super) tapped: bool,
    pub(super) summoning_sick: bool,
    pub(super) damage: Nat,
    pub(super) keywords: Vec<Keyword>,
}

impl Combatant {
    fn has(&self, keyword: Keyword) -> bool { self.keywords.contains(&keyword) }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Attack {
    pub(super) attacker: ObjectId,
    pub(super) defender: Seat,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Block {
    blocker: ObjectId,
    attacker: ObjectId,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Engagement {
    attack: Attack,
    blockers: Vec<ObjectId>,
    was_blocked: bool,
    defender_present: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CombatError {
    WrongStep,
    Attackers,
    Blockers,
    Damage,
}

fn find<'a>(board: &'a [Combatant], id: &ObjectId) -> Option<&'a Combatant> {
    board.iter().find(|creature| creature.object == *id)
}

pub(super) fn declare_attackers(
    board: &[Combatant], active: &Seat, opponents: &[Seat], attacks: Vec<Attack>,
) -> Result<(Vec<Engagement>, Vec<ObjectId>), CombatError> {
    let mut seen = HashSet::new();
    let mut taps = Vec::new();
    for attack in &attacks {
        let creature = find(board, &attack.attacker).ok_or(CombatError::Attackers)?;
        if !seen.insert(&attack.attacker) || &attack.defender == active || !opponents.contains(&attack.defender)
            || &creature.controller != active || creature.tapped || creature.has(Keyword::Defender)
            || (creature.summoning_sick && !creature.has(Keyword::Haste))
        {
            return Err(CombatError::Attackers);
        }
        if !creature.has(Keyword::Vigilance) { taps.push(creature.object.clone()); }
    }
    Ok((attacks.into_iter().map(|attack| Engagement {
        attack, blockers: Vec::new(), was_blocked: false, defender_present: true,
    }).collect(), taps))
}

pub(super) fn declare_blockers(
    board: &[Combatant], defender: &Seat, engagements: &mut [Engagement], blocks: &[Block],
) -> Result<(), CombatError> {
    let mut seen = HashSet::new();
    for block in blocks {
        let engagement = engagements.iter().find(|e| e.attack.attacker == block.attacker)
            .ok_or(CombatError::Blockers)?;
        let attacker = find(board, &block.attacker).ok_or(CombatError::Blockers)?;
        let blocker = find(board, &block.blocker).ok_or(CombatError::Blockers)?;
        if !seen.insert(&block.blocker) || &engagement.attack.defender != defender
            || &blocker.controller != defender || blocker.tapped
            || (attacker.has(Keyword::Flying) && !blocker.has(Keyword::Flying) && !blocker.has(Keyword::Reach))
        {
            return Err(CombatError::Blockers);
        }
    }
    for engagement in engagements.iter().filter(|e| &e.attack.defender == defender) {
        if find(board, &engagement.attack.attacker).is_some_and(|c| c.has(Keyword::Menace))
            && blocks.iter().filter(|b| b.attacker == engagement.attack.attacker).count() == 1
        {
            return Err(CombatError::Blockers);
        }
    }
    for engagement in engagements.iter_mut().filter(|e| &e.attack.defender == defender) {
        engagement.blockers = blocks.iter().filter(|b| b.attacker == engagement.attack.attacker)
            .map(|b| b.blocker.clone()).collect();
        engagement.was_blocked = !engagement.blockers.is_empty();
    }
    Ok(())
}

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Victim {
    Player { seat: Seat },
    Creature { object: ObjectId },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Hit {
    pub(super) source: ObjectId,
    pub(super) victim: Victim,
    pub(super) amount: Nat,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(super) enum StrikeStep {
    Single,
    First,
    Second { first_eligible: Vec<ObjectId> },
}

impl StrikeStep {
    fn eligible(&self, creature: &Combatant) -> bool {
        match self {
            Self::Single => true,
            Self::First => creature.has(Keyword::FirstStrike) || creature.has(Keyword::DoubleStrike),
            Self::Second { first_eligible } =>
                !first_eligible.contains(&creature.object) || creature.has(Keyword::DoubleStrike),
        }
    }
}

fn victims(engagements: &[Engagement], creature: &Combatant) -> Vec<Victim> {
    if let Some(attack) = engagements.iter().find(|e| e.attack.attacker == creature.object) {
        let mut legal = Vec::new();
        if attack.defender_present && (!attack.was_blocked || creature.has(Keyword::Trample)) {
            legal.push(Victim::Player { seat: attack.attack.defender.clone() });
        }
        if attack.was_blocked {
            legal.extend(attack.blockers.iter().cloned().map(|object| Victim::Creature { object }));
        }
        legal
    } else {
        engagements.iter().filter(|e| e.blockers.contains(&creature.object))
            .map(|e| Victim::Creature { object: e.attack.attacker.clone() }).collect()
    }
}

fn lethal_is_assigned(board: &[Combatant], batch: &[Hit], id: &ObjectId) -> bool {
    find(board, id).is_some_and(|blocker| {
        let mut total = blocker.damage.0.clone();
        for hit in batch.iter().filter(|hit| matches!(&hit.victim, Victim::Creature { object } if object == id)) {
            if find(board, &hit.source).is_some_and(|c| c.has(Keyword::Deathtouch)) { return true; }
            total += &hit.amount.0;
        }
        blocker.toughness.0 <= BigInt::from(total)
    })
}

pub(super) fn check_damage(
    board: &[Combatant], engagements: &[Engagement], step: &StrikeStep, batch: &[Hit], actor: Option<&Seat>,
) -> Result<(), CombatError> {
    let mut seen = HashSet::new();
    for hit in batch {
        let source = find(board, &hit.source).ok_or(CombatError::Damage)?;
        if !seen.insert((&hit.source, &hit.victim)) || actor.is_some_and(|seat| *seat != source.controller)
            || !step.eligible(source) || hit.amount.0.bits() == 0
            || !victims(engagements, source).contains(&hit.victim)
        {
            return Err(CombatError::Damage);
        }
    }
    for creature in board.iter().filter(|c| actor.is_none_or(|seat| *seat == c.controller)) {
        let legal = victims(engagements, creature);
        let expected = if step.eligible(creature) && !legal.is_empty() {
            creature.power.0.to_biguint().unwrap_or_default()
        } else { BigUint::default() };
        let assigned = || batch.iter().filter(|hit| hit.source == creature.object);
        if assigned().map(|hit| &hit.amount.0).sum::<BigUint>() != expected {
            return Err(CombatError::Damage);
        }
        if assigned().any(|hit| matches!(hit.victim, Victim::Player { .. }))
            && engagements.iter().find(|e| e.attack.attacker == creature.object).is_some_and(|e|
                e.was_blocked && !e.blockers.iter().all(|id| lethal_is_assigned(board, batch, id)))
        {
            return Err(CombatError::Damage);
        }
    }
    Ok(())
}
mod progression;

pub(super) use progression::{Combat, CombatAction, CombatCursor, CombatEvent};
