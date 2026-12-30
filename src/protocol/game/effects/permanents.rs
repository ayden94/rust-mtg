use super::*;

fn timestamp(game: &Game) -> Result<u64> {
    zones::timestamp(game, 0)
}

pub(in crate::protocol::game) fn set_tapped(
    tx: &mut Tx,
    before: &Object,
    tapped: bool,
) -> Result<()> {
    tx.game.object_mut(before.id)?.status.tapped = tapped;
    if !tx.game.layers.is_empty() {
        update_combat(tx, before)?;
    }
    Ok(())
}

pub(in crate::protocol::game) fn update_combat(tx: &mut Tx, before: &Object) -> Result<()> {
    let id = before.id;
    let Some(after) = permanent(&tx.game, id)? else {
        return Ok(());
    };
    let control = after.controller != before.controller;
    if control {
        variant22::clear_bearer(&mut tx.game, id);
        tx.game.object_mut(id)?.status.sick = true;
    }
    let combat = &mut tx.game.combat;
    if control
        || !after.front.types.contains(&Kind::Creature)
        || after.front.types.contains(&Kind::Battle)
    {
        combat.attacks.retain(|a| a.attacker != id);
        combat
            .blocks
            .retain(|b| b.attacker != id && b.blocker != id);
        combat.first_strikers.retain(|i| *i != id);
        combat.blocked.retain(|i| *i != id);
    }
    if (control
        || [Kind::Planeswalker, Kind::Battle]
            .iter()
            .any(|k| before.front.types.contains(k) && !after.front.types.contains(k)))
        && combat
            .attacks
            .iter()
            .any(|a| a.defender == Target::Object(id))
    {
        if before.front.types.contains(&Kind::Battle)
            && !before.front.types.contains(&Kind::Planeswalker)
        {
            defenders::remove_battle(combat, before)?;
        } else {
            return Err(unsupported("506.4", "attackingNothing"));
        }
    }
    Ok(())
}

pub(in super::super) fn modify(tx: &mut Tx, id: Id, change: Modification) -> Result<()> {
    modify_many(tx, id, vec![change])
}

pub(in crate::protocol::game) fn modify_many(
    tx: &mut Tx,
    id: Id,
    changes: Vec<Modification>,
) -> Result<()> {
    let Some(before) = permanent(&tx.game, id)? else {
        return Ok(());
    };
    if changes
        .iter()
        .any(|change| matches!(change, Modification::Control(p) if !tx.game.live(*p)))
    {
        return Ok(());
    }
    let rule = match changes.first() {
        Some(Modification::Copy(_)) => "707.2",
        Some(Modification::Control(_)) => "613.1b",
        _ => "611.2c",
    };
    let timestamp = timestamp(&tx.game)?;
    let layer = loop {
        tx.spend()?;
        let fresh = tx.game.allocate()?;
        if !tx.game.layers.iter().any(|e| e.id == fresh) {
            break fresh;
        }
    };
    tx.game.layers.push(LayerEffect {
        id: layer,
        timestamp,
        source: None,
        selector: Selector::Object(id),
        changes,
        until_end: false,
    });
    update_combat(tx, &before)?;
    tx.emit(
        &[rule, "611.2a", "613.7b"],
        "modified",
        json!({"object":id,"layer":layer}),
    );
    Ok(())
}

pub(in crate::protocol::game) fn turn_face(
    tx: &mut Tx,
    frame: &Frame,
    id: Id,
    convert: bool,
) -> Result<()> {
    let Some(before) = permanent(&tx.game, id)? else {
        return Ok(());
    };
    let o = tx.game.object(id)?;
    let Some(back) = &o.back else {
        return Ok(());
    };
    let epoch = if !frame.spell && frame.source == id {
        Some(
            frame
                .transform_epoch
                .ok_or_else(|| unsupported("701.27g", "missingTransformHistory"))?,
        )
    } else {
        None
    };
    let Some(next_epoch) = crate::judge_faces::next_transform(o.status.transforms, epoch) else {
        if epoch.is_some_and(|seen| seen != o.status.transforms) {
            tx.emit(
                &["701.27g"],
                "transformAlreadyPerformed",
                json!({"object":id}),
            );
            return Ok(());
        }
        return Err(capacity());
    };
    let next = if o.status.transformed { &o.front } else { back };
    if o.status.face_down
        || o.meld.is_some()
        || o.status.cant_transform
        || next
            .types
            .iter()
            .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
    {
        return Ok(());
    }
    let time = timestamp(&tx.game)?;
    let status = &mut tx.game.object_mut(id)?.status;
    status.transformed = !status.transformed;
    status.transforms = next_epoch;
    status.timestamp = time;
    update_combat(tx, &before)?;
    if convert {
        tx.emit(
            &["701.28a", "701.28c", "613.7g"],
            "converted",
            json!({"object":id}),
        );
    } else {
        tx.emit(&["701.27a", "613.7g"], "transformed", json!({"object":id}));
    }
    let field = layers::evaluate(&tx.game)?;
    let controller = field
        .iter()
        .find(|o| o.id == id)
        .and_then(|o| o.controller)
        .ok_or(Stop::InvalidState {
            reason: "transformController",
        })?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event: Signal::ChangesFace,
            actor: controller,
            object: Some(id),
            related: Some(id),
        },
    )
}

