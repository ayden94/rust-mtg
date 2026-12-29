use super::{Action, ObjectId, Pools, Scenario};
use super::model::DamageMark;
use super::super::state::{Nat, Player};
use serde::Serialize;
use serde_json::json;

pub(super) fn demand(action: &Action) -> Pools {
    let mut result = Pools::default();
    if let Action::Activate { actor, payment, .. } = action {
        match actor {
            Player::P1 => result.p1 = payment.as_ref().clone(),
            Player::P2 => result.p2 = payment.as_ref().clone(),
        }
    }
    result
}

fn add_damage(damage: &mut [DamageMark], id: &ObjectId, extra: &Nat) {
    for mark in damage.iter_mut().filter(|mark| &mark.object == id) {
        mark.amount.0 = Nat::add_values(&mark.amount.0, &extra.0);
    }
}

pub(super) fn split_mana(mana: Pools, payment: &Pools) -> (Pools, Pools) {
    let core = mana.cap(payment);
    let bank = mana.subtract(&core);
    (core, bank)
}

pub(super) fn protected(state: &Scenario) -> bool {
    matches!(state.damage.as_slice(), [mark] if state.permanent(&mark.object)
        .is_some_and(|(_, profile)| profile.indestructible))
}

pub(super) fn split_damage(
    mut damage: Vec<DamageMark>, protected: bool,
) -> (Vec<DamageMark>, Option<DamageMark>) {
    let reserve = match damage.as_mut_slice() {
        [mark] if protected && mark.amount.0.bits() != 0 => {
            let amount = Nat(Nat::subtract_values(&mark.amount.0, &1u8.into()));
            mark.amount.0 = 1u8.into();
            Some(DamageMark { object: mark.object.clone(), amount })
        }
        _ => None,
    };
    (damage, reserve)
}

pub(super) fn restore_damage(mut damage: Vec<DamageMark>, mark: DamageMark) -> Vec<DamageMark> {
    add_damage(&mut damage, &mark.object, &mark.amount);
    damage
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::protocol) enum Growth {
    Mana { delta: Box<Pools> },
    Damage { object: ObjectId, delta: Nat },
}

impl Growth {
    pub(in crate::protocol) fn candidate(before: &Scenario, after: &Scenario) -> Option<Self> {
        let delta = after.mana.subtract(&before.mana);
        if delta != Pools::default() {
            let mana = Self::Mana { delta: Box::new(delta) };
            if json!(mana.jump(before.clone(), &Nat(1u8.into()))) == json!(after) {
                return Some(mana);
            }
        }
        let [old] = before.damage.as_slice() else { return None };
        let [new] = after.damage.as_slice() else { return None };
        if old.amount >= new.amount { return None; }
        let damage = Self::Damage { object: old.object.clone(), delta: Nat(Nat::subtract_values(&new.amount.0, &old.amount.0)) };
        (json!(damage.jump(before.clone(), &Nat(1u8.into()))) == json!(after)).then_some(damage)
    }

    pub(in crate::protocol) fn guard(&self, state: &Scenario, action: &Action) -> bool {
        match self {
            Self::Mana { .. } => demand(action).within(&state.mana),
            Self::Damage { object, .. } => protected(state) && matches!(state.damage.as_slice(),
                [mark] if &mark.object == object && mark.amount.0.bits() != 0),
        }
    }

    pub(in crate::protocol) fn jump(&self, mut state: Scenario, rounds: &Nat) -> Scenario {
        match self {
            Self::Mana { delta } => state.mana = state.mana.plus(&delta.scale(rounds)),
            Self::Damage { object, delta } => add_damage(&mut state.damage, object, &delta.product(&rounds.0)),
        }
        state
    }
}
