//! Counter-bearing keyword profiles. Pending abilities are checkpoint data,
//! not instructions that can be supplied by a spell or an `apply` program.
use super::*;
use crate::judge_counter23 as kernel;
use serde::Serialize;

mod arrival;
mod observe;
mod resolve;
mod saga;
mod selection;
mod upkeep;
pub(super) use arrival::{cast, enter};
pub(super) use observe::{departed, observe, remove_time};
pub(super) use resolve::resolve;
pub(super) use saga::{finished, lore, main_phase};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Profile {
    CumulativeUpkeep { cost: Cost },
    Echo { cost: Cost },
    Fading { n: u64 },
    Amplify { n: u64 },
    Modular { n: u64 },
    Sunburst,
    Bloodthirst { n: Option<u64> },
    Graft { n: u64 },
    Vanishing { n: Option<u64> },
    Persist,
    Devour { n: u64, quality: Option<Kind> },
    Undying,
    Unleash,
    Evolve,
    Tribute { n: u64, unpaid: Option<Vec<Effect>> },
    Fabricate { n: u16 },
    Riot,
    ReadAhead { chapters: Vec<Vec<Effect>> },
    Ravenous,
    Backup { n: u64, below: Vec<Keyword> },
    Impending { n: u64, alternative: usize },
    Increment,
}

impl Profile {
    fn rule(&self) -> &'static str {
        match self {
            Self::CumulativeUpkeep { .. } => "702.24a",
            Self::Echo { .. } => "702.30a",
            Self::Fading { .. } => "702.32a",
            Self::Amplify { .. } => "702.38a",
            Self::Modular { .. } => "702.43a",
            Self::Sunburst => "702.44a",
            Self::Bloodthirst { n: Some(_) } => "702.54a",
            Self::Bloodthirst { n: None } => "702.54b",
            Self::Graft { .. } => "702.58a",
            Self::Vanishing { n: Some(_) } => "702.63a",
            Self::Vanishing { n: None } => "702.63b",
            Self::Persist => "702.79a",
            Self::Devour { quality: None, .. } => "702.82a",
            Self::Devour {
                quality: Some(_), ..
            } => "702.82c",
            Self::Undying => "702.93a",
            Self::Unleash => "702.98a",
            Self::Evolve => "702.100a",
            Self::Tribute { .. } => "702.104a",
            Self::Fabricate { .. } => "702.123a",
            Self::Riot => "702.136a",
            Self::ReadAhead { .. } => "702.155b",
            Self::Ravenous => "702.156a",
            Self::Backup { .. } => "702.165a",
            Self::Impending { .. } => "702.176a",
            Self::Increment => "702.191a",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct History {
    pub age: u64,
    pub fade: u64,
    pub charge: u64,
    pub lore: u64,
    pub echo_due: bool,
    pub impending: Option<usize>,
    pub colors: u64,
    pub x: u64,
    pub devoured: u64,
    pub tribute: Vec<bool>,
    pub entered: Option<u64>,
}

impl History {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Pending {
    Cumulative(Box<Cost>),
    Echo(Box<Cost>),
    Fade,
    RemoveTime,
    Vanish,
    Persist,
    Undying,
    Modular(u64),
    Graft,
    Evolve { departed: Option<(i64, i64)> },
    Tribute,
    Fabricate(u16),
    Chapter(u64),
    Ravenous,
    Backup { n: u64, below: Vec<Keyword> },
    Increment(u64),
}

fn place(tx: &mut Tx, source: &Object, change: (Change, u64)) -> Result<()> {
    changes::apply(
        tx,
        Adjustment {
            source: Some(source.id),
            face: Some(source.front.clone()),
            target: Target::Object(source.id),
            controller: source.controller.unwrap_or(source.owner),
            kind: change.0,
            amount: change.1,
            combat: false,
        },
    )
}

fn yes(tx: &mut Tx, actor: Seat, rule: &'static str) -> Result<bool> {
    Ok(tx.choose(actor, rule, vec![json!(false), json!(true)])? == 1)
}

pub(super) fn forbids_block(o: &Object) -> bool {
    o.status.plus > 0
        && o.front
            .counter23
            .iter()
            .any(|p| matches!(p, Profile::Unleash))
}

pub(super) fn impending(o: &Object) -> bool {
    o.status.time > 0
        && o.front.counter23.iter().any(|p| {
            matches!(p, Profile::Impending { alternative, .. }
            if o.status.counter23.impending == Some(*alternative))
        })
}

pub(super) fn control_changed(object: &mut Object) {
    object.status.sick = true;
    if !object.front.counter23.is_empty() || object.status.copy.is_some() || object.back.is_some() {
        object.status.counter23.echo_due = true;
    }
}

pub(super) fn isolate_batch(game: &Game, ids: &[Id]) -> Result<bool> {
    Ok(layers::evaluate(game)?.iter().any(|o| {
        ids.contains(&o.id)
            && o.front
                .counter23
                .iter()
                .any(|p| matches!(p, Profile::Devour { .. } | Profile::Amplify { .. }))
    }))
}

pub(super) fn validate(face: &Face) -> Result<()> {
    for p in &face.counter23 {
        match p {
            Profile::Impending { alternative, .. }
                if face
                    .spell
                    .as_ref()
                    .is_none_or(|a| *alternative >= a.alternatives.len()) =>
            {
                return Err(Stop::InvalidState {
                    reason: "impendingAlternative",
                });
            }
            Profile::ReadAhead { chapters }
                if chapters.is_empty()
                    || chapters
                        .iter()
                        .any(|program| admission::contains_division(program)) =>
            {
                return Err(Stop::InvalidState {
                    reason: "readAheadChapters",
                });
            }
            Profile::Tribute {
                unpaid: Some(program),
                ..
            } if admission::contains_division(program) => {
                return Err(Stop::InvalidState {
                    reason: "tributeDivision",
                });
            }
            _ => {}
        }
    }
    Ok(())
}
