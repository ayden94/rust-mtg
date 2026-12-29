mod evaluation;

use super::super::state::{Characteristics, Color, Int, Nat, ObjectId};
use super::{Keyword, Seat};
use serde::{Deserialize, Serialize};

pub(super) use evaluation::evaluate;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TokenSpec {
    pub(super) subtype: String,
    pub(super) colors: Vec<Color>,
    pub(super) power: Int,
    pub(super) toughness: Int,
    pub(super) tapped: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(super) enum RuleText {
    WhenSubtypeDies { subtype: String, controlled_only: bool, token: TokenSpec },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(super) struct Permanent {
    pub(super) object: ObjectId,
    pub(super) controller: Seat,
    pub(super) characteristics: Characteristics,
    pub(super) keywords: Vec<Keyword>,
    pub(super) text: Vec<RuleText>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(super) enum Selector {
    Object { id: ObjectId },
    ControlledBy { controller: Seat },
    HasType { card_type: String },
    HasSubtype { subtype: String },
    HasColor { color: Color },
    Both { left: Box<Self>, right: Box<Self> },
}

impl Selector {
    fn includes(&self, p: &Permanent) -> bool {
        match self {
            Self::Object { id } => p.object == *id,
            Self::ControlledBy { controller } => p.controller == *controller,
            Self::HasType { card_type } => p.characteristics.card_types.contains(card_type),
            Self::HasSubtype { subtype } => p.characteristics.subtypes.contains(subtype),
            Self::HasColor { color } => p.characteristics.colors.contains(color),
            Self::Both { left, right } => left.includes(p) && right.includes(p),
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Layer {
    Copy, FaceDown, Control, Text, Types, Colors, Abilities, DefineStats, SetStats, AdjustStats, SwitchStats,
}

fn append_distinct<T: Clone + PartialEq>(items: &mut Vec<T>, next: &T) {
    let mut unique = Vec::with_capacity(items.len() + 1);
    for item in items.drain(..).chain(std::iter::once(next.clone())) {
        if !unique.contains(&item) { unique.push(item); }
    }
    *items = unique;
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub(super) enum Modification {
    Copy { characteristics: Characteristics, keywords: Vec<Keyword>, text: Vec<RuleText> },
    FaceDown { characteristics: Characteristics, keywords: Vec<Keyword>, text: Vec<RuleText> },
    SetController { controller: Seat },
    ReplaceSubtype { old: String, new: String },
    AddType { card_type: String },
    SetColors { colors: Vec<Color> },
    SetKeywords { keywords: Vec<Keyword> },
    GrantKeyword { keyword: Keyword },
    DefineStats { power: Int, toughness: Int },
    SetStats { power: Int, toughness: Int },
    AdjustStats { power: Int, toughness: Int },
    SwitchStats,
}

impl Modification {
    const fn layer(&self) -> Layer {
        match self {
            Self::Copy { .. } => Layer::Copy,
            Self::FaceDown { .. } => Layer::FaceDown,
            Self::SetController { .. } => Layer::Control,
            Self::ReplaceSubtype { .. } => Layer::Text,
            Self::AddType { .. } => Layer::Types,
            Self::SetColors { .. } => Layer::Colors,
            Self::SetKeywords { .. } | Self::GrantKeyword { .. } => Layer::Abilities,
            Self::DefineStats { .. } => Layer::DefineStats,
            Self::SetStats { .. } => Layer::SetStats,
            Self::AdjustStats { .. } => Layer::AdjustStats,
            Self::SwitchStats => Layer::SwitchStats,
        }
    }

    fn apply(&self, p: &mut Permanent) {
        let base = &mut p.characteristics;
        match self {
            Self::Copy { characteristics, keywords, text }
            | Self::FaceDown { characteristics, keywords, text } => {
                base.clone_from(characteristics);
                p.keywords.clone_from(keywords);
                p.text.clone_from(text);
            }
            Self::SetController { controller } => p.controller.clone_from(controller),
            Self::ReplaceSubtype { old, new } => {
                let mut subtypes = Vec::with_capacity(base.subtypes.len());
                for original in &base.subtypes {
                    let replaced = if original == old { new } else { original };
                    if !subtypes.contains(replaced) { subtypes.push(replaced.clone()); }
                }
                base.subtypes = subtypes;
                for RuleText::WhenSubtypeDies { subtype, token, .. } in &mut p.text {
                    if subtype == old { subtype.clone_from(new); }
                    if token.subtype == *old { token.subtype.clone_from(new); }
                }
            }
            Self::AddType { card_type } => append_distinct(&mut base.card_types, card_type),
            Self::SetColors { colors } => base.colors.clone_from(colors),
            Self::SetKeywords { keywords } => p.keywords.clone_from(keywords),
            Self::GrantKeyword { keyword } => append_distinct(&mut p.keywords, keyword),
            Self::DefineStats { power, toughness } | Self::SetStats { power, toughness } => {
                base.power = Some(power.clone());
                base.toughness = Some(toughness.clone());
            }
            Self::AdjustStats { power, toughness } => {
                if let Some(current) = &mut base.power { current.0 += &power.0; }
                if let Some(current) = &mut base.toughness { current.0 += &toughness.0; }
            }
            Self::SwitchStats => std::mem::swap(&mut base.power, &mut base.toughness),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Effect {
    pub(super) id: Nat,
    pub(super) timestamp: Nat,
    pub(super) characteristic_defining: bool,
    pub(super) source: Option<ObjectId>,
    pub(super) selector: Selector,
    pub(super) changes: Vec<Modification>,
}
