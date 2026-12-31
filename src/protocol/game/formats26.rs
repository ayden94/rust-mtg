//! Command-zone sources are not permanents. Project their text only while live.
use super::*;
use crate::judge_formats26 as kernel;
use formats::{CardType, Die, Format, Instruction as Procedure};
use serde::Serialize;
use std::collections::HashSet;

mod draft;
mod opening;
mod stack;
mod supplement;
pub(super) use draft::draft_action;
pub use opening::Build;
pub(super) use opening::{disclose, reveal};
pub use stack::Instruction;
pub(super) use stack::{apply, begin_main, cleanup, pending, roll};
use supplement::Supplement;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) enum State {
    Draft(draft::Draft),
    Supplement(Supplement),
    Conspiracy(opening::Conspiracy),
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Text {
    continuous: Vec<Static>,
    triggers: Vec<Trigger>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Static {
    selector: Selector,
    #[serde(default)]
    yours: bool,
    #[serde(default)]
    chosen: bool,
    changes: Vec<Modification>,
}

impl Text {
    fn validate(&self, agenda: bool) -> Result<()> {
        for effect in &self.continuous {
            if effect.chosen && !agenda || effect.changes.is_empty() {
                return Err(invalid("commandEffect"));
            }
            for m in &effect.changes {
                match m {
                    Modification::Grant(_)
                    | Modification::Remove(_)
                    | Modification::LoseAbilities
                    | Modification::Adjust { .. }
                    | Modification::Set { .. }
                    | Modification::SetPower(_)
                    | Modification::SetToughness(_)
                    | Modification::Switch => (),
                    Modification::SetColors(colors) if colors.iter().all(|&c| c < 5) => (),
                    _ => return Err(unsupported("613.1", "commandModification")),
                }
            }
        }
        Ok(())
    }
}

fn invalid(reason: &'static str) -> Stop {
    Stop::InvalidState { reason }
}

pub(super) fn drafting(game: &Game) -> bool {
    matches!(game.formats26.as_deref(), Some(State::Draft(_)))
}

pub(super) fn validate_profile(game: &Game) -> Result<()> {
    let Some(state) = game.formats26.as_deref() else {
        return Ok(());
    };
    if game.seats26.is_some()
        || game.range.is_some()
        || game.players.iter().any(|p| p.variant22.is_some())
    {
        return Err(unsupported("801.2", "combinedFormats"));
    }
    match state {
        State::Draft(_) | State::Conspiracy(_) if game.teams26.is_some() => {
            Err(unsupported("905.3", "sharedConspiracy"))
        }
        State::Supplement(s) => match s.format {
            Format::Planechase { .. } if game.teams26.is_some() => {
                Err(unsupported("901.12", "sharedPlanarTurn"))
            }
            Format::Archenemy { .. } if game.giant() => {
                Err(unsupported("904.2a", "giantArchenemy"))
            }
            Format::Archenemy { .. } if game.players.len() > 2 && game.teams26.is_none() => {
                Err(unsupported("904.2", "archenemyRequiresSharedTurns"))
            }
            Format::Planechase { .. } | Format::Archenemy { .. } => Ok(()),
        },
        State::Draft(_) | State::Conspiracy(_) => Ok(()),
    }
}

pub(super) fn validate(game: &Game, ids: &mut HashSet<Id>, cards: &mut HashSet<Id>) -> Result<()> {
    let Some(state) = game.formats26.as_deref() else {
        return Ok(());
    };
    match state {
        State::Draft(d) => d.validate(game),
        State::Supplement(s) => s.validate(game, ids),
        State::Conspiracy(c) => c.validate(game, ids, cards),
    }
}

struct Source<'a> {
    id: Id,
    timestamp: u64,
    controller: Seat,
    name: &'a str,
    chosen: &'a [String],
    text: &'a Text,
}

fn sources(game: &Game) -> Result<Vec<Source<'_>>> {
    match game.formats26.as_deref() {
        Some(State::Supplement(s)) => s.sources(game),
        Some(State::Conspiracy(c)) => Ok(c
            .command
            .iter()
            .filter(|a| !a.hidden && game.live(a.owner))
            .map(|a| Source {
                id: a.source,
                timestamp: a.timestamp,
                controller: a.owner,
                name: &a.name,
                chosen: &a.names,
                text: &a.text,
            })
            .collect()),
        Some(State::Draft(_)) | None => Ok(Vec::new()),
    }
}

pub(super) fn latest(game: &Game) -> Option<u64> {
    match game.formats26.as_deref()? {
        State::Supplement(s) => s.active.iter().map(|a| a.timestamp).max(),
        State::Conspiracy(c) => c.command.iter().map(|a| a.timestamp).max(),
        State::Draft(_) => None,
    }
}

pub(super) fn project(game: &Game, layers: &mut Vec<LayerEffect>) -> Result<()> {
    for source in sources(game)? {
        for effect in &source.text.continuous {
            if layers.len() >= 128 {
                return Err(capacity());
            }
            let mut selector = effect.selector.clone();
            if effect.yours {
                selector = Selector::Both(
                    Box::new(selector),
                    Box::new(Selector::Controller(source.controller)),
                );
            }
            if effect.chosen {
                selector = Selector::Both(
                    Box::new(selector),
                    Box::new(Selector::Named(source.chosen.to_vec())),
                );
            }
            layers.push(LayerEffect {
                id: source.id,
                timestamp: source.timestamp,
                source: None,
                selector,
                changes: effect.changes.clone(),
                until_end: false,
            });
        }
    }
    Ok(())
}

// Only the trigger observer receives these objects; they never enter the field.
pub(super) fn listeners(game: &Game) -> Result<Vec<Object>> {
    Ok(sources(game)?
        .into_iter()
        .filter(|s| !s.text.triggers.is_empty())
        .map(|s| Object {
            id: s.id,
            card: s.id,
            owner: s.controller,
            controller: Some(s.controller),
            zone: Zone::Command,
            front: Face {
                name: s.name.to_owned(),
                triggers: s.text.triggers.clone(),
                ..Face::default()
            },
            back: None,
            split: None,
            meld: None,
            token: false,
            modal: false,
            commander: false,
            status: Permanent::default(),
        })
        .collect())
}

pub(super) fn view(game: &Game, viewer: Seat) -> Result<Value> {
    match game.formats26.as_deref().ok_or_else(|| invalid("format"))? {
        State::Draft(d) => Ok(d.view(viewer)),
        State::Conspiracy(c) => Ok(c.view(viewer, game)),
        State::Supplement(s) => {
            let exposed = s
                .exposed()
                .map(|card| json!({"name":card.name,"cardType":card.card_type}))
                .collect::<Vec<_>>();
            Ok(json!({"controller":s.controller(game)?,"exposed":exposed}))
        }
    }
}
