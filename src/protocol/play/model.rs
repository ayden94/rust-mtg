use super::{mana::{Cost, ManaKind, Pools}, Nat, ObjectId, Player, State, Zone};
use crate::{life, progression};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

macro_rules! steps {
    ($($step:ident),+) => {
        #[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
        #[serde(rename_all = "camelCase")]
        pub(in crate::protocol) enum TurnStep { $($step),+ }
        impl TurnStep {
            pub(super) fn advance(self, first: bool) -> Self {
                let core = match self { $(Self::$step => progression::Step::$step),+ };
                match progression::next_step(core, first) { $(progression::Step::$step => Self::$step),+ }
            }
        }
    };
}

steps!(Untap, Upkeep, Draw, PrecombatMain, BeginningCombat, DeclareAttackers,
    EndCombat, PostcombatMain, EndStep, Cleanup);

impl TurnStep {
    pub(super) fn is_main(self) -> bool {
        matches!(self, Self::PrecombatMain | Self::PostcombatMain)
    }

    pub(in crate::protocol) fn has_priority(self) -> bool {
        !matches!(self, Self::Untap | Self::Cleanup)
    }
}

pub(in crate::protocol) fn proof_player(player: Player) -> life::Player {
    match player {
        Player::P1 => life::Player::One,
        Player::P2 => life::Player::Two,
    }
}

