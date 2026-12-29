use super::{Combatant, Effect, Modification, Nat, ObjectId, Permanent};
use crate::protocol::mechanics::layers::{Selector, evaluate};
use serde::{Deserialize, Serialize};

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::protocol::mechanics) struct PermanentStatus {
    pub(in crate::protocol::mechanics) object: ObjectId,
    pub(in crate::protocol::mechanics) tapped: bool,
    pub(in crate::protocol::mechanics) summoning_sick: bool,
    pub(in crate::protocol::mechanics) damage: Nat,
    pub(in crate::protocol::mechanics) dealt_deathtouch: bool,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::protocol::mechanics) struct Battlefield {
    pub(in crate::protocol::mechanics) printed: Vec<Permanent>,
    pub(in crate::protocol::mechanics) effects: Vec<Effect>,
    pub(in crate::protocol::mechanics) status: Vec<PermanentStatus>,
    pub(in crate::protocol::mechanics) face_down: Vec<ObjectId>,
}

impl Battlefield {
    pub(in crate::protocol::mechanics) fn status_of(&self, id: &ObjectId) -> Option<&PermanentStatus> {
        self.status.iter().find(|status| status.object == *id)
    }

    pub(in crate::protocol::mechanics) fn update_status(&mut self, id: &ObjectId, update: impl FnOnce(&mut PermanentStatus)) {
        let mut status = if let Some(index) = self.status.iter().position(|status| status.object == *id) {
            self.status.remove(index)
        } else {
            PermanentStatus { object: id.clone(), tapped: false, summoning_sick: false,
                damage: Nat::default(), dealt_deathtouch: false }
        };
        update(&mut status);
        self.status.insert(0, status);
    }

    pub(in crate::protocol::mechanics) fn evaluated(&self) -> Vec<Permanent> {
        if self.face_down.is_empty() { return evaluate(&self.printed, &self.effects); }
        let mut effects = self.effects.clone();
        let mut next = effects.iter().map(|effect| (&effect.id.0).max(&effect.timestamp.0) + 1u8)
            .max().unwrap_or_else(|| 1u8.into());
        for p in self.printed.iter().filter(|p| self.face_down.contains(&p.object)) {
            effects.push(Effect {
                id: Nat(next.clone()), timestamp: Nat(next.clone()), characteristic_defining: false,
                source: None, selector: Selector::Object { id: p.object.clone() },
                changes: vec![Modification::FaceDown { characteristics: p.characteristics.clone(),
                    keywords: p.keywords.clone(), text: p.text.clone() }],
            });
            next += 1u8;
        }
        evaluate(&self.printed, &effects)
    }

    pub(in crate::protocol::mechanics) fn combatants(&self) -> Vec<Combatant> {
        self.evaluated().into_iter().filter_map(|p| {
            if !p.characteristics.card_types.iter().any(|kind| kind == "Creature") { return None; }
            let status = self.status_of(&p.object);
            Some(Combatant {
                controller: p.controller, object: p.object.clone(),
                power: p.characteristics.power?, toughness: p.characteristics.toughness?,
                tapped: status.is_some_and(|s| s.tapped), summoning_sick: status.is_some_and(|s| s.summoning_sick),
                damage: status.map(|s| s.damage.clone()).unwrap_or_default(), keywords: p.keywords,
            })
        }).collect()
    }
}
