mod field;

pub(super) use field::Battlefield;

use super::{Keyword, Seat, combat::{Combat, CombatAction, CombatError, CombatEvent, Combatant, Hit, Victim},
    layers::{Effect, Modification, Permanent, RuleText, TokenSpec}};
use crate::protocol::state::{Int, Nat, ObjectId};
use num_bigint::BigInt;
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
pub(super) struct CombatPlayer {
    pub(super) seat: Seat,
    pub(super) life: Int,
}

#[derive(Clone, Serialize)]
pub(super) struct TokenTrigger {
    pub(super) source: ObjectId,
    pub(super) controller: Seat,
    pub(super) token: TokenSpec,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(super) enum BattleTrace {
    Combat { event: CombatEvent },
    Died { objects: Vec<ObjectId> },
    Lost { seats: Vec<Seat> },
    Queued { triggers: Vec<TokenTrigger> },
    CreatedToken { object: ObjectId, controller: Seat },
    SpellCast { hand_object: ObjectId, stack_object: ObjectId },
    SpellResolved { stack_object: ObjectId, graveyard_object: ObjectId, applied: bool },
    TurnedUp { object: ObjectId },
    Transformed { object: ObjectId },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Battle {
    pub(super) seats: Vec<CombatPlayer>,
    pub(super) field: Battlefield,
    pub(super) combat: Combat,
    pub(super) next_object_id: Nat,
    pub(super) waiting: Vec<TokenTrigger>,
}

impl Battle {
    pub(super) fn allocate(&mut self) -> ObjectId {
        let object = ObjectId(self.next_object_id.clone());
        if let Some(next) = u64::try_from(&self.next_object_id.0).ok().and_then(crate::identity::advance_cursor) {
            self.next_object_id = Nat(next.into());
        } else {
            self.next_object_id.0 = crate::protocol::successor(&self.next_object_id.0);
        }
        object
    }

    fn change_life(&mut self, seat: &Seat, delta: BigInt) {
        if let Some(player) = self.seats.iter_mut().find(|player| player.seat == *seat) {
            let current = crate::protocol::signed(&player.life.0);
            player.life.0 = crate::protocol::bigint(current.calculate(&crate::protocol::signed(&delta), false));
        }
    }

    fn deal(&mut self, board: &[Combatant], hit: &Hit) {
        let source = board.iter().find(|c| c.object == hit.source);
        let amount = BigInt::from(hit.amount.0.clone());
        match &hit.victim {
            Victim::Player { seat } => self.change_life(seat, -&amount),
            Victim::Creature { object } => self.field.update_status(object, |status| {
                status.damage.0 += &hit.amount.0;
                status.dealt_deathtouch |= source.is_some_and(|c| c.keywords.contains(&Keyword::Deathtouch));
            }),
        }
        if let Some(creature) = source.filter(|c| c.keywords.contains(&Keyword::Lifelink)) {
            self.change_life(&creature.controller, amount);
        }
    }

    pub(super) fn advance_combat(&mut self, action: CombatAction) -> Result<Vec<BattleTrace>, CombatError> {
        let board = self.field.combatants();
        let Some(event) = self.combat.advance(&board, action)? else { return Ok(Vec::new()); };
        match &event {
            CombatEvent::TapAttackers { objects } => {
                for id in objects { self.field.update_status(id, |status| status.tapped = true); }
            }
            CombatEvent::DealDamage { batch } => {
                for hit in batch { self.deal(&board, hit); }
            }
        }
        Ok(vec![BattleTrace::Combat { event }])
    }

    fn update_field(&mut self, mut field: Battlefield) {
        let before = self.field.evaluated();
        let after = field.evaluated();
        let changed: Vec<_> = after.iter().filter(|p|
            before.iter().any(|old| old.object == p.object && old.controller != p.controller))
            .map(|p| &p.object).collect();
        for id in &changed { field.update_status(id, |status| status.summoning_sick = true); }
        let removed: Vec<_> = self.combat.participants().filter(|id| changed.contains(id) ||
            !after.iter().any(|p| p.object == **id && p.characteristics.card_types.iter().any(|t| t == "Creature")
                && p.characteristics.power.is_some() && p.characteristics.toughness.is_some()))
            .cloned().collect();
        for id in &removed { self.combat.remove(id); }
        self.field = field;
    }

    fn remove_batch(&mut self, died: &[ObjectId], left: &[Seat]) {
        let mut field = self.field.clone();
        let mut removed = died.to_vec();
        removed.extend(field.printed.iter().filter(|p| left.contains(&p.controller)).map(|p| p.object.clone()));
        field.printed.retain(|p| !removed.contains(&p.object));
        field.status.retain(|p| !removed.contains(&p.object));
        field.face_down.retain(|id| !removed.contains(id));
        field.effects.retain(|effect| !effect.changes.iter().any(|change|
            matches!(change, Modification::SetController { controller } if left.contains(controller))));
        self.update_field(field);
        self.seats.retain(|p| !left.contains(&p.seat));
        self.waiting.retain(|trigger| !left.contains(&trigger.controller));
        for seat in left { self.combat.departure(seat); }
    }

    pub(super) fn departure(&mut self, seat: &Seat) {
        self.remove_batch(&[], std::slice::from_ref(seat));
    }

    fn death_triggers(&self, died: &[ObjectId], lost: &[Seat]) -> Vec<TokenTrigger> {
        let before = self.field.evaluated();
        let victims: Vec<_> = before.iter().filter(|p| died.contains(&p.object)).collect();
        let mut triggered = Vec::new();
        for source in before.iter().filter(|p| !lost.contains(&p.controller)) {
            for RuleText::WhenSubtypeDies { subtype, controlled_only, token } in &source.text {
                for victim in &victims {
                    if victim.characteristics.card_types.iter().any(|kind| kind == "Creature")
                        && victim.characteristics.subtypes.contains(subtype)
                        && (!controlled_only || victim.controller == source.controller)
                    {
                        triggered.push(TokenTrigger { source: source.object.clone(),
                            controller: source.controller.clone(), token: token.clone() });
                    }
                }
            }
        }
        triggered
    }

    pub(super) fn settle_batch(&mut self, lost: Vec<Seat>) -> Vec<BattleTrace> {
        let died: Vec<_> = self.field.combatants().into_iter().filter(|creature| {
            creature.toughness.0 <= BigInt::ZERO || (!creature.keywords.contains(&Keyword::Indestructible)
                && (self.field.status_of(&creature.object).is_some_and(|status| status.dealt_deathtouch)
                    || creature.toughness.0 <= BigInt::from(creature.damage.0.clone())))
        }).map(|creature| creature.object).collect();
        for status in &mut self.field.status { status.dealt_deathtouch = false; }
        if died.is_empty() && lost.is_empty() { return Vec::new(); }
        let triggers = self.death_triggers(&died, &lost);
        self.remove_batch(&died, &lost);
        let mut events = Vec::new();
        if !died.is_empty() { events.push(BattleTrace::Died { objects: died }); }
        if !lost.is_empty() { events.push(BattleTrace::Lost { seats: lost }); }
        if !triggers.is_empty() {
            self.waiting.extend(triggers.iter().cloned());
            events.push(BattleTrace::Queued { triggers });
        }
        events
    }

    pub(super) fn install_effect(&mut self, effect: Effect) -> Option<Vec<BattleTrace>> {
        if effect.changes.is_empty() || self.field.effects.iter().any(|old| old.id == effect.id) {
            return None;
        }
        let mut field = self.field.clone();
        field.effects.push(effect);
        self.update_field(field);
        Some(self.settle_damage())
    }

    pub(super) fn change_facing(&mut self, mut face: Permanent, concealed: bool) -> Vec<BattleTrace> {
        let mut field = self.field.clone();
        let id = face.object.clone();
        if let Some(old) = field.printed.iter_mut().find(|p| p.object == id) {
            face.controller.clone_from(&old.controller);
            *old = face;
        }
        field.face_down.retain(|old| old != &id);
        if concealed { field.face_down.insert(0, id); }
        self.update_field(field);
        self.settle_damage()
    }

    pub(super) fn resolve_trigger(&mut self, trigger: TokenTrigger) -> Option<Vec<BattleTrace>> {
        if self.field.printed.iter().any(|p| p.object.0 >= self.next_object_id) {
            return None;
        }
        let object = self.allocate();
        let token = trigger.token;
        let mut characteristics = crate::protocol::state::Characteristics::permanent(
            token.subtype.clone(), vec!["Creature".to_owned()], Some(token.toughness));
        characteristics.power = Some(token.power);
        characteristics.colors = token.colors;
        characteristics.subtypes.push(token.subtype);
        let mut field = self.field.clone();
        field.printed.push(Permanent { object: object.clone(), controller: trigger.controller.clone(),
            characteristics, keywords: vec![], text: vec![] });
        field.update_status(&object, |status| {
            status.tapped = token.tapped;
            status.summoning_sick = true;
        });
        self.update_field(field);
        self.waiting.clear();
        let mut events = vec![BattleTrace::CreatedToken { object, controller: trigger.controller }];
        events.extend(self.settle_damage());
        Some(events)
    }

    fn settle_damage(&mut self) -> Vec<BattleTrace> {
        let mut events = Vec::new();
        for _ in 0..=self.field.printed.len() {
            let next = self.settle_batch(Vec::new());
            if next.is_empty() { break; }
            events.extend(next);
        }
        events
    }
}

impl BattleTrace {
    pub(super) const fn rules(&self) -> &'static [&'static str] {
        match self {
            Self::Combat { event: CombatEvent::TapAttackers { .. } } => &["508.1f"],
            Self::Combat { event: CombatEvent::DealDamage { .. } } => &["510.1", "510.2"],
            Self::Died { .. } => &["704.3", "704.5f", "704.5g", "704.5h"],
            Self::Lost { .. } => &["104.3a", "704.5a", "800.4a"],
            Self::Queued { .. } => &["603.2", "603.6c", "603.10a"],
            Self::CreatedToken { .. } => &["111.2", "608.2c", "701.7"],
            Self::SpellCast { .. } => &["118.9", "601.2"],
            Self::SpellResolved { .. } => &["608.2b", "608.2c", "608.2n"],
            Self::TurnedUp { .. } => &["116", "708.7", "708.8"],
            Self::Transformed { .. } => &["701.27", "712.15"],
        }
    }
}
