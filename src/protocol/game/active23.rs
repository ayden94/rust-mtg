//! Translate printed keyword text into ordinary activation and spell contracts.
use super::*;
use crate::judge_active23 as kernel;
use serde::Serialize;

mod announce;
mod costs;
mod history;
mod resolution;
mod tokens;
pub(super) use costs::pay;
pub(super) use history::{History, Marker};
pub(super) use resolution::resolve;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Beam {
    pub beam_me_up: Cost,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Quality {
    Type(Kind),
    Subtype(String),
    Legendary,
}

impl Quality {
    pub(super) fn matches(&self, face: &Face) -> bool {
        match self {
            Self::Type(k) => face.types.contains(k),
            Self::Subtype(s) => face.subtypes.iter().any(|x| x.eq_ignore_ascii_case(s)),
            Self::Legendary => face.legendary,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Choice {
    Shuffle(Vec<usize>),
    Tap(Vec<Id>),
    Materials(Vec<Id>),
    Detach,
    Beam(Id),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Profile {
    Cycling,
    Typecycling(Vec<Quality>),
    Transmute,
    Forecast,
    AuraSwap,
    Fortify,
    Transfigure,
    Reinforce(u64),
    LevelUp,
    Scavenge,
    Outlast,
    Crew(u64),
    Embalm,
    Eternalize,
    Encore,
    Reconfigure,
    Craft(Vec<Quality>),
    Saddle(u64),
    Exhaust,
    Station,
}

impl Profile {
    fn search(&self, value: u64, permutation: &[usize]) -> Result<Effect> {
        let battlefield = matches!(self, Self::Transfigure);
        let filter = match self {
            Self::Typecycling(types) if !types.is_empty() => {
                keywords::Filter::Qualities(types.clone())
            }
            Self::Typecycling(_) => {
                return Err(Stop::InvalidState {
                    reason: "emptyCyclingType",
                })
            }
            _ => keywords::Filter::ExactValue {
                value,
                creature: battlefield,
            },
        };
        Ok(Effect::Special {
            instruction: Box::new(keywords::Instruction::SearchMany {
                subject: Subject::Controller,
                filter,
                count: 1,
                portion: None,
                reveal: !battlefield,
                destination: if battlefield {
                    keywords::Destination::Battlefield
                } else {
                    keywords::Destination::Hand
                },
                permutation: Some(permutation.to_vec()),
            }),
        })
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Payment {
    Discard { cycling: bool },
    Exile,
    Assist { members: Vec<Id>, profile: Profile },
    Craft { materials: Vec<(Id, Quality)> },
    Beam(Id),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Work {
    AuraSwap,
    LevelUp,
    Scavenge,
    Crew,
    Embalm,
    Eternalize,
    Encore,
    Craft,
    Saddle,
    Station { creature: Id, power: i64 },
}

pub(super) struct Activation<'a> {
    pub actor: Seat,
    pub origin: &'a Object,
    pub index: usize,
    pub proposal: &'a Proposal,
}

pub(super) fn reconfigures(face: &Face) -> bool {
    attachments::equipment(face)
        && face
            .abilities
            .iter()
            .any(|a| matches!(a.active23, Some(Profile::Reconfigure)))
}

pub(super) fn story(tx: &mut Tx, field: &[Object]) -> Result<()> {
    if !field
        .iter()
        .any(|o| o.front.keywords.contains(&Keyword::Storied))
    {
        return Ok(());
    }
    for actor in tx.game.apnap() {
        let controlled = field.iter().filter(|o| o.controller == Some(actor));
        let enabled = controlled
            .clone()
            .any(|o| o.front.keywords.contains(&Keyword::Storied));
        let count = controlled
            .filter(|o| {
                o.front.legendary
                    || o.front.types.contains(&Kind::Artifact)
                    || o.front
                        .subtypes
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("Saga"))
            })
            .count();
        let player = tx.game.player_mut(actor)?;
        if kernel::acquire_story(player.enduring_story, enabled, count) {
            player.enduring_story = true;
            tx.emit(
                &["702.195a", "702.195b", "702.195c"],
                "enduringStory",
                json!({"player":actor,"permanents":count}),
            );
        }
    }
    Ok(())
}

fn component(payment: Payment) -> SpecialCost {
    SpecialCost::Active23 {
        payment: Box::new(payment),
    }
}

pub(super) fn remember(frame: &mut Frame, last: &Object) {
    for effect in &mut frame.effects {
        if let Effect::Active23 { instruction } = effect {
            if let Work::Station { creature, power } = instruction.as_mut() {
                if *creature == last.id {
                    *power = last.front.power;
                }
            }
        }
    }
}

pub(super) fn beam(card: &Object, p: &Proposal, a: &mut Ability) -> Result<bool> {
    let Some(choice) = &p.active23 else {
        return Ok(false);
    };
    let Choice::Beam(id) = choice else {
        return Err(illegal("601.2b", "unexpectedKeywordChoice"));
    };
    let Some(profile) = &card.front.active23 else {
        return Err(illegal("702.196a", "missingBeam"));
    };
    if p.alternative.is_some() || p.airbend || p.mutate || p.battle23.is_some() || p.x != 0 {
        return Err(illegal("118.9a", "multipleAlternativeCosts"));
    }
    let mut cost = profile.beam_me_up.clone();
    cost.special.push(component(Payment::Beam(*id)));
    a.cost = Some(cost);
    Ok(true)
}
