use super::model::{Face, Id, Keyword, Kind, Mana, Seat, Step, Target, Zone};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TargetKind {
    ArtifactCreature,
    #[default]
    Any,
    Creature,
    CreaturePowerAtMost(i64),
    Permanent,
    Player,
    Opponent,
    Teammate,
    Spell,
    GraveyardCard,
    OwnSpiritAtMost(u64),
    ControlledLand,
    OtherControlledCreature,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Cost {
    pub required: Mana,
    pub generic: u64,
    pub life: u64,
    pub tap: bool,
    pub sacrifice: bool,
    pub discard: u8,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub special: Vec<SpecialCost>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum SpecialCost {
    Conspire,
    Casualty {
        power: i64,
    },
    #[serde(skip_deserializing)]
    Active23 {
        payment: Box<super::active23::Payment>,
    },
    Discard {
        kind: Kind,
    },
    Resource22 {
        instruction: Box<super::resource22::Payment>,
    },
    RevealHand {
        kind: Option<Kind>,
    },
    Tap {
        kind: Option<Kind>,
    },
    Sacrifice {
        kind: Option<Kind>,
    },
    ExileGraveyard {
        kind: Option<Kind>,
    },
    Mill {
        count: u16,
    },
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Ability {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub price23: Vec<super::price23::Power>,
    #[serde(skip)]
    pub offering23: Vec<super::hidden22::ManaCost>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battle23: Option<super::battle23::Activation>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active23: Option<super::active23::Profile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loyalty_debit: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<super::modes::Selection>,
    pub cost: Option<Cost>,
    pub alternatives: Vec<Cost>,
    pub additional: Vec<Cost>,
    pub mandatory: Vec<Cost>,
    pub increase: u64,
    pub reduction: u64,
    pub minimum: u64,
    pub variable: bool,
    pub target_kind: TargetKind,
    pub min_targets: u8,
    pub max_targets: u8,
    pub divide: Option<u64>,
    pub modes: Vec<Vec<Effect>>,
    pub effects: Vec<Effect>,
    pub sorcery_only: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Proposal {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub teamwork: Option<Vec<Id>>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bestow: bool,
    /// Index of the paid keyword instance, repeated for each replicate payment.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cast23: Vec<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub price23: Option<super::price23::Choices>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin23: Option<super::origin23::Choice>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battle23: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active23: Option<super::active23::Choice>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub mutate: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub half: Option<super::objects21::Half>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub airbend: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub back_face: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selection: Option<super::modes::Choices>,
    pub mode: Option<usize>,
    pub alternative: Option<usize>,
    pub additional: Vec<usize>,
    pub x: u64,
    pub targets: Vec<Target>,
    pub distribution: Vec<u64>,
    pub mana_sources: Vec<Id>,
    pub payment: Mana,
    pub discard: Vec<Id>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub special_objects: Vec<Id>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub waterbend: Vec<Vec<Id>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payment_order: Option<Vec<usize>>,
}

impl Proposal {
    pub(super) fn no_spell_choices(&self) -> bool {
        self.teamwork.is_none()
            && !self.bestow
            && self.cast23.is_empty()
            && self.price23.is_none()
            && self.origin23.is_none()
            && self.battle23.is_none()
            && self.active23.is_none()
            && !self.mutate
            && self.half.is_none()
            && !self.airbend
            && self.selection.is_none()
            && self.mode.is_none()
            && self.alternative.is_none()
            && self.additional.is_empty()
            && self.x == 0
            && self.targets.is_empty()
            && self.distribution.is_empty()
    }

    pub(super) fn only_back_face(&self) -> bool {
        self.back_face
            && self.no_spell_choices()
            && self.mana_sources.is_empty()
            && self.payment == [0; 6]
            && self.discard.is_empty()
            && self.special_objects.is_empty()
            && self.waterbend.is_empty()
            && self.payment_order.is_none()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub enum Subject {
    SoulbondPartner,
    BlightedCreature,
    AmassedArmy,
    ClashWinner,
    RingBearer(Seat),
    Controller,
    Enchanted,
    AttackingPlayer,
    DefendingPlayer,
    Source,
    Related,
    Target(usize),
    Player(Seat),
    Object(Id),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Change {
    Age,
    Fade,
    Charge,
    Lore,
    Mill,
    Time,
    GainLife,
    LoseLife,
    Damage,
    Draw,
    Poison,
    Plus,
    Minus,
    Loyalty,
    Defense,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum StackSubject {
    Spell(Subject),
    Ability { index: usize, source: Id },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum DiscardSelection {
    Player(Seat),
    Random(Vec<usize>),
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DiscardToLibrary {
    pub reveal: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RetargetKind {
    ChangeAll,
    ChangeOne,
    ChangeAny,
    ChooseNew,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RetargetInstruction {
    pub subject: StackSubject,
    pub kind: RetargetKind,
    pub targets: Vec<Target>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Effect {
    AdvanceSpeed {},
    SolveCase {},
    Links23 {
        instruction: Box<super::links23::Instruction>,
    },
    Price23 {
        instruction: Box<super::price23::Instruction>,
    },
    Origin23 {
        instruction: super::origin23::Instruction,
    },
    Active23 {
        instruction: Box<super::active23::Work>,
    },
    Teams26 {
        instruction: super::teams26::Instruction,
    },
    DrawGame {},
    Deploy {},
    Formats26 {
        instruction: Box<super::formats26::Instruction>,
    },
    Lib22 {
        instruction: Box<super::lib22::Instruction>,
    },
    Resource22 {
        instruction: Box<super::resource22::Instruction>,
    },
    Status22 {
        instruction: Box<super::status22::Instruction>,
    },
    Variant22 {
        instruction: Box<super::variant22::Instruction>,
    },
    Identity22 {
        instruction: Box<super::identity22::Instruction>,
    },
    Hidden22 {
        instruction: Box<super::hidden22::Instruction>,
    },
    Choices22 {
        instruction: Box<super::choices22::Instruction>,
    },
    Retarget {
        instruction: Box<RetargetInstruction>,
    },
    PermitCast {
        subject: Subject,
        #[serde(default)]
        flash: bool,
        #[serde(default, rename = "thisTurn")]
        this_turn: bool,
    },
    LinkedExile {
        slot: u8,
        subject: Subject,
    },
    LinkedReturnToHand {
        slot: u8,
    },
    ReflexiveSacrifice {
        subject: Subject,
        target: Option<TargetKind>,
        effects: Vec<Effect>,
    },
    Schedule {
        instruction: Box<super::triggers::Instruction>,
    },
    Shield {
        instruction: Box<super::shields::Instruction>,
    },
    Action {
        instruction: Box<super::actions::Instruction>,
    },
    Attach {
        item: Subject,
        host: Subject,
    },
    Detach {
        item: Subject,
    },
    Equip {
        quality: Option<super::attachments::Quality>,
    },
    Perform {
        instruction: Box<super::mechanics::Instruction>,
    },
    Random {
        instruction: Box<super::random::Instruction>,
    },
    Special {
        instruction: Box<super::keywords::Instruction>,
    },
    Change {
        subject: Subject,
        kind: Change,
        amount: u64,
    },
    Distribute {
        kind: Change,
    },
    GroupDistribution {
        kind: Change,
        first: usize,
        amount: u64,
        shares: Vec<u64>,
    },
    Move {
        subject: Subject,
        zone: Zone,
    },
    Blink {
        subject: Subject,
    },
    Destroy {
        subject: Subject,
    },
    Sacrifice {
        subject: Subject,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        player: Option<Seat>,
    },
    Tap {
        subject: Subject,
    },
    Untap {
        subject: Subject,
    },
    Transform {
        subject: Subject,
    },
    CounterAbility {
        index: usize,
        source: Id,
    },
    Counter {
        subject: Subject,
    },
    Mana {
        subject: Subject,
        lane: u8,
        amount: u64,
    },
    Token {
        subject: Subject,
        face: Box<Face>,
        count: u16,
    },
    Copy {
        subject: Subject,
        from: Subject,
        #[serde(skip_serializing_if = "Option::is_none")]
        exceptions: Option<Box<super::layers::CopyExceptions>>,
    },
    Modify {
        subject: Subject,
        change: Modification,
    },
    Mill {
        subject: Subject,
        count: u16,
    },
    Discard {
        subject: Subject,
        count: u16,
        #[serde(skip_serializing_if = "Option::is_none")]
        selection: Option<DiscardSelection>,
    },
    Scry {
        subject: Subject,
        count: u16,
    },
    Surveil {
        subject: Subject,
        count: u16,
    },
    Fight {
        first: Subject,
        second: Subject,
    },
    ExtraTurn {
        subject: Subject,
    },
    Skip {
        step: Step,
    },
    Win {
        subject: Subject,
    },
    Lose {
        subject: Subject,
    },
    Optional {
        effects: Vec<Effect>,
    },
    Unsupported {
        rule: String,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Selector {
    Sector(super::traits23::Sector),
    Paired(bool),
    Active23(super::active23::Marker),
    Named(Vec<String>),
    Transformed(bool),
    AssimilatedWith { source: Id, link: u16 },
    All,
    Object(Id),
    Controller(Seat),
    Tapped(bool),
    Token(bool),
    Type(Kind),
    Subtype(String),
    Color(u8),
    Keyword(Keyword),
    Both(Box<Selector>, Box<Selector>),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Modification {
    CipherLink(Id),
    BorgArtifactCreature,
    Copy(Box<Face>),
    Control(Seat),
    ReplaceSubtype { from: String, to: String },
    ReplaceText(Box<Face>),
    AddType(Kind),
    RemoveType(Kind),
    AddSubtype(String),
    SetColors(Vec<u8>),
    Grant(Keyword),
    Remove(Keyword),
    LoseAbilities,
    Define { power: i64, toughness: i64 },
    Set { power: i64, toughness: i64 },
    SetPower(i64),
    SetToughness(i64),
    Adjust { power: i64, toughness: i64 },
    Switch,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LayerEffect {
    pub id: Id,
    pub timestamp: u64,
    pub source: Option<Id>,
    pub selector: Selector,
    pub changes: Vec<Modification>,
    #[serde(default)]
    pub until_end: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Rewrite {
    DoubleDamageFrom(Id),
    Prevent,
    Reduce(u64),
    Add(u64),
    Multiply(u64),
    Redirect(Target),
    Replace(Change),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Replacement {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<super::shields::Duration>,
    pub id: Id,
    pub source: Option<Id>,
    pub kind: Change,
    pub target: Option<Target>,
    pub rewrite: Rewrite,
    #[serde(default)]
    pub once: bool,
    #[serde(default)]
    pub optional: bool,
    #[serde(default)]
    pub until_end: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Signal {
    ResolvedToGraveyard,
    Exploited,
    GaveGift,
    Mentored,
    Trained,
    Boasted,
    Firebent,
    Cycled,
    CycledOrDiscarded,
    Crews,
    BecomesCrewed,
    Saddles,
    BecomesUnattached,
    BecomesTapped,
    BecomesUntapped,
    Fights,
    BecameMonstrous,
    BecameSuspected,
    SuspicionCleared,
    Regenerated,
    Investigated,
    SacrificedClue,
    Searched,
    Shuffled,
    Scried,
    Surveilled,
    Blights,
    Proliferated,
    Populated,
    Bolstered,
    Supported,
    Adapted,
    Explores,
    Connives,
    Amassed,
    Clashed,
    WonClash,
    Mutates,
    Waterbend,
    ExertedAttacker,
    Opened,
    Visited,
    Tempted,
    CompletedDungeon,
    ChangesFace,
    Airbends,
    Earthbends,
    Discovered,
    ManifestedDread,
    TurnedFaceUp,
    Voted,
    Revealed,
    DrawStep,
    BeginningCombat,
    EndCombat,
    Enters,
    Leaves,
    Dies,
    Draws,
    Damage,
    GainLife,
    Cast,
    Upkeep,
    Attacks,
    EndStep,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Trigger {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teams26: Option<super::teams26::PerPlayer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<TargetKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub into: Option<Selector>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<super::triggers::Condition>,
    pub event: Signal,
    #[serde(default)]
    pub itself: bool,
    #[serde(default)]
    pub controlled: bool,
    pub effects: Vec<Effect>,
}
