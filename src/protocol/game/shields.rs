use super::*;
use serde::Serialize;
use std::collections::HashSet;

const MAX_SHIELDS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Duration {
    EndOfStep,
    EndOfCombat,
    EndOfTurn,
    Game,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Rider {
    GainPrevented {},
    GainLife { amount: u64 },
    Draw { amount: u64 },
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Terms {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration: Option<Duration>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rider: Option<Rider>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Next {
        subject: Subject,
        amount: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        terms: Option<Terms>,
    },
    EachCreature {
        amount: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        terms: Option<Terms>,
    },
    NextFrom {
        subject: Subject,
        source: Subject,
        #[serde(skip_serializing_if = "Option::is_none")]
        terms: Option<Terms>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Shield {
    pub(super) id: Id,
    pub(super) controller: Seat,
    pub(super) target: Target,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) remaining: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) source: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) terms: Option<Terms>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) origin: Option<Id>,
}

pub(super) fn validate(game: &Game) -> Result<()> {
    if game.shields.len() > MAX_SHIELDS {
        return Err(capacity());
    }
    let mut ids = HashSet::new();
    for s in &game.shields {
        game.player(s.controller)?;
        if s.id == 0
            || s.id >= game.next_id
            || !ids.insert(s.id)
            || game.replacements.iter().any(|r| r.id == s.id)
        {
            return Err(Stop::InvalidState {
                reason: "shieldIdentity",
            });
        }
        // Retired identities stay inert until cleanup; neither targets nor
        // damage sources can refer to an object yet to be allocated.
        let permanent = |id| {
            id != 0
                && id < game.next_id
                && game
                    .objects
                    .iter()
                    .all(|o| o.id != id || o.zone == Zone::Battlefield)
        };
        let valid_target = match s.target {
            Target::Player(p) => game.player(p).is_ok(),
            Target::Object(id) => permanent(id),
        };
        let valid_pool = match (s.remaining, s.source) {
            (Some(n), None) => n > 0,
            (None, Some(id)) => permanent(id),
            _ => false,
        };
        if !valid_target
            || !valid_pool
            || s.origin.is_some_and(|id| {
                id == 0 || id >= game.next_id || s.terms.and_then(|t| t.rider).is_none()
            })
        {
            return Err(Stop::InvalidState { reason: "shield" });
        }
    }
    Ok(())
}

pub(super) fn expire(game: &mut Game, boundary: Duration) {
    game.shields.retain(|s| {
        s.terms
            .and_then(|t| t.duration)
            .unwrap_or(Duration::EndOfTurn)
            != boundary
    });
    game.replacements.retain(|r| {
        r.duration != Some(boundary) && !(r.until_end && boundary == Duration::EndOfTurn)
    });
    game.entry.retain(|r| r.duration != Some(boundary));
}

pub(super) fn local(game: &Game, actor: Seat, object: &Object) -> Result<bool> {
    let reached = range::reaches_object(game, actor, object);
    if !reached && object.front.types.contains(&Kind::Battle) && object.status.protector.is_none() {
        return Err(unsupported("801.2d", "battleProtector"));
    }
    Ok(reached)
}

fn install(
    tx: &mut Tx,
    frame: &Frame,
    target: Target,
    remaining: Option<u64>,
    source: Option<Id>,
    terms: Option<Terms>,
) -> Result<()> {
    if remaining == Some(0) {
        return Ok(());
    }
    if tx.game.shields.len() >= MAX_SHIELDS {
        return Err(capacity());
    }
    let id = loop {
        tx.spend()?;
        let id = tx.game.allocate()?;
        if !tx.game.replacements.iter().any(|r| r.id == id) {
            break id;
        }
    };
    let shield = Shield {
        id,
        controller: frame.controller,
        target,
        remaining,
        source,
        terms,
        origin: (frame.source != 0 && terms.and_then(|t| t.rider).is_some())
            .then_some(frame.source),
    };
    let rule = if source.is_some() { "615.8" } else { "615.7" };
    tx.emit(&["615.3", "615.4", rule], "shieldCreated", json!(shield));
    tx.game.shields.push(shield);
    Ok(())
}

pub(super) fn create(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    let actor = frame.controller;
    let (subject, remaining, from, terms) = match instruction {
        Instruction::EachCreature { amount, terms } => {
            tx.emit(&["615.11"], "shieldCreatures", json!({"amount":amount}));
            for o in layers::evaluate(&tx.game)? {
                tx.spend()?;
                if o.front.types.contains(&Kind::Creature) && local(&tx.game, actor, &o)? {
                    install(tx, frame, Target::Object(o.id), Some(*amount), None, *terms)?;
                }
            }
            return Ok(());
        }
        Instruction::Next {
            subject,
            amount,
            terms,
        } => (subject, Some(*amount), None, *terms),
        Instruction::NextFrom {
            subject,
            source,
            terms,
        } => (subject, None, Some(source), *terms),
    };
    let Some(target) = effects::subject(&tx.game, frame, subject)? else {
        return Ok(());
    };
    let field = layers::evaluate(&tx.game)?;
    let reaches = |id| {
        let o = field
            .iter()
            .find(|o| o.id == id)
            .ok_or_else(|| unsupported("615.2", "nonPermanentShieldSubject"))?;
        local(&tx.game, actor, o)
    };
    let in_range = match target {
        Target::Player(p) => range::in_range(&tx.game, actor, p),
        Target::Object(id) => reaches(id)?,
    };
    if !in_range {
        tx.emit(&["801.13b"], "shieldOutOfRange", json!({"target":target}));
        return Ok(());
    }
    let source = if let Some(from) = from {
        let Some(Target::Object(id)) = effects::subject(&tx.game, frame, from)? else {
            return Err(unsupported("609.7a", "shieldSource"));
        };
        if !reaches(id)? {
            return Err(illegal("801.5a", "shieldSourceOutOfRange"));
        }
        Some(id)
    } else {
        None
    };
    install(tx, frame, target, remaining, source, terms)
}
