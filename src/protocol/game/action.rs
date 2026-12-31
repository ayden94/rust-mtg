use super::model::{Attack, Block, Face, Id, Seat, Target, Zone};
use super::program::{Effect, Proposal};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Command {
    #[serde(default)]
    pub links23_random: Vec<Vec<usize>>,
    #[serde(default)]
    pub cast23: Vec<Proposal>,
    pub marker: Option<u8>,
    pub actor: Seat,
    pub action: Action,
    #[serde(default)]
    pub choices: Vec<usize>,
    #[serde(default)]
    pub keep_mana: Vec<Id>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Traits23 {
        instruction: super::traits23::Special,
    },
    Origin23 {
        card: Id,
        proposal: Box<Proposal>,
    },
    PassWithCast {
        proposal: Box<Proposal>,
    },
    Loop25 {
        instruction: Box<super::loop25::Instruction>,
    },
    DraftPick {},
    Construct {
        decks: Vec<super::formats26::Build>,
    },
    RevealAgenda {
        source: Id,
    },
    PlanarRoll {
        result: super::formats::Die,
        payment: Option<super::model::Mana>,
    },
    Face {
        instruction: Box<super::faces::Instruction>,
    },
    Check {},
    Apply {
        effects: Vec<Effect>,
    },
    Move {
        object: Id,
        zone: Zone,
        player: Seat,
        #[serde(default)]
        bottom: bool,
    },
    Pass {},
    Concede {},
    PlayLand {
        object: Id,
    },
    Play {
        card: Id,
        proposal: Option<Box<Proposal>>,
    },
    Mana {
        source: Id,
    },
    Cast {
        card: Id,
        proposal: Box<Proposal>,
    },
    Activate {
        source: Id,
        ability: usize,
        proposal: Box<Proposal>,
    },
    Attack {
        attacks: Vec<Attack>,
        #[serde(default)]
        combat24: super::combat24::Payment,
    },
    Block {
        blocks: Vec<Block>,
        #[serde(default)]
        combat24: super::combat24::Payment,
    },
    Assign {
        hits: Vec<Hit>,
    },
    Cleanup {
        discard: Vec<Id>,
    },
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hit {
    #[serde(default)]
    pub chooser: Option<Seat>,
    pub source: Id,
    pub victim: Target,
    pub amount: u64,
}

#[derive(Clone, Copy, Debug)]
pub struct Movement {
    pub id: Id,
    pub zone: Zone,
    pub player: Seat,
    pub bottom: bool,
}

#[derive(Clone, Debug)]
pub struct Occurrence {
    pub event: super::program::Signal,
    pub actor: Seat,
    pub object: Option<Id>,
    pub related: Option<Id>,
}

#[derive(Clone, Debug)]
pub struct Adjustment {
    pub source: Option<Id>,
    pub face: Option<Face>,
    pub controller: Seat,
    pub target: Target,
    pub kind: super::program::Change,
    pub amount: u64,
    pub combat: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub rules: Vec<&'static str>,
    pub event: &'static str,
    pub details: serde_json::Value,
}
