use super::{BattleTrace, Cursor, Events, Frame, Nat, ObjectId, Pool, Priority, Scenario, ScenarioError,
    Seat, SeatPool, SpellEffect, CostSelection};
use crate::protocol::mechanics::layers::{Effect, Selector};

impl Scenario {
    fn legal_target(&self, effect: &SpellEffect, target: &ObjectId) -> bool {
        match effect {
            SpellEffect::Transform => self.faces.iter().any(|face| face.printed.id == *target),
            SpellEffect::ChangeStats { .. } => self.battle.field.combatants().iter().any(|p| p.object == *target),
        }
    }

    fn available(&self, actor: &Seat) -> Pool {
        self.mana.iter().find(|pool| pool.seat == *actor).map(|pool| pool.available.clone()).unwrap_or_default()
    }

    fn set_mana(&mut self, seat: Seat, available: Pool) {
        self.mana.retain(|pool| pool.seat != seat);
        self.mana.insert(0, SeatPool { seat, available });
    }

    pub(super) fn cast(&mut self, current: Priority, actor: Seat, card: ObjectId, target: ObjectId,
        selection: CostSelection, payment: Pool) -> Events
    {
        let next = current.take_action(&self.seating, &actor).ok_or(ScenarioError::WrongPlayer)?;
        let index = self.hands.iter().position(|spell| spell.object == card && spell.owner == actor)
            .ok_or(ScenarioError::InvalidSpell)?;
        let spell = &self.hands[index];
        if !self.legal_target(&spell.effect, &target) { return Err(ScenarioError::InvalidSpell); }
        let remaining = spell.costs.lock(&selection).and_then(|cost| cost.pay(&self.available(&actor), &payment))
            .ok_or(ScenarioError::Casting)?;
        let spell = self.hands.remove(index);
        let stack_object = self.battle.allocate();
        self.stack.insert(0, Frame::Spell { owner: actor.clone(), card: stack_object.clone(), target, effect: spell.effect });
        self.set_mana(actor.clone(), remaining);
        if let Some((_, count)) = self.hand_counts.iter_mut().find(|(seat, _)| *seat == actor) { *count -= 1; }
        self.cursor = Cursor::Priority { current: next };
        Ok(vec![BattleTrace::SpellCast { hand_object: card, stack_object }])
    }

    pub(super) fn turn_up(&mut self, current: Priority, actor: Seat, object: ObjectId, payment: Pool) -> Events {
        current.take_action(&self.seating, &actor).ok_or(ScenarioError::WrongPlayer)?;
        let available = self.available(&actor);
        let controlled = self.battle.field.evaluated().iter().any(|p| p.object == object && p.controller == actor);
        let entry = self.faces.iter_mut().find(|face| face.printed.id == object).ok_or(ScenarioError::InvalidFace)?;
        let paid = entry.turn_up_cost.as_ref().map(|cost| cost.pay(&available, &payment));
        let remaining = entry.printed.paid_turn_up(controlled, entry.printed.front_permanent(), paid)
            .map_err(|error| match error {
                crate::face_transition::TurnUpError::InvalidFace => ScenarioError::InvalidFace,
                crate::face_transition::TurnUpError::Casting => ScenarioError::Casting,
            })?;
        let face = entry.printed.public_on_battlefield().ok_or(ScenarioError::InvalidFace)?;
        self.set_mana(actor.clone(), remaining);
        let mut events = vec![BattleTrace::TurnedUp { object }];
        events.extend(self.battle.change_facing(face, false));
        events.extend(self.settle());
        self.begin_priority(Some(&actor));
        Ok(events)
    }

    pub(super) fn resolve_top(&mut self) -> Events {
        if self.stack.is_empty() { return Err(ScenarioError::InvalidState); }
        let mut events = match self.stack.remove(0) {
            Frame::Trigger { value } => self.battle.resolve_trigger(value).ok_or(ScenarioError::InvalidState)?,
            Frame::Spell { owner, card, target, effect } => {
                let graveyard_object = self.battle.allocate();
                self.graveyard.insert(0, (owner, graveyard_object.clone()));
                let mut follow = Vec::new();
                let applied = if self.legal_target(&effect, &target) {
                    match effect {
                        SpellEffect::Transform => {
                            let entry = self.faces.iter_mut().find(|f| f.printed.id == target)
                                .ok_or(ScenarioError::InvalidFace)?;
                            if entry.printed.transform_permanent() {
                                let face = entry.printed.public_on_battlefield().ok_or(ScenarioError::InvalidFace)?;
                                follow.push(BattleTrace::Transformed { object: target });
                                follow.extend(self.battle.change_facing(face, false));
                                true
                            } else { false }
                        }
                        SpellEffect::ChangeStats { change } => {
                            let timestamp = Nat(self.battle.field.effects.iter().map(|e| crate::protocol::successor(&e.timestamp.0))
                                .max().unwrap_or_else(|| 1u8.into()));
                            let effect = Effect { id: self.next_effect_id.clone(), timestamp, characteristic_defining: false,
                                source: None, selector: Selector::Object { id: target }, changes: vec![*change] };
                            follow.extend(self.battle.install_effect(effect).ok_or(ScenarioError::InvalidState)?);
                            self.next_effect_id.0 = crate::protocol::successor(&self.next_effect_id.0);
                            true
                        }
                    }
                } else { false };
                let mut events = vec![BattleTrace::SpellResolved { stack_object: card, graveyard_object, applied }];
                events.extend(follow);
                events
            }
        };
        events.extend(self.settle());
        self.begin_priority(None);
        Ok(events)
    }
}
