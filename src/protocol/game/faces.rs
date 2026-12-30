use super::*;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    CastMorph { card: Id, payment: Mana },
    TurnUp { object: Id, payment: Mana },
}

pub(super) fn perform(tx: &mut Tx, actor: Seat, instruction: Instruction) -> Result<()> {
    match instruction {
        Instruction::CastMorph { card, payment } => cast(tx, actor, card, payment),
        Instruction::TurnUp { object, payment } => turn_up(tx, actor, object, payment),
    }
}

fn anonymous() -> Face {
    Face {
        types: vec![Kind::Creature],
        power: 2,
        toughness: 2,
        ..Face::default()
    }
}

fn cast(tx: &mut Tx, actor: Seat, id: Id, payment: Mana) -> Result<()> {
    let card = tx.game.object_mut(id)?;
    if card.token || card.front.morph.is_none() {
        return Err(illegal("702.37d", "noMorph"));
    }
    // Use the normal casting path with only the alternative characteristics.
    // The temporary cost is a payment instruction, not a copiable mana cost.
    let mut masked = anonymous();
    masked.spell = Some(Ability {
        cost: Some(Cost {
            generic: 3,
            ..Cost::default()
        }),
        ..Ability::default()
    });
    let printed = std::mem::replace(&mut card.front, masked);
    casting::cast(
        tx,
        actor,
        id,
        Proposal {
            payment,
            ..Proposal::default()
        },
    )?;
    let frame = tx.game.stack.first_mut().ok_or(Stop::InvalidState {
        reason: "missingMorphSpell",
    })?;
    let source = frame.source;
    frame.last_known = Some(Box::new(anonymous()));
    let spell = tx.game.object_mut(source)?;
    spell.front = printed;
    spell.status.face_down = true;
    tx.emit(
        &["702.37c", "708.4"],
        "castMorph",
        json!({"source":source,"actor":actor}),
    );
    Ok(())
}

pub(super) fn resolve(tx: &mut Tx, id: Id, actor: Seat) -> Result<()> {
    // Relocation runs entry checks and observers before returning. Never let
    // those checks see the hidden front, even on the staged snapshot.
    let printed = std::mem::replace(&mut tx.game.object_mut(id)?.front, anonymous());
    let fresh = zones::relocate(
        tx,
        Movement {
            id,
            zone: Zone::Battlefield,
            player: actor,
            bottom: false,
        },
    )?;
    let permanent = tx.game.object_mut(fresh)?;
    permanent.front = printed;
    permanent.status.face_down = true;
    tx.emit(
        &["608.3a", "708.3", "708.4"],
        "enteredFaceDown",
        json!({"source":id,"object":fresh,"actor":actor}),
    );
    Ok(())
}

fn turn_up(tx: &mut Tx, actor: Seat, id: Id, payment: Mana) -> Result<()> {
    tx.spend()?;
    let before = layers::evaluate(&tx.game)?
        .into_iter()
        .find(|o| o.id == id && o.status.face_down && o.controller == Some(actor))
        .ok_or_else(|| illegal("702.37e", "notControlledFaceDown"))?;
    let latest = tx
        .game
        .objects
        .iter()
        .map(|o| o.status.timestamp)
        .chain(tx.game.layers.iter().map(|e| e.timestamp))
        .max()
        .unwrap_or(0);
    let mut preview = tx.game.clone();
    let status = &mut preview.object_mut(id)?.status;
    status.face_down = false;
    status.transformed = false;
    status.timestamp = latest.checked_add(1).ok_or_else(capacity)?;
    let after = layers::evaluate(&preview)?
        .into_iter()
        .find(|o| o.id == id)
        .ok_or(Stop::InvalidState { reason: "field" })?;
    let cost = after
        .front
        .morph
        .as_ref()
        .ok_or_else(|| illegal("702.37e", "noMorph"))?;
    if cost.life != 0 || cost.tap || cost.sacrifice || cost.discard != 0 || !cost.special.is_empty()
    {
        return Err(unsupported("702.37e", "nonManaMorph"));
    }
    if after
        .front
        .types
        .iter()
        .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
    {
        return Err(illegal("110.4", "notPermanent"));
    }
    let remaining = crate::progression::pay_exact(
        &cost.required,
        &tx.game.player(actor)?.mana,
        &payment,
        cost.generic,
    );
    let priority = tx.game.priority;
    let status = &mut tx.game.object_mut(id)?.status;
    if !crate::judge_faces::turn_up(
        crate::judge_faces::Permission {
            actor,
            controller: before.controller,
            priority,
            has_morph: after.front.morph.is_some(),
            paid: remaining.is_some(),
        },
        &mut status.face_down,
        &mut status.timestamp,
        latest,
    ) {
        return Err(illegal("702.37e", "cannotTurnUp"));
    }
    status.transformed = false;
    let control_changed = before.controller != after.controller;
    status.sick |= control_changed;
    if control_changed || !after.front.types.contains(&Kind::Creature) {
        let combat = &mut tx.game.combat;
        combat.attacks.retain(|a| a.attacker != id);
        combat
            .blocks
            .retain(|b| b.attacker != id && b.blocker != id);
        combat.first_strikers.retain(|&i| i != id);
        combat.blocked.retain(|&i| i != id);
    }
    tx.game.player_mut(actor)?.mana = remaining.ok_or_else(|| illegal("118.3", "manaPayment"))?;
    tx.emit(
        &["116.2b", "702.37e", "708.8", "613.7f"],
        "turnedUp",
        json!({"actor":actor,"object":id,"cost":cost,"payment":payment}),
    );
    Ok(())
}
