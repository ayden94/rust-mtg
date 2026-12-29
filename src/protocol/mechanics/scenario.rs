mod spells;

use super::{Keyword, Seat, battle::{Battle, BattleTrace, Battlefield, CombatPlayer, TokenTrigger},
    casting::{CostSelection, Spell, SpellEffect}, faces::FacedPermanent,
    combat::{Attack, Block, Combat, CombatAction, CombatCursor, Hit, check_damage},
    layers::Modification, seating::{AfterPass, Outcome, Priority, Seating}};
use crate::protocol::{play::mana::Pool, state::{Nat, ObjectId}};
use num_bigint::BigInt;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Deserialize, Serialize)]
pub(super) struct SeatPool {
    seat: Seat,
    available: Pool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Cursor {
    Declaration,
    AssignDamage { remaining: Vec<Seat>, assigned: Vec<Hit> },
    OrderTriggers { actor: Seat, next_holder: Seat },
    Priority { current: Priority },
    Done,
    GameOver { outcome: Outcome },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
enum Frame {
    Trigger { value: TokenTrigger },
    Spell { owner: Seat, card: ObjectId, target: ObjectId, effect: SpellEffect },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(super) enum Action {
    DeclareAttackers { actor: Seat, attacks: Vec<Attack> },
    DeclareBlockers { actor: Seat, blocks: Vec<Block> },
    AssignDamage { actor: Seat, batch: Vec<Hit> },
    OrderTriggers { actor: Seat, bottom_to_top: Vec<Nat> },
    Pass { actor: Seat },
    Cast { actor: Seat, card: ObjectId, target: ObjectId, selection: CostSelection, payment: Pool },
    TurnFaceUp { actor: Seat, object: ObjectId, payment: Pool },
    Concede { actor: Seat },
}

#[derive(Debug)]
pub(super) enum ScenarioError {
    InvalidState, WrongCursor, WrongPlayer, InvalidChoice, Combat, InvalidSpell, Casting, InvalidFace,
}

type Events = Result<Vec<BattleTrace>, ScenarioError>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Scenario {
    seating: Seating,
    battle: Battle,
    cursor: Cursor,
    stack: Vec<Frame>,
    mana: Vec<SeatPool>,
    graveyard: Vec<(Seat, ObjectId)>,
    hand_counts: Vec<(Seat, usize)>,
    #[serde(skip)]
    hands: Vec<Spell>,
    #[serde(skip)]
    faces: Vec<FacedPermanent>,
    #[serde(skip)]
    next_effect_id: Nat,
}

fn unique<T: std::hash::Hash + Eq>(items: impl Iterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    items.into_iter().all(|item| seen.insert(item))
}

impl Scenario {
    pub(super) fn start(players: Vec<CombatPlayer>, active: Seat, mut field: Battlefield, next_object_id: Nat,
        mana: Vec<SeatPool>, hands: Vec<Spell>, faces: Vec<FacedPermanent>) -> Result<Self, ScenarioError>
    {
        let seating = Seating::new(players.iter().map(|player| player.seat.clone()).collect())
            .ok_or(ScenarioError::InvalidState)?;
        if !field.face_down.is_empty() { return Err(ScenarioError::InvalidState); }
        for face in &faces {
            field.printed.push(face.printed.public_on_battlefield().ok_or(ScenarioError::InvalidFace)?);
            if face.printed.is_concealed() { field.face_down.push(face.printed.id.clone()); }
        }
        let exists = |id: &ObjectId| field.printed.iter().any(|p| p.object == *id);
        if !seating.is_present(&active) || players.iter().any(|player| player.life.0 <= BigInt::ZERO)
            || !unique(field.printed.iter().map(|p| &p.object).chain(hands.iter().map(|spell| &spell.object)))
            || !unique(field.status.iter().map(|status| &status.object))
            || !unique(field.effects.iter().map(|effect| &effect.id))
            || !unique(mana.iter().map(|pool| &pool.seat))
            || field.printed.iter().any(|p| !seating.is_present(&p.controller) || p.object.0 >= next_object_id)
            || field.status.iter().any(|s| !exists(&s.object) || s.dealt_deathtouch)
            || mana.iter().any(|pool| !seating.is_present(&pool.seat))
            || hands.iter().any(|spell| !seating.is_present(&spell.owner) || spell.object.0 >= next_object_id
                || !spell.effect.is_supported())
            || field.effects.iter().any(|effect| effect.changes.is_empty()
                || effect.source.as_ref().is_some_and(|id| !exists(id))
                || effect.changes.iter().any(|c|
                    matches!(c, Modification::SetController { controller } if !seating.is_present(controller))))
            || field.evaluated().iter().any(|p| {
                let characteristics = &p.characteristics;
                characteristics.card_types.iter().any(|kind| kind == "Creature") &&
                    (characteristics.power.is_none() || characteristics.toughness.as_ref().is_none_or(|t|
                        t.0 <= BigInt::ZERO || (!p.keywords.contains(&Keyword::Indestructible) &&
                            field.status_of(&p.object).is_some_and(|s| t.0 <= BigInt::from(s.damage.0.clone())))))
            })
        {
            return Err(ScenarioError::InvalidState);
        }
        let opponents = seating.after(&active).cloned().collect();
        let hand_counts = seating.present().map(|seat|
            (seat.clone(), hands.iter().filter(|spell| spell.owner == *seat).count())).collect();
        let next_effect_id = Nat(field.effects.iter().map(|effect| &effect.id.0 + 1u8)
            .max().unwrap_or_else(|| 1u8.into()));
        Ok(Self { seating, cursor: Cursor::Declaration, stack: vec![], mana, graveyard: vec![], hand_counts,
            hands, faces, next_effect_id,
            battle: Battle { seats: players, field, combat: Combat::new(active, opponents),
                next_object_id, waiting: vec![] } })
    }

    fn order(&self) -> Vec<Seat> { self.seating.apnap(&self.battle.combat.active) }

    fn drop_seats(&mut self, lost: &[Seat]) {
        for seat in lost { self.seating.leave(seat); }
        self.stack.retain(|frame| match frame {
            Frame::Trigger { value } => !lost.contains(&value.controller),
            Frame::Spell { owner, .. } => !lost.contains(owner),
        });
        self.hands.retain(|spell| !lost.contains(&spell.owner));
        self.mana.retain(|pool| !lost.contains(&pool.seat));
        self.graveyard.retain(|(seat, _)| !lost.contains(seat));
        self.hand_counts.retain(|(seat, _)| !lost.contains(seat));
    }

    fn settle(&mut self) -> Vec<BattleTrace> {
        self.remove_absent_faces();
        let mut events = Vec::new();
        let fuel = self.battle.field.printed.len() + self.battle.seats.len() + 1;
        for _ in 0..fuel {
            let lost: Vec<_> = self.battle.seats.iter().filter(|p| p.life.0 <= BigInt::ZERO)
                .map(|p| p.seat.clone()).collect();
            self.drop_seats(&lost);
            let mut traces = self.battle.settle_batch(lost);
            self.remove_absent_faces();
            if let Some(outcome) = self.seating.outcome() {
                self.cursor = Cursor::GameOver { outcome };
                self.battle.waiting.clear();
                traces.retain(|event| !matches!(event, BattleTrace::Queued { .. }));
                events.extend(traces);
                break;
            }
            if traces.is_empty() { break; }
            events.extend(traces);
        }
        events
    }

    fn remove_absent_faces(&mut self) {
        self.faces.retain(|face| self.battle.field.printed.iter().any(|p| p.object == face.printed.id));
    }

    fn enqueue(&mut self, actor: &Seat, triggers: Vec<TokenTrigger>) {
        self.battle.waiting.retain(|trigger| &trigger.controller != actor);
        self.stack.splice(0..0, triggers.into_iter().map(|value| Frame::Trigger { value }));
    }

    fn begin_priority(&mut self, requested: Option<&Seat>) {
        if matches!(self.cursor, Cursor::GameOver { .. }) { return; }
        let order = self.order();
        let holder = match requested {
            None => order.first().cloned(),
            Some(seat) if self.seating.is_present(seat) => Some(seat.clone()),
            Some(seat) => self.seating.after(seat).next().cloned(),
        };
        let Some(holder) = holder else {
            if let Some(outcome) = self.seating.outcome() { self.cursor = Cursor::GameOver { outcome }; }
            return;
        };
        for actor in order {
            let mut pending = self.battle.waiting.iter().filter(|tr| tr.controller == actor);
            if let Some(first) = pending.next() {
                if pending.next().is_some() {
                    self.cursor = Cursor::OrderTriggers { actor, next_holder: holder };
                    return;
                }
                self.enqueue(&actor, vec![first.clone()]);
            }
        }
        self.cursor = Cursor::Priority { current: Priority::new(holder) };
    }

    fn declare(&mut self, action: CombatAction) -> Events {
        let mut events = self.battle.advance_combat(action).map_err(|_| ScenarioError::Combat)?;
        events.extend(self.settle());
        if matches!(self.battle.combat.cursor, CombatCursor::AfterAttackers | CombatCursor::AfterBlockers
            | CombatCursor::AfterDamage { .. }) { self.begin_priority(None); }
        Ok(events)
    }

    fn end_priority(&mut self) -> Events {
        self.mana.clear();
        if matches!(self.battle.combat.cursor, CombatCursor::EndCombat) {
            self.battle.combat.clear_participants();
            self.cursor = Cursor::Done;
            return Ok(Vec::new());
        }
        let mut events = self.battle.advance_combat(CombatAction::EndPriority).map_err(|_| ScenarioError::Combat)?;
        events.extend(self.settle());
        match self.battle.combat.cursor {
            CombatCursor::AfterBlockers | CombatCursor::EndCombat => self.begin_priority(None),
            CombatCursor::Damage { .. } => self.cursor = Cursor::AssignDamage { remaining: self.order(), assigned: vec![] },
            _ => self.cursor = Cursor::Declaration,
        }
        Ok(events)
    }

    fn concede(&mut self, cursor: Cursor, actor: Seat) -> Events {
        if !self.seating.is_present(&actor) { return Err(ScenarioError::WrongPlayer); }
        self.battle.departure(&actor);
        self.remove_absent_faces();
        self.drop_seats(std::slice::from_ref(&actor));
        let mut events = vec![BattleTrace::Lost { seats: vec![actor.clone()] }];
        if let Some(outcome) = self.seating.outcome() {
            self.cursor = Cursor::GameOver { outcome };
            return Ok(events);
        }
        events.extend(self.settle());
        if matches!(self.cursor, Cursor::GameOver { .. }) { return Ok(events); }
        match cursor {
            Cursor::Priority { current } => {
                let current = current.on_departure(&self.seating).ok_or(ScenarioError::InvalidState)?;
                if self.battle.waiting.is_empty() { self.cursor = Cursor::Priority { current }; }
                else { self.begin_priority(Some(&current.holder)); }
            }
            Cursor::OrderTriggers { actor: ordering, next_holder } if actor == ordering => {
                self.begin_priority(Some(&next_holder));
            }
            Cursor::AssignDamage { .. } => {
                self.cursor = Cursor::AssignDamage { remaining: self.order(), assigned: vec![] };
            }
            Cursor::Declaration if matches!(self.battle.combat.cursor, CombatCursor::AfterBlockers) => {
                self.begin_priority(None);
            }
            Cursor::Declaration if matches!(self.battle.combat.cursor, CombatCursor::Attackers)
                && actor == self.battle.combat.active =>
            {
                self.battle.combat.cursor = CombatCursor::EndCombat;
                self.begin_priority(None);
            }
            remaining => self.cursor = remaining,
        }
        Ok(events)
    }

    pub(super) fn act(&mut self, action: Action) -> Events {
        let cursor = std::mem::replace(&mut self.cursor, Cursor::Declaration);
        match (cursor, action) {
            (Cursor::Done | Cursor::GameOver { .. }, _) => Err(ScenarioError::WrongCursor),
            (cursor, Action::Concede { actor }) => self.concede(cursor, actor),
            (Cursor::Declaration, Action::DeclareAttackers { actor, attacks }) =>
                self.declare(CombatAction::Attack { actor, attacks }),
            (Cursor::Declaration, Action::DeclareBlockers { actor, blocks }) =>
                self.declare(CombatAction::Block { actor, blocks }),
            (Cursor::Priority { current }, Action::Pass { actor }) =>
                match current.pass(&self.seating, &actor, self.stack.is_empty()).ok_or(ScenarioError::WrongPlayer)? {
                    AfterPass::HandOff(current) => {
                        self.cursor = Cursor::Priority { current };
                        Ok(vec![])
                    }
                    AfterPass::EndStep => self.end_priority(),
                    AfterPass::ResolveTop => self.resolve_top(),
                },
            (Cursor::Priority { current }, Action::Cast { actor, card, target, selection, payment }) =>
                self.cast(current, actor, card, target, selection, payment),
            (Cursor::Priority { current }, Action::TurnFaceUp { actor, object, payment }) =>
                self.turn_up(current, actor, object, payment),
            (Cursor::AssignDamage { mut remaining, mut assigned }, Action::AssignDamage { actor, batch }) => {
                if remaining.first() != Some(&actor) { return Err(ScenarioError::WrongPlayer); }
                let CombatCursor::Damage { step } = &self.battle.combat.cursor else {
                    return Err(ScenarioError::InvalidState);
                };
                check_damage(&self.battle.field.combatants(), self.battle.combat.engagements(), step, &batch, Some(&actor))
                    .map_err(|_| ScenarioError::Combat)?;
                assigned.extend(batch);
                remaining.remove(0);
                if remaining.is_empty() { self.declare(CombatAction::Assign { batch: assigned }) }
                else {
                    self.cursor = Cursor::AssignDamage { remaining, assigned };
                    Ok(vec![])
                }
            }
            (Cursor::OrderTriggers { actor: ordering, next_holder }, Action::OrderTriggers { actor, bottom_to_top }) => {
                if actor != ordering { return Err(ScenarioError::WrongPlayer); }
                let choices: Vec<_> = self.battle.waiting.iter().filter(|trigger| trigger.controller == actor).collect();
                if choices.len() != bottom_to_top.len() || !unique(bottom_to_top.iter()) {
                    return Err(ScenarioError::InvalidChoice);
                }
                let frames = bottom_to_top.into_iter().rev().map(|index|
                    usize::try_from(&index.0).ok().and_then(|i| choices.get(i).map(|tr| (*tr).clone()))
                ).collect::<Option<_>>().ok_or(ScenarioError::InvalidChoice)?;
                self.enqueue(&actor, frames);
                self.begin_priority(Some(&next_holder));
                Ok(vec![])
            }
            _ => Err(ScenarioError::WrongCursor),
        }
    }
}
