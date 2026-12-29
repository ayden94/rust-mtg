use super::*;
use crate::judge_attachments::{allowed, reattach, Attachment, Link};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Quality {
    Color(u8),
    Type(Kind),
    Subtype(String),
    Colorless,
    Everything,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Enchant {
    Permanent,
    Creature,
    Land,
    Artifact,
    OwnCreature,
    OpposingCreature,
}

pub fn zero(n: &u64) -> bool {
    *n == 0
}

fn kind(face: &Face) -> Attachment {
    let has = |name: &str| face.subtypes.iter().any(|s| s.eq_ignore_ascii_case(name));
    if has("Aura") && face.types.contains(&Kind::Enchantment) {
        Attachment::Aura
    } else if has("Equipment") && face.types.contains(&Kind::Artifact) {
        Attachment::Equipment
    } else if has("Fortification") && face.types.contains(&Kind::Artifact) {
        Attachment::Fortification
    } else {
        Attachment::Other
    }
}

fn matches_quality(source: &Face, q: &Quality) -> bool {
    match q {
        Quality::Color(c) => source.colors.contains(c),
        Quality::Type(t) => source.types.contains(t),
        Quality::Subtype(s) => source.subtypes.iter().any(|x| x.eq_ignore_ascii_case(s)),
        Quality::Colorless => source.colors.is_empty(),
        Quality::Everything => true,
    }
}

fn protected(host: &Face, source: &Face) -> bool {
    host.protection.iter().any(|q| matches_quality(source, q))
}

pub fn equipment(face: &Face) -> bool {
    matches!(kind(face), Attachment::Equipment)
}

pub fn can_block(attacker: &Face, blocker: &Face) -> bool {
    !protected(attacker, blocker)
}

pub fn prevents(game: &Game, adjustment: &Adjustment) -> Result<bool> {
    let Target::Object(id) = adjustment.target else {
        return Ok(false);
    };
    if adjustment.kind != Change::Damage {
        return Ok(false);
    }
    let field = layers::evaluate(game)?;
    let Some(host) = field.iter().find(|o| o.id == id) else {
        return Ok(false);
    };
    let source = field
        .iter()
        .find(|o| Some(o.id) == adjustment.source)
        .map(|o| &o.front)
        .or(adjustment.face.as_ref());
    Ok(source.is_some_and(|face| protected(&host.front, face)))
}

pub fn targetable(game: &Game, frame: &Frame, object: &Object) -> Result<bool> {
    if let [Effect::Equip { quality }] = frame.effects.as_slice() {
        if frame.spell
            || object.controller != Some(frame.controller)
            || !object.front.types.contains(&Kind::Creature)
            || quality
                .as_ref()
                .is_some_and(|q| !matches_quality(&object.front, q))
        {
            return Ok(false);
        }
    }
    if frame.spell {
        let source = game.object(frame.source)?;
        if matches!(kind(&source.front), Attachment::Aura)
            && !restriction(&source.front, frame.controller, object)?
        {
            return Ok(false);
        }
    }
    if object.front.protection.is_empty() {
        return Ok(true);
    }
    let field = layers::evaluate(game)?;
    let source = field
        .iter()
        .find(|o| o.id == frame.source)
        .map(|o| &o.front)
        .or(frame.last_known.as_deref());
    let Some(source) = source else {
        return Err(unsupported("702.16b", "missingSourceQuality"));
    };
    Ok(!protected(&object.front, source))
}

fn restriction(face: &Face, owner: Seat, host: &Object) -> Result<bool> {
    let creature = host.front.types.contains(&Kind::Creature);
    Ok(match face.enchant {
        Some(Enchant::Permanent) => true,
        Some(Enchant::Creature) => creature,
        Some(Enchant::Land) => host.front.types.contains(&Kind::Land),
        Some(Enchant::Artifact) => host.front.types.contains(&Kind::Artifact),
        Some(Enchant::OwnCreature) => creature && host.controller == Some(owner),
        Some(Enchant::OpposingCreature) => creature && host.controller != Some(owner),
        None => return Err(unsupported("303.4", "missingEnchantRestriction")),
    })
}

fn legal(item: &Object, host: &Object) -> Result<bool> {
    let attachment = kind(&item.front);
    let enchanted = matches!(attachment, Attachment::Aura)
        && restriction(&item.front, item.controller.unwrap_or(item.owner), host)?;
    Ok(allowed(Link {
        attachment,
        self_link: item.id == host.id,
        item_creature: item.front.types.contains(&Kind::Creature),
        host_creature: host.front.types.contains(&Kind::Creature),
        host_land: host.front.types.contains(&Kind::Land),
        enchanted,
        protected: protected(&host.front, &item.front),
    }))
}

pub fn aura_cast(game: &Game, face: &Face, frame: &Frame) -> Result<()> {
    if !matches!(kind(face), Attachment::Aura) {
        return Ok(());
    }
    let [Target::Object(id)] = frame.targets.as_slice() else {
        return Err(illegal("303.4a", "auraTarget"));
    };
    let field = layers::evaluate(game)?;
    let host = field
        .iter()
        .find(|o| o.id == *id)
        .ok_or_else(|| illegal("303.4a", "host"))?;
    if !restriction(face, frame.controller, host)? {
        return Err(illegal("303.4a", "enchantRestriction"));
    }
    Ok(())
}

pub fn attach(tx: &mut Tx, id: Id, host: Id) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let get = |key| field.iter().find(|o| o.id == key);
    let (Some(item), Some(recipient)) = (get(id), get(host)) else {
        return Ok(());
    };
    if !legal(item, recipient)? || item.status.attached_to == Some(host) {
        return Ok(());
    }
    let latest = field
        .iter()
        .map(|o| o.status.timestamp)
        .chain(tx.game.layers.iter().map(|e| e.timestamp))
        .max()
        .unwrap_or(0);
    let status = &mut tx.game.object_mut(id)?.status;
    let old = status.attached_to;
    if !reattach(&mut status.attached_to, host, &mut status.timestamp, latest) {
        return Err(capacity());
    }
    tx.emit(
        &["701.3a", "701.3b"],
        "attached",
        json!({"object":id,"previous":old,"host":host}),
    );
    Ok(())
}

