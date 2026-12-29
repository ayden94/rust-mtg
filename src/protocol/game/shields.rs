use super::*;
use serde::Serialize;
use std::collections::HashSet;

const MAX_SHIELDS: usize = 128;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Next { subject: Subject, amount: u64 },
    EachCreature { amount: u64 },
    NextFrom { subject: Subject, source: Subject },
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
        if !valid_target || !valid_pool {
            return Err(Stop::InvalidState { reason: "shield" });
        }
    }
    Ok(())
}

pub(super) fn expire(game: &mut Game) {
    game.shields.clear();
}

pub(super) fn local(game: &Game, actor: Seat, object: &Object) -> Result<bool> {
    let reached = range::in_range(game, actor, object.controller.unwrap_or(object.owner));
    if !reached && object.front.types.contains(&Kind::Battle) {
        return Err(unsupported("801.2d", "battleProtector"));
    }
    Ok(reached)
}

fn install(
    tx: &mut Tx,
    controller: Seat,
    target: Target,
    remaining: Option<u64>,
    source: Option<Id>,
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
        controller,
        target,
        remaining,
        source,
    };
    let rule = if source.is_some() { "615.8" } else { "615.7" };
    tx.emit(&["615.3", "615.4", rule], "shieldCreated", json!(shield));
    tx.game.shields.push(shield);
    Ok(())
}

pub(super) fn create(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    let actor = frame.controller;
    let (subject, remaining, from) = match instruction {
        Instruction::EachCreature { amount } => {
            tx.emit(&["615.11"], "shieldCreatures", json!({"amount":amount}));
            for o in layers::evaluate(&tx.game)? {
                tx.spend()?;
                if o.front.types.contains(&Kind::Creature) && local(&tx.game, actor, &o)? {
                    install(tx, actor, Target::Object(o.id), Some(*amount), None)?;
                }
            }
            return Ok(());
        }
        Instruction::Next { subject, amount } => (subject, Some(*amount), None),
        Instruction::NextFrom { subject, source } => (subject, None, Some(source)),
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
    install(tx, actor, target, remaining, source)
}
