use super::{Seat, layers::Modification};
use crate::payments;
use crate::protocol::{play::mana::{Cost, Pool}, state::{Nat, ObjectId}};
use serde::{Deserialize, Serialize};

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

pub(super) struct LockedCost(payments::Cost);

impl LockedCost {
    pub(super) fn pay(&self, available: &Pool, payment: &Pool) -> Option<Pool> {
        payments::pay(&self.0, &available.digits(), &payment.digits()).map(Pool::from_digits)
    }
}

fn options(entries: &[CostOption]) -> Vec<(payments::Amount, payments::Cost)> {
    let mut sorted: Vec<_> = entries.iter().collect();
    sorted.sort_unstable_by_key(|entry| &entry.id);
    sorted.into_iter().map(|entry| (entry.id.0.to_u32_digits(), entry.mana.digits())).collect()
}

impl CastingCosts {
    pub(super) fn lock(&self, selection: &CostSelection) -> Option<LockedCost> {
        // Additional costs are summed before reduction; their order does not affect the cost.
        let mut additional: Vec<_> = selection.additional.iter().collect();
        additional.sort_unstable();
        payments::lock(&payments::Casting {
            normal: self.normal.as_ref().map(Cost::digits),
            alternatives: options(&self.alternatives),
            optional: options(&self.optional_additional),
            required: self.required_additional.iter().map(Cost::digits).collect(),
            increases: self.increases.iter().map(Cost::digits).collect(),
            reduction: self.generic_reduction.0.to_u32_digits(),
            floor: self.minimum_total.0.to_u32_digits(),
            alternative: selection.alternative.as_ref().map(|id| id.0.to_u32_digits()),
            additional: additional.into_iter().map(|id| (id.0.to_u32_digits(), ())).collect(),
        }).map(LockedCost)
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