pub fn detach(tx: &mut Tx, id: Id, rule: &'static str) -> Result<()> {
    if let Some(host) = tx.game.object_mut(id)?.status.attached_to.take() {
        tx.emit(&[rule], "detached", json!({"object":id,"host":host}));
    }
    Ok(())
}

pub fn on_entry(tx: &mut Tx, id: Id) -> Result<()> {
    let requested = tx.aura_target.take();
    let field = layers::evaluate(&tx.game)?;
    let item = field
        .iter()
        .find(|o| o.id == id)
        .ok_or(Stop::InvalidState { reason: "entrant" })?;
    if !matches!(kind(&item.front), Attachment::Aura) {
        return Ok(());
    }
    let mut candidates = Vec::new();
    for host in &field {
        tx.spend()?;
        if legal(item, host)? {
            candidates.push(host.id);
        }
    }
    let host = match requested {
        Some(h) if candidates.contains(&h) => h,
        Some(_) => return Err(unsupported("303.4i", "auraEntryChanged")),
        None if candidates.is_empty() => return Err(unsupported("303.4g", "noEnchantableObject")),
        None => {
            let seat = item.controller.unwrap_or(item.owner);
            let i = tx.choose(
                seat,
                "303.4f",
                candidates.iter().map(|x| json!(x)).collect(),
            )?;
            candidates[i]
        }
    };
    attach(tx, id, host)
}

pub enum Check {
    Keep,
    Detach(&'static str),
    Bury,
}

pub fn check(item: &Object, field: &[Object]) -> Result<Check> {
    let aura = matches!(kind(&item.front), Attachment::Aura);
    if let Some(id) = item.status.attached_to {
        if let Some(host) = field.iter().find(|o| o.id == id) {
            if legal(item, host)? {
                return Ok(Check::Keep);
            }
        }
        if !aura {
            return Ok(Check::Detach(match kind(&item.front) {
                Attachment::Equipment | Attachment::Fortification => "704.5n",
                _ => "704.5p",
            }));
        }
    }
    Ok(if aura { Check::Bury } else { Check::Keep })
}
