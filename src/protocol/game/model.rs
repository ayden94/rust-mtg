use super::program::{Ability, Effect, LayerEffect, Replacement, TargetKind, Trigger};
use serde::{Deserialize, Serialize};

pub type Seat = u8;
pub(super) const MAX_SEATS: usize = u32::BITS as usize;
pub type Id = u64;
pub type Mana = [u64; 6];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Zone {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Conspiracy,
    Creature,
    Artifact,
    Enchantment,
    Land,
    Instant,
    Sorcery,
    Planeswalker,
    Battle,
    Kindred,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Keyword {
    Storied,
    CantCrew,
    CantBeBeamedUp,
    SacrificeForColor,
    ExertOnAttack,
    StaticRegeneration,
    ExileInsteadOfDestruction,
    CantRegenerate,
    Flying,
    Reach,
    Haste,
    Defender,
    Vigilance,
    Menace,
    Trample,
    TrampleOverPlaneswalkers,
    Deathtouch,
    Indestructible,
    Lifelink,
    FirstStrike,
    DoubleStrike,
    Hexproof,
    Shroud,
    Flash,
    Infect,
    Wither,
    Unblockable,
    CantBlock,
    CantAttack,
    MustAttack,
    MustBlock,
    WardTwo,
    Suspend,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Face {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links23: Vec<super::links23::Profile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traits23: Option<super::traits23::Profile>,
    #[serde(skip)]
    pub cipher_links: Vec<Id>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cast23: Vec<super::cast23::KeywordAbility>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub counter23: Vec<super::counter23::Profile>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub battle23: Vec<super::battle23::Trait>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active23: Option<super::active23::Beam>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin23: Option<Box<super::origin23::Profile>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat24: Option<super::combat24::Conditions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_transforms: Option<super::identity22::AsTransforms>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lights: Option<Vec<u8>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub definitions: Vec<super::definitions::Definition>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hexproof_from: Vec<super::attachments::Quality>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub protection: Vec<super::attachments::Quality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub grants_protection: Option<super::attachments::Grant>,
    #[serde(skip)]
    pub aura_grants: Vec<super::attachments::ActiveGrant>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enchant: Option<super::attachments::Enchant>,
    pub name: String,
    pub types: Vec<Kind>,
    pub subtypes: Vec<String>,
    pub colors: Vec<u8>,
    pub legendary: bool,
    pub world: bool,
    pub keywords: Vec<Keyword>,
    pub power: i64,
    pub toughness: i64,
    pub loyalty: u64,
    pub defense: u64,
    pub mana_value: u64,
    pub mana_lane: Option<u8>,
    pub morph: Option<super::program::Cost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mutate: Option<super::program::Cost>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub additional_mutate: Vec<super::program::Cost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disguise: Option<super::program::Cost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mana_cost: Option<super::hidden22::ManaCost>,
    pub spell: Option<Ability>,
    pub abilities: Vec<Ability>,
    pub triggers: Vec<Trigger>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Object {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meld: Option<super::identity22::Half>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub modal: bool,
    pub id: Id,
    pub card: Id,
    pub owner: Seat,
    pub zone: Zone,
    #[serde(default)]
    pub controller: Option<Seat>,
    pub front: Face,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Box<Face>>,
    #[serde(default)]
    pub back: Option<Face>,
    #[serde(default)]
    pub token: bool,
    #[serde(default)]
    pub commander: bool,
    #[serde(default)]
    pub status: Permanent,
}

impl Object {
    pub(super) fn stack_face(&self) -> &Face {
        self.back
            .as_ref()
            .filter(|_| self.zone == Zone::Stack && self.status.transformed)
            .unwrap_or(&self.front)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Permanent {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traits23: Option<super::traits23::Status>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links23: Option<super::links23::Link>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bestowed: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub offspring_paid: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub encoded_on: Option<Id>,
    #[serde(skip_serializing_if = "super::counter23::History::empty")]
    pub counter23: super::counter23::History,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price23: Option<super::price23::Paid>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin23: Option<super::origin23::History>,
    #[serde(skip_serializing_if = "super::battle23::History::empty")]
    pub battle23: super::battle23::History,
    #[serde(skip_serializing_if = "super::active23::History::empty")]
    pub active23: super::active23::History,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub spell_copy: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cant_receive_minus: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exile_link: Option<super::triggers::ExileLink>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mutating: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merged: Option<super::objects21::Merge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub half: Option<super::objects21::Half>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub harnessed: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exerted_by: Vec<Seat>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub goaded_by: Vec<Seat>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub detained_by: Vec<Seat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub monstrous_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspected_layer: Option<Id>,
    #[serde(skip_serializing_if = "super::attachments::zero")]
    pub regeneration: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sprocket: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub melded: Option<Box<Object>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cant_transform: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub airbent: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub earthbent: Vec<(Id, Seat)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub assimilated: Vec<(Id, u16)>,
    #[serde(skip_serializing_if = "super::attachments::zero")]
    pub time: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loyalty_turn: Option<u64>,
    #[serde(skip_serializing_if = "super::attachments::zero")]
    pub transforms: u64,
    pub tapped: bool,
    pub sick: bool,
    pub transformed: bool,
    pub face_down: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub concealed: Option<super::hidden22::Origin>,
    pub damage: u64,
    pub deathtouch: bool,
    pub plus: u64,
    pub minus: u64,
    pub loyalty: u64,
    pub defense: u64,
    pub attached_to: Option<super::attachments::Host>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exempt_attachments: Option<Vec<Id>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protector: Option<Seat>,
    #[serde(serialize_with = "copy_snapshot")]
    pub copy: Option<Box<Face>>,
    pub timestamp: u64,
}

// A stored copy is a sparse descriptor, unlike a fully evaluated face.
// Keep its wire form canonical even when a failed action round-trips it.
fn copy_snapshot<S: serde::Serializer>(
    face: &Option<Box<Face>>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let Some(copy) = face else {
        return serializer.serialize_none();
    };
    let mut fields = serde_json::to_value(copy).map_err(serde::ser::Error::custom)?;
    let defaults = serde_json::to_value(Face::default()).map_err(serde::ser::Error::custom)?;
    if let serde_json::Value::Object(map) = &mut fields {
        map.retain(|key, value| defaults.get(key) != Some(value));
    }
    fields.serialize(serializer)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Player {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub hexproof: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shroud: bool,
    #[serde(skip_serializing_if = "super::attachments::zero")]
    pub counter23: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub traits23: Option<super::traits23::PlayerTraits>,
    #[serde(skip_serializing_if = "super::attachments::zero")]
    pub battle23: u64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub enduring_story: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exhaust_turn: Option<u64>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cant_cycle: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price23: Option<super::price23::History>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub double_tokens_of_type: Option<Kind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub discard_to_library: Option<super::program::DiscardToLibrary>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub protection: Vec<super::attachments::Quality>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variant22: Option<super::variant22::State>,
    pub life: i64,
    pub mana: Mana,
    pub team: Option<Seat>,
    pub poison: u64,
    pub lost: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub drew_game: bool,
    pub failed_draw: bool,
    pub lands_played: u64,
    pub extra_lands: u64,
    pub draws: u64,
    pub max_hand: Option<u64>,
    pub cant_win: bool,
    pub cant_lose: bool,
    pub cant_draw: bool,
    pub cant_gain_life: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cant_lose_life: bool,
    pub cant_cast: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub cant_enter_face_down: bool,
    pub draw_limit: Option<u64>,
    pub commander_casts: std::collections::BTreeMap<Id, u64>,
    pub commander_damage: std::collections::BTreeMap<Id, u64>,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Variant {
    #[default]
    Ordinary,
    Teams,
    Commander,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    #[default]
    PrecombatMain,
    BeginningCombat,
    DeclareAttackers,
    DeclareBlockers,
    FirstDamage,
    CombatDamage,
    EndCombat,
    PostcombatMain,
    #[serde(rename = "endStep")]
    End,
    Cleanup,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub enum Target {
    Player(Seat),
    Object(Id),
}

// Results belong only to this resolution, including nested branches. They
// cannot be supplied in a checkpoint or inherited by another stack frame.
#[derive(Clone, Debug, Default)]
pub struct ResolutionState {
    pub targets: Vec<Option<Target>>,
    pub blighted: std::cell::Cell<Option<Id>>,
    pub amassed_army: std::cell::Cell<Option<Id>>,
    pub clash_winner: std::cell::Cell<Option<Seat>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Frame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cast23: Option<Box<super::cast23::Triggered>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counter23: Option<super::counter23::Pending>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle23: Option<super::battle23::Pending>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub battle_trigger: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_target: Option<TargetKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub resources: Vec<super::resource22::Record>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub announced_x: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ward_key: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revealed: Vec<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform_epoch: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_groups: Vec<TargetKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_group_ids: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<super::triggers::Condition>,
    // Set by the resolver only, never by a wire-format snapshot.
    #[serde(skip)]
    pub resolved_targets: Option<ResolutionState>,
    pub source: Id,
    pub controller: Seat,
    pub spell: bool,
    pub targets: Vec<Target>,
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub target_kind: super::program::TargetKind,
    #[serde(default)]
    pub distribution: Vec<u64>,
    #[serde(default)]
    pub last_known: Option<Box<Face>>,
    #[serde(default)]
    pub last_controller: Option<Seat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_monstrous_x: Option<u64>,
    #[serde(default)]
    pub related: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related_components: Vec<Id>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Combat {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub battle23: Vec<Block>,
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub combat24_former_walkers: std::collections::BTreeSet<Id>,
    #[serde(skip_serializing_if = "std::collections::BTreeSet::is_empty")]
    pub attacking_nothing: std::collections::BTreeSet<Id>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub defenders: std::collections::BTreeMap<Id, Seat>,
    pub had_attackers: bool,
    pub attacks: Vec<Attack>,
    pub blocks: Vec<Block>,
    pub block_seats: Vec<Seat>,
    pub blocked: Vec<Id>,
    pub first_strikers: Vec<Id>,
    pub declared: bool,
    pub assigned: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attack {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battle23: Option<super::battle23::Declaration>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exert: bool,
    pub attacker: Id,
    pub defender: Target,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub blocker: Id,
    pub attacker: Id,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub enum Outcome {
    Winners(Vec<Seat>),
    Draw,
}

// Outside is not a zone. No object identity or permanent history exists yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutsideCard {
    pub card: Id,
    pub owner: Seat,
    pub front: Face,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Game {
    #[serde(default, skip_serializing_if = "super::cast23::History::empty")]
    pub cast23: super::cast23::History,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traits23: Option<super::traits23::Cycle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teams26: Option<super::teams26::Shared>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seats26: Option<super::seats26::Table>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formats26: Option<Box<super::formats26::State>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside_cards: Option<Vec<OutsideCard>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub batch_choices: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub airbend_replacements: Vec<super::identity22::ExileReplacement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pending_commanders: Vec<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<super::modes::Permission>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub delayed: Vec<super::triggers::Delayed>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shields: Vec<super::shields::Shield>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub range: Option<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub range_seats: Vec<Seat>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub combat_rules: Vec<super::defenders::Restriction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entry: Vec<super::entry::Rule>,
    pub players: Vec<Player>,
    pub active: Seat,
    pub priority: Seat,
    pub turn: u64,
    pub next_id: Id,
    pub objects: Vec<Object>,
    #[serde(default)]
    pub step: Step,
    #[serde(default)]
    pub cleanup_priority: bool,
    #[serde(default)]
    pub variant: Variant,
    #[serde(default)]
    pub passed: Vec<Seat>,
    #[serde(default)]
    pub stack: Vec<Frame>,
    #[serde(default)]
    pub waiting: Vec<Frame>,
    #[serde(default)]
    pub layers: Vec<LayerEffect>,
    #[serde(default)]
    pub replacements: Vec<Replacement>,
    #[serde(default)]
    pub combat: Combat,
    #[serde(default)]
    pub extra_turns: Vec<Seat>,
    #[serde(default)]
    pub resume_after: Option<Seat>,
    #[serde(default)]
    pub skip_steps: Vec<Step>,
    #[serde(default)]
    pub outcome: Option<Outcome>,
}
