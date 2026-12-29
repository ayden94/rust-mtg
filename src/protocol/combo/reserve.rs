use super::{Action, Cursor, ObjectId, Pools, Scenario};
use super::model::DamageMark;
use super::super::state::{Nat, Player};
use serde::Serialize;
use serde_json::json;

fn demand(action: &Action) -> Pools {
    let mut result = Pools::default();
    if let Action::Activate { actor, payment, .. } = action {
        match actor {
            Player::P1 => result.p1 = payment.as_ref().clone(),
            Player::P2 => result.p2 = payment.as_ref().clone(),
        }
    }
    result
}

fn reserve_mark<'a>(state: &'a Scenario, id: Option<&ObjectId>) -> Option<&'a DamageMark> {
    let [mark] = state.damage.as_slice() else { return None };
    if mark.amount.0.bits() == 0 || id.is_some_and(|id| *id != mark.object) { return None; }
    state.permanent(&mark.object).filter(|(_, p)| p.indestructible).map(|_| mark)
}

fn add_damage(state: &mut Scenario, id: &ObjectId, extra: &Nat) {
    if let Some(mark) = state.damage.iter_mut().find(|mark| &mark.object == id) {
        mark.amount.0 += &extra.0;
    }
}

pub(super) struct Reserve {
    mana: Pools,
    damage: Option<DamageMark>,
}

impl Reserve {
    pub(super) fn prepare(state: &mut Scenario, action: &Action) -> Self {
        let core = state.mana.cap(&demand(action));
        let mana = state.mana.subtract(&core);
        state.mana = core;
        let damage = reserve_mark(state, None).map(|mark| DamageMark {
            object: mark.object.clone(), amount: Nat(&mark.amount.0 - 1u8),
        });
        if let (Some(_), [mark]) = (&damage, state.damage.as_mut_slice()) {
            mark.amount.0 = 1u8.into();
        }
        Self { mana, damage }
    }

    pub(super) fn restore(self, state: &mut Scenario) {
        if !matches!(state.cursor, Cursor::StepEnded) { state.mana = state.mana.plus(&self.mana); }
        if let Some(mark) = self.damage { add_damage(state, &mark.object, &mark.amount); }
    }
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
        let damage = Self::Damage { object: old.object.clone(), delta: Nat(&new.amount.0 - &old.amount.0) };
        (json!(damage.jump(before.clone(), &Nat(1u8.into()))) == json!(after)).then_some(damage)
    }

    pub(in crate::protocol) fn guard(&self, state: &Scenario, action: &Action) -> bool {
        match self {
            Self::Mana { .. } => demand(action).within(&state.mana),
            Self::Damage { object, .. } => reserve_mark(state, Some(object)).is_some(),
        }
    }

    pub(in crate::protocol) fn jump(&self, mut state: Scenario, rounds: &Nat) -> Scenario {
        match self {
            Self::Mana { delta } => state.mana = state.mana.plus(&delta.scale(rounds)),
            Self::Damage { object, delta } => add_damage(&mut state, object, &Nat(&delta.0 * &rounds.0)),
        }
        state
    }
}
