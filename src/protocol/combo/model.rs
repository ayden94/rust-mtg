use super::super::{
    play::{mana::{Cost, ManaKind, Pools}, model::{Effect as LifeEffect, TurnStep}},
    state::{CardId, Counter, GameObject, Int, Nat, ObjectId, Player, State, Zone},
};
use num_bigint::BigInt;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Artifact, Creature, Enchantment, Land,
}

impl Kind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Artifact => "Artifact",
            Self::Creature => "Creature",
            Self::Enchantment => "Enchantment",
            Self::Land => "Land",
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum PlayerRef {
    Controller,
    Opponent,
    Fixed { player: Player },
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum ObjectRef { Source, Target }

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Recipient {
    Player { r#ref: PlayerRef },
    Permanent { r#ref: ObjectRef },
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum CounterKind { PlusOne, MinusOne }

impl CounterKind {
    pub(super) fn label(self) -> &'static str {
        match self { Self::PlusOne => "+1/+1", Self::MinusOne => "-1/-1" }
    }

    pub(super) fn count(self, object: &GameObject) -> Nat {
        object.counters.iter().find(|counter| counter.kind == self.label())
            .map_or_else(Nat::default, |counter| counter.amount.clone())
    }
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Destination { Battlefield, OwnerGraveyard, OwnerHand, Exile }

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum MoveCause { Effect, Sacrifice, Destroy, StateBased }

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Effect {
    AddMana { player: PlayerRef, mana: ManaKind, amount: Nat },
    Tap { object: ObjectRef },
    Untap { object: ObjectRef },
    PutCounters { object: ObjectRef, kind: CounterKind, amount: Nat },
    RemoveCounters { object: ObjectRef, kind: CounterKind, amount: Nat },
    Move { object: ObjectRef, destination: Destination },
    Sacrifice { object: ObjectRef },
    Destroy { object: ObjectRef },
    Life { player: PlayerRef, effect: LifeEffect },
    CreateToken { definition: String },
    Damage { recipient: Recipient, amount: Nat },
    RepeatDamage { recipient: Recipient },
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Condition {
    Always,
    OnBattlefield { object: ObjectRef },
    IsTapped { object: ObjectRef },
    HasCounters { object: ObjectRef, kind: CounterKind, #[serde(rename = "atLeast")] at_least: Nat },
    LifeAtLeast { player: PlayerRef, amount: Nat },
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Instruction {
    pub(super) effect: Effect,
    pub(super) condition: Condition,
    pub(super) optional: bool,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct ActivationCost {
    pub(super) mana: Cost,
    pub(super) tap: bool,
    pub(super) sacrifice: bool,
    pub(super) counters: Option<(CounterKind, Nat)>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum TargetRule {
    None,
    Permanent { kinds: Vec<Kind> },
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Activated {
    pub(super) effects: Vec<Instruction>,
    pub(super) cost: ActivationCost,
    pub(super) target: TargetRule,
}

impl Activated {
    pub(super) fn is_mana(&self) -> bool {
        matches!(self.target, TargetRule::None) && matches!(self.effects.as_slice(),
            [Instruction { effect: Effect::AddMana { player: PlayerRef::Controller, .. },
                condition: Condition::Always, optional: false }])
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Replacement {
    IncreaseTappedMana { #[serde(rename = "extraCopies")] extra_copies: Nat },
    FewerCreatureCounters { kind: CounterKind, amount: Nat },
    RedirectControllerDamageToEnchanted,
    PreventDamageToController,
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum TriggerPattern { DamageToSource, SourceDies, OtherCreatureEnters }

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Trigger {
    pub(super) event: TriggerPattern,
    pub(super) effects: Vec<Instruction>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Profile {
    pub(super) definition_id: String,
    pub(super) kinds: Vec<Kind>,
    pub(super) base_toughness: Option<Int>,
    pub(super) indestructible: bool,
    pub(super) token: bool,
    pub(super) enchanted: Option<ObjectId>,
    pub(super) activated: Vec<Activated>,
    pub(super) triggered: Vec<Trigger>,
    pub(super) replacements: Vec<Replacement>,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Context {
    pub(super) source: ObjectId,
    pub(super) controller: Player,
    pub(super) target: Option<ObjectId>,
    pub(super) event_amount: Nat,
    pub(super) death: Option<DeathOrigin>,
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct DeathOrigin {
    pub(super) graveyard_object: ObjectId,
    pub(super) card: CardId,
    pub(super) counters: Vec<Counter>,
}

impl Context {
    pub(super) fn player(&self, player: PlayerRef) -> Player {
        match player {
            PlayerRef::Controller => self.controller,
            PlayerRef::Opponent => self.controller.other(),
            PlayerRef::Fixed { player } => player,
        }
    }

    pub(super) fn object(&self, object: ObjectRef) -> Option<&ObjectId> {
        match object {
            ObjectRef::Source => Some(&self.source),
            ObjectRef::Target => self.target.as_ref(),
        }
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Origin {
    Activated { definition: String, index: Nat },
    Triggered { definition: String, index: Nat },
}

impl Origin {
    pub(super) fn definition(&self) -> &str {
        match self { Self::Activated { definition, .. } | Self::Triggered { definition, .. } => definition }
    }
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct Frame {
    pub(super) origin: Origin,
    pub(super) context: Context,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Event {
    Mana { player: Player, kind: ManaKind, amount: Nat, source: Option<ObjectId> },
    Tapped { object: ObjectId, tap: bool },
    Counters { object: ObjectId, kind: CounterKind, amount: Nat, remove: bool },
    Move { object: ObjectId, destination: Destination, controller: Player, cause: MoveCause },
    Life { player: Player, effect: LifeEffect },
    Token { controller: Player, definition: String },
    Damage { source: ObjectId, victim: Victim, amount: Nat },
    None,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Victim {
    Player { id: Player },
    Permanent { id: ObjectId },
}

#[derive(Clone, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::protocol) struct RuleRef {
    pub(super) source: ObjectId,
    pub(super) index: Nat,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(super) enum Task {
    Execute { frame: Frame, instruction: Nat, tapped_for_mana: bool },
    Propose { event: Event, applied: Vec<RuleRef> },
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Continuation {
    pub(super) priority: Player,
    pub(super) passed: bool,
    pub(super) tasks: Vec<Task>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Input {
    Replacement { actor: Player, options: Vec<RuleRef> },
    OrderTriggers { actor: Player, count: Nat },
    Optional { actor: Player, frame: Box<Frame>, instruction: Nat },
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Cursor {
    Priority { player: Player, passed: bool },
    Automatic { next: Continuation },
    Choose { input: Input, next: Continuation },
    StepEnded,
    GameOver { outcome: Outcome },
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Outcome { Winner { player: Player }, Draw }

impl Cursor {
    pub(super) fn status(&self) -> &'static str {
        match self {
            Self::Priority { .. } => "inputRequired",
            Self::Automatic { .. } => "suspended",
            Self::Choose { .. } => "choiceRequired",
            Self::StepEnded => "stepEnded",
            Self::GameOver { .. } => "gameOver",
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::protocol) struct Scenario {
    pub(super) game: State,
    pub(super) active: Player,
    pub(super) step: TurnStep,
    pub(super) cursor: Cursor,
    pub(super) catalog: Vec<Profile>,
    pub(super) next_card_id: Nat,
    pub(super) mana: Pools,
    pub(super) tapped: Vec<ObjectId>,
    pub(super) summoning_sick: Vec<ObjectId>,
    pub(super) damage: Vec<DamageMark>,
    pub(super) stack: Vec<Frame>,
    pub(super) waiting: Vec<Frame>,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct DamageMark { pub(super) object: ObjectId, pub(super) amount: Nat }

impl Scenario {
    pub(super) fn profile(&self, id: &str) -> Option<&Profile> {
        self.catalog.iter().find(|profile| profile.definition_id == id)
    }

    pub(super) fn permanent(&self, id: &ObjectId) -> Option<(&GameObject, &Profile)> {
        let object = self.game.objects.iter().find(|o| &o.id == id && o.zone == Zone::Battlefield)?;
        Some((object, self.profile(&object.card.definition_id)?))
    }

    pub(super) fn creature(&self, id: &ObjectId) -> bool {
        self.permanent(id).is_some_and(|(_, p)| p.kinds.contains(&Kind::Creature))
    }

    pub(super) fn ability(&self, frame: &Frame) -> Option<&Activated> {
        let Origin::Activated { definition, index } = &frame.origin else { return None };
        self.profile(definition)?.activated.get(usize::try_from(&index.0).ok()?)
    }

    pub(super) fn program(&self, frame: &Frame) -> Option<&[Instruction]> {
        match &frame.origin {
            Origin::Activated { .. } => Some(&self.ability(frame)?.effects),
            Origin::Triggered { definition, index } => Some(&self.profile(definition)?.triggered
                .get(usize::try_from(&index.0).ok()?)?.effects),
        }
    }

    pub(super) fn target_rule(&self, frame: &Frame) -> Option<&TargetRule> {
        match frame.origin {
            Origin::Activated { .. } => Some(&self.ability(frame)?.target),
            Origin::Triggered { .. } => Some(&TargetRule::None),
        }
    }

    pub(super) fn marked(&self, id: &ObjectId) -> Nat {
        self.damage.iter().find(|mark| mark.object == *id)
            .map_or_else(Nat::default, |mark| mark.amount.clone())
    }

    pub(super) fn outcome(&self) -> Option<Outcome> {
        use crate::progression::{settle_losses, Outcome as ProvenOutcome};
        let one = self.game.life.player_one_life.0.sign() != num_bigint::Sign::Plus;
        let two = self.game.life.player_two_life.0.sign() != num_bigint::Sign::Plus;
        settle_losses(one, two).map(|outcome| match outcome {
            ProvenOutcome::Winner(player) => Outcome::Winner {
                player: super::super::play::model::wire_player(player),
            },
            ProvenOutcome::Draw => Outcome::Draw,
        })
    }

    pub(super) fn condition(&self, ctx: &Context, condition: &Condition) -> bool {
        match condition {
            Condition::Always => true,
            Condition::OnBattlefield { object } => ctx.object(*object)
                .is_some_and(|id| self.permanent(id).is_some()),
            Condition::IsTapped { object } => ctx.object(*object)
                .is_some_and(|id| self.tapped.contains(id)),
            Condition::HasCounters { object, kind, at_least } => {
                let last_known = match (object, &ctx.death) {
                    (ObjectRef::Source, Some(death)) => Some(death.counters.as_slice()),
                    _ => ctx.object(*object).and_then(|id| self.permanent(id))
                        .map(|(permanent, _)| permanent.counters.as_slice()),
                };
                last_known.is_some_and(|counters| counters.iter()
                    .find(|counter| counter.kind == kind.label())
                    .map_or(at_least.0.bits() == 0, |counter| counter.amount >= *at_least))
            }
            Condition::LifeAtLeast { player, amount } => {
                let value = match ctx.player(*player) {
                    Player::P1 => &self.game.life.player_one_life.0,
                    Player::P2 => &self.game.life.player_two_life.0,
                };
                *value >= BigInt::from(amount.0.clone())
            }
        }
    }
}

impl TargetRule {
    pub(super) fn accepts(&self, state: &Scenario, id: Option<&ObjectId>) -> bool {
        match (self, id) {
            (Self::None, None) => true,
            (Self::Permanent { kinds }, Some(id)) => state.permanent(id)
                .is_some_and(|(_, profile)| kinds.iter().any(|kind| profile.kinds.contains(kind))),
            _ => false,
        }
    }
}
