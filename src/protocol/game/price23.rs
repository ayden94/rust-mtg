//! Keyword text on a spell is separate from the announcement and from its
//! paid history. Only the last of these follows a resolving permanent.
use super::*;
use crate::judge_price23 as kernel;
use serde::Serialize;
use std::collections::BTreeSet;

mod announce;
mod history;
mod payment;
mod resolution;
mod text;
pub(super) use announce::{offering, offers_flash};
pub(super) use history::{combat_hit, records_loss, History};
pub(super) use payment::{assist, settle_cost};
pub(super) use resolution::{entry_triggers, loyalty, resolve};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Power {
    Buyback {
        cost: Cost,
    },
    Kicker {
        cost: Cost,
        #[serde(default)]
        multi: bool,
        #[serde(default)]
        linked: Clause,
    },
    Affinity {
        quality: Selector,
    },
    Entwine {
        cost: Cost,
    },
    Splice {
        quality: Selector,
        cost: Cost,
    },
    Offering {
        quality: Selector,
    },
    Convoke,
    Delve,
    Prowl {
        cost: Cost,
    },
    Overload {
        cost: Cost,
    },
    Awaken {
        cost: Cost,
        count: u64,
    },
    Surge {
        cost: Cost,
    },
    Emerge {
        cost: Cost,
        quality: Option<Selector>,
    },
    Escalate {
        cost: Cost,
    },
    Undaunted,
    Improvise,
    Assist,
    Spectacle {
        cost: Cost,
    },
    Cleave {
        cost: Cost,
        bracketed: Clause,
    },
    Compleated {
        symbols: Vec<u8>,
    },
    Squad {
        cost: Cost,
    },
    Bargain {
        #[serde(default)]
        linked: Clause,
    },
    Spree,
    Freerunning {
        cost: Cost,
    },
    Gift {
        gift: Gift,
        #[serde(default)]
        linked: Clause,
    },
    Tiered,
    WebSlinging {
        cost: Cost,
    },
}

#[derive(Clone, Default, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Clause {
    targets: Vec<TargetKind>,
    effects: Vec<Effect>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Gift {
    Food,
    Card,
    ExtraTurn,
    Treasure,
    Octopus,
    TappedFish,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Give { gift: Gift, player: Seat },
    Squad { count: u16, original: Box<Face> },
    Each { group: TargetKind, action: Each },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Each {
    Change { kind: Change, amount: u64 },
    Tap,
    Untap,
    Destroy,
    Move(Zone),
}

#[derive(Clone, Default, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Choices {
    take: Vec<Pick>,
    splice: Vec<Id>,
    life_symbols: Vec<usize>,
    assist: Option<Contribution>,
    substitute: Vec<Payment>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Pick {
    index: usize,
    times: Option<u16>,
    object: Option<Id>,
    player: Option<Seat>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Contribution {
    player: Seat,
    #[serde(default)]
    mana_sources: Vec<Id>,
    payment: Mana,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum Payment {
    Convoke { object: Id, color: Option<u8> },
    Improvise { object: Id },
    Delve { object: Id },
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Paid {
    life_symbols: u64,
    picks: Vec<Pick>,
}

impl Paid {
    // 707.10 copies the decisions made for additional costs, not the
    // payment itself. In particular a spell copy has no caster for 702.150a.
    pub(super) fn copied_choices(&self) -> Option<Self> {
        (!self.picks.is_empty()).then(|| Self {
            picks: self.picks.clone(),
            life_symbols: 0,
        })
    }
}

pub(super) fn buyback(card: &Object, frame: &Frame) -> bool {
    let Some(paid) = &card.status.price23 else {
        return false;
    };
    let Some(spell) = frame
        .last_known
        .as_ref()
        .and_then(|face| face.spell.as_ref())
    else {
        return false;
    };
    paid.picks
        .iter()
        .any(|pick| matches!(spell.price23.get(pick.index), Some(Power::Buyback { .. })))
}

#[derive(Default)]
pub(super) struct Plan {
    pub paid: Paid,
    clauses: Vec<Clause>,
    gifts: Vec<Effect>,
    revealed: Vec<Id>,
}

fn instruction(action: Instruction) -> Effect {
    Effect::Price23 {
        instruction: Box::new(action),
    }
}

fn controlled(game: &Game, actor: Seat, id: Id) -> Result<Object> {
    layers::evaluate(game)?
        .into_iter()
        .find(|o| o.id == id && o.controller == Some(actor))
        .ok_or_else(|| illegal("601.2h", "pricePermanent"))
}

fn instant_or_sorcery(face: &Face) -> bool {
    face.types
        .iter()
        .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
}

impl Power {
    fn rule(&self) -> &'static str {
        use Power::*;
        match self {
            Buyback { .. } => "702.27a",
            Kicker { .. } => "702.33a",
            Affinity { .. } => "702.41a",
            Entwine { .. } => "702.42a",
            Splice { .. } => "702.47a",
            Offering { .. } => "702.48a",
            Convoke => "702.51a",
            Delve => "702.66a",
            Prowl { .. } => "702.76a",
            Overload { .. } => "702.96a",
            Awaken { .. } => "702.113a",
            Surge { .. } => "702.117a",
            Emerge { .. } => "702.119a",
            Escalate { .. } => "702.120a",
            Undaunted => "702.125a",
            Improvise => "702.126a",
            Assist => "702.132a",
            Spectacle { .. } => "702.137a",
            Cleave { .. } => "702.148a",
            Compleated { .. } => "702.150a",
            Squad { .. } => "702.157a",
            Bargain { .. } => "702.166a",
            Spree => "702.172a",
            Freerunning { .. } => "702.173a",
            Gift { .. } => "702.174a",
            Tiered => "702.183a",
            WebSlinging { .. } => "702.188a",
        }
    }
}