pub(in crate::protocol::game) fn uncover(tx: &mut Tx, id: Id) -> Result<()> {
    let Some(before) = permanent(&tx.game, id)? else {
        return Ok(());
    };
    let raw = tx.game.object(id)?;
    if !raw.status.face_down {
        return Ok(());
    }
    let Some(origin) = raw.status.concealed else {
        return Err(unsupported("708.8", "otherFaceDownOrigin"));
    };
    if raw
        .front
        .types
        .iter()
        .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
    {
        tx.emit(
            &[if origin == hidden22::Origin::Cloak {
                "701.58g"
            } else {
                "701.40g"
            }],
            "revealed",
            json!({"object":id,"front":raw.front}),
        );
        let player = before.controller.unwrap_or(before.owner);
        return choices22::observe_reveal(tx, player, id);
    }
    let time = timestamp(&tx.game)?;
    let status = &mut tx.game.object_mut(id)?.status;
    status.face_down = false;
    status.concealed = None;
    status.transformed = false;
    status.timestamp = time;
    update_combat(tx, &before)?;
    let actor = permanent(&tx.game, id)?
        .and_then(|o| o.controller)
        .ok_or(Stop::InvalidState {
            reason: "turnUpController",
        })?;
    tx.emit(&["708.8"], "turnedUp", json!({"object":id}));
    hidden22::observe(tx, Signal::TurnedFaceUp, actor, Some(id))
}

pub(super) fn apply(tx: &mut Tx, frame: &Frame, id: Id, effect: &Effect) -> Result<()> {
    use Effect::*;
    let object = tx.game.object(id)?;
    let owner = object.owner;
    let from = object.zone;
    let (zone, player) = match effect {
        Move {
            zone: Zone::Stack, ..
        } => return Err(unsupported("601.2", "moveToStack")),
        Move { zone, .. } => (*zone, frame.controller),
        Counter { .. } => {
            if from != Zone::Stack || !tx.game.stack.iter().any(|f| f.spell && f.source == id) {
                return Ok(());
            }
            tx.emit(&["701.6a"], "countered", json!({"object":id}));
            (Zone::Graveyard, owner)
        }
        _ if from != Zone::Battlefield => return Ok(()),
        Destroy { .. } | Sacrifice { .. } => {
            let Some(o) = permanent(&tx.game, id)? else {
                return Ok(());
            };
            if matches!(effect, Destroy { .. }) {
                if o.front.keywords.contains(&Keyword::Indestructible) {
                    tx.emit(&["702.12b"], "indestructible", json!({"object":id}));
                    return Ok(());
                }
                if status22::regenerate(tx, &o)? {
                    return Ok(());
                }
                tx.emit(&["701.8a"], "destroyed", json!({"object":id}));
            } else if let Sacrifice { player, .. } = effect {
                if o.controller != Some(player.unwrap_or(frame.controller)) {
                    return Ok(());
                }
                tx.emit(&["701.21a"], "sacrificed", json!({"object":id}));
                return zones::sacrifice(tx, id).map(|_| ());
            }
            (Zone::Graveyard, owner)
        }
        Tap { .. } | Untap { .. } => {
            let tapped = matches!(effect, Tap { .. });
            if object.status.tapped != tapped {
                let before = permanent(&tx.game, id)?.ok_or(Stop::InvalidState {
                    reason: "tapSource",
                })?;
                set_tapped(tx, &before, tapped)?;
                let rule = if tapped { "701.26a" } else { "701.26b" };
                tx.emit(&[rule], "tapStatus", json!({"object":id,"tapped":tapped}));
            }
            return Ok(());
        }
        Transform { .. } => return turn_face(tx, frame, id, false),
        Modify { change, .. } => return modify(tx, id, change.clone()),
        _ => return Err(unsupported("608.2c", "objectEffect")),
    };
    let fresh = zones::relocate(
        tx,
        Movement {
            id,
            zone,
            player,
            bottom: false,
        },
    )?;
    if from == Zone::Stack && fresh != id {
        tx.game.stack.retain(|f| !f.spell || f.source != id);
    }
    Ok(())
}

pub(super) fn fight(tx: &mut Tx, a: Id, b: Id) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let fighter = |id| {
        field
            .iter()
            .find(|o| o.id == id && o.front.types.contains(&Kind::Creature))
    };
    let (Some(first), Some(second)) = (fighter(a), fighter(b)) else {
        return Ok(());
    };
    // Both amounts come from the pre-fight field, even with wither or infect.
    let mut batch = Vec::new();
    for (source, victim) in [(first, b), (second, a)] {
        tx.spend()?;
        batch.push(Adjustment {
            source: Some(source.id),
            face: Some(source.front.clone()),
            controller: source.controller.unwrap_or(source.owner),
            target: Target::Object(victim),
            kind: Change::Damage,
            amount: fight_damage(source.front.power, a == b),
            combat: false,
        });
        if a == b {
            break;
        }
    }
    tx.emit(
        &["701.14a", "701.14c", "701.14d"],
        "fight",
        json!({"first":a,"second":b}),
    );
    changes::simultaneous(tx, batch)
}