pub(in crate::protocol) fn wire_player(player: life::Player) -> Player {
    match player {
        life::Player::One => Player::P1,
        life::Player::Two => Player::P2,
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Turn {
    pub(super) number: Nat,
    pub(super) active: Player,
    pub(super) step: TurnStep,
    pub(super) land_played: bool,
}

impl Turn {
    pub(super) fn is_first(&self) -> bool { self.number.0 == 1u8.into() }
}

#[derive(Clone, Copy, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(super) enum Outcome {
    Winner { player: Player },
    Draw,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(super) enum Cursor {
    BeginStep,
    CheckSba { player: Player, passed: bool },
    Priority { player: Player, passed: bool },
    ResolveTop,
    ChooseCast { player: Player, source: ObjectId, passed: bool },
    ChooseDiscard { player: Player, count: Nat },
    FinishCleanup,
    GameOver { outcome: Outcome },
}

impl Cursor {
    pub(super) fn status(&self) -> &'static str {
        match self {
            Self::BeginStep | Self::CheckSba { .. } | Self::ResolveTop | Self::FinishCleanup => "suspended",
            Self::Priority { .. } => "inputRequired",
            Self::ChooseCast { .. } | Self::ChooseDiscard { .. } => "choiceRequired",
            Self::GameOver { .. } => "gameOver",
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Speed { Instant, Sorcery }

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Target { None, Player, Opponent }

impl Target {
    pub(super) fn accepts(self, actor: Player, chosen: Option<Player>) -> bool {
        match (self, chosen) {
            (Self::None, None) | (Self::Player, Some(_)) => true,
            (Self::Opponent, Some(player)) => actor != player,
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Recipient { Controller, Target }

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(in crate::protocol) enum Effect {
    GainLife { amount: Nat },
    LoseLife { amount: Nat },
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Instruction {
    pub(super) recipient: Recipient,
    pub(super) effect: Effect,
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Spell {
    pub(super) speed: Speed,
    pub(super) cost: Cost,
    pub(super) target: Target,
    pub(super) instructions: Vec<Instruction>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(super) enum Profile {
    BasicLand { mana: ManaKind },
    LifeSpell { spell: Spell },
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::protocol) struct Entry {
    definition_id: String,
    profile: Profile,
}

impl Entry {
    pub(in crate::protocol) fn basic_land(definition_id: String, mana: ManaKind) -> Self {
        Self { definition_id, profile: Profile::BasicLand { mana } }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct StackEntry {
    pub(super) object: ObjectId,
    pub(super) target: Option<Player>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Snapshot {
    pub(super) game: State,
    pub(super) turn: Turn,
    pub(super) cursor: Cursor,
    catalog: Vec<Entry>,
    pub(super) mana: Pools,
    pub(super) tapped: Vec<ObjectId>,
    pub(super) stack: Vec<StackEntry>,
    pub(super) failed_draw: Option<Player>,
}

impl Snapshot {
    pub(super) fn profile(&self, id: &str) -> Option<&Profile> {
        self.catalog.iter().find(|entry| entry.definition_id == id).map(|entry| &entry.profile)
    }

    pub(super) fn spell_to_cast(&self, player: Player, source: &ObjectId) -> Option<&Spell> {
        let object = self.game.objects.iter().find(|object| &object.id == source)?;
        let Profile::LifeSpell { spell } = self.profile(&object.card.definition_id)? else { return None };
        let sorcery_timing = self.turn.active == player && self.turn.step.is_main() && self.stack.is_empty();
        (object.zone == Zone::Hand { player }
            && (matches!(spell.speed, Speed::Instant) || sorcery_timing)).then_some(spell)
    }

    pub(super) fn excess_hand(&self) -> usize {
        let hand = Zone::Hand { player: self.turn.active };
        self.game.objects.iter().filter(|object| object.zone == hand).count().saturating_sub(7)
    }

    pub(super) fn outcome(&self) -> Option<Outcome> {
        let one = self.game.life.player_one_life.0.sign() != num_bigint::Sign::Plus
            || self.failed_draw == Some(Player::P1);
        let two = self.game.life.player_two_life.0.sign() != num_bigint::Sign::Plus
            || self.failed_draw == Some(Player::P2);
        progression::settle_losses(one, two).map(|outcome| match outcome {
            progression::Outcome::Winner(player) => Outcome::Winner { player: wire_player(player) },
            progression::Outcome::Draw => Outcome::Draw,
        })
    }

    fn valid_cursor(&self) -> bool {
        let live = self.outcome().is_none();
        let no_stack = self.stack.is_empty();
        let priority_step = self.turn.step.has_priority();
        let cleanup = self.turn.step == TurnStep::Cleanup && no_stack && self.mana == Pools::default();
        match &self.cursor {
            Cursor::BeginStep => no_stack && live && self.mana == Pools::default(),
            Cursor::CheckSba { .. } => priority_step,
            Cursor::Priority { .. } => priority_step && live,
            Cursor::ResolveTop => priority_step && !no_stack && live,
            Cursor::ChooseCast { player, source, .. } =>
                priority_step && live && self.spell_to_cast(*player, source).is_some(),
            Cursor::ChooseDiscard { player, count } =>
                cleanup && live && *player == self.turn.active && self.excess_hand() > 0
                    && count.0 == self.excess_hand().into(),
            Cursor::FinishCleanup => cleanup && self.excess_hand() == 0,
            Cursor::GameOver { outcome } => self.outcome() == Some(*outcome),
        }
    }

    fn valid_failed_draw(&self) -> bool {
        self.failed_draw.is_none_or(|player| {
            player == self.turn.active && self.turn.step == TurnStep::Draw
                && !self.game.objects.iter().any(|object| object.zone == Zone::Library { player })
                && self.stack.is_empty() && self.mana == Pools::default()
                && match self.cursor {
                    Cursor::CheckSba { player: holder, passed: false } => holder == player,
                    Cursor::GameOver { outcome } => self.outcome() == Some(outcome),
                    _ => false,
                }
        })
    }

    pub(super) fn valid(&self) -> bool {
        super::super::zones::valid(&self.game) && self.turn.number.0.bits() != 0
            && !(self.turn.is_first() && self.turn.step == TurnStep::Draw)
            && distinct(self.catalog.iter().map(|entry| &entry.definition_id))
            && self.catalog.iter().all(|entry| !entry.definition_id.is_empty() && match &entry.profile {
                Profile::BasicLand { .. } => true,
                Profile::LifeSpell { spell } => !spell.instructions.is_empty()
                    && spell.instructions.iter().any(|i| matches!(i.recipient, Recipient::Target))
                        == !matches!(spell.target, Target::None),
            })
            && self.game.objects.iter().all(|object| {
                let types = object.card.characteristics.card_types.as_slice();
                object.counters.is_empty() && match self.profile(&object.card.definition_id) {
                    Some(Profile::BasicLand { .. }) => types == ["Land"] && object.zone != Zone::Stack,
                    Some(Profile::LifeSpell { spell }) => object.zone != Zone::Battlefield
                        && types == [match spell.speed { Speed::Instant => "Instant", Speed::Sorcery => "Sorcery" }],
                    None => false,
                }
            })
            && distinct(self.tapped.iter())
            && self.tapped.iter().all(|id| self.game.objects.iter().any(|o| &o.id == id && o.zone == Zone::Battlefield))
            && self.stack.iter().map(|e| &e.object).eq(
                self.game.objects.iter().filter(|o| o.zone == Zone::Stack).map(|o| &o.id))
            && self.stack.iter().all(|entry| self.game.objects.iter().find(|o| o.id == entry.object)
                .is_some_and(|object| match (self.profile(&object.card.definition_id), object.controller) {
                    (Some(Profile::LifeSpell { spell }), Some(actor)) => spell.target.accepts(actor, entry.target),
                    _ => false,
                }))
            && self.valid_failed_draw() && self.valid_cursor()
    }
}

fn distinct<T: Eq + std::hash::Hash>(items: impl Iterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    items.into_iter().all(|item| seen.insert(item))
}
