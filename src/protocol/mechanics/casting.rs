use super::{Seat, layers::Modification};
use crate::protocol::{play::mana::Cost, state::{Nat, ObjectId}};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Deserialize)]
struct CostOption {
    id: Nat,
    mana: Cost,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct CastingCosts {
    normal: Option<Cost>,
    alternatives: Vec<CostOption>,
    optional_additional: Vec<CostOption>,
    required_additional: Vec<Cost>,
    increases: Vec<Cost>,
    generic_reduction: Nat,
    minimum_total: Nat,
}

#[derive(Deserialize)]
pub(super) struct CostSelection {
    alternative: Option<Nat>,
    additional: Vec<Nat>,
}

impl CastingCosts {
    pub(super) fn lock(&self, selection: &CostSelection) -> Option<Cost> {
        let unique = |options: &[CostOption]| options.iter().map(|c| &c.id).collect::<HashSet<_>>().len() == options.len();
        if !unique(&self.alternatives) || !unique(&self.optional_additional)
            || selection.additional.iter().collect::<HashSet<_>>().len() != selection.additional.len()
        {
            return None;
        }
        let mut total = match &selection.alternative {
            None => self.normal.as_ref()?,
            Some(id) => &self.alternatives.iter().find(|option| option.id == *id)?.mana,
        }.clone();
        for extra in &self.required_additional { total.add(extra); }
        for id in &selection.additional {
            total.add(&self.optional_additional.iter().find(|option| option.id == *id)?.mana);
        }
        for increase in &self.increases { total.add(increase); }
        total.adjust_generic(&self.generic_reduction, &self.minimum_total);
        Some(total)
    }
}

#[derive(Deserialize)]
pub(super) struct Spell {
    pub(super) object: ObjectId,
    pub(super) owner: Seat,
    pub(super) costs: CastingCosts,
    pub(super) effect: SpellEffect,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum SpellEffect {
    ChangeStats { change: Box<Modification> },
    Transform,
}

impl SpellEffect {
    pub(super) fn is_supported(&self) -> bool {
        match self {
            Self::Transform => true,
            Self::ChangeStats { change } => matches!(change.as_ref(),
                Modification::SetStats { .. } | Modification::AdjustStats { .. }),
        }
    }
}
