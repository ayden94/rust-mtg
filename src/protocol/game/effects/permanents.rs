use super::*;

fn timestamp(game: &Game) -> Result<u64> {
    zones::timestamp(game, 0)
}

pub(in crate::protocol::game) fn change_orientation(
    tx: &mut Tx,
    before: &Object,
    tapped: bool,
) -> Result<bool> {
    let status = &mut tx.game.object_mut(before.id)?.status;
    if status.tapped == tapped {
        return Ok(false);
    }
    status.tapped = tapped;
    if !tx.game.layers.is_empty() {
        update_combat(tx, before)?;
    }
    Ok(true)
}

pub(in crate::protocol::game) fn set_tapped(
    tx: &mut Tx,
    before: &Object,
    tapped: bool,
) -> Result<()> {
    if !change_orientation(tx, before, tapped)? {
        return Ok(());
    }
    let field = layers::evaluate(&tx.game)?;
    let actor = field
        .iter()
        .find(|o| o.id == before.id)
        .and_then(|o| o.controller)
        .ok_or(Stop::InvalidState {
            reason: "tapController",
        })?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event: if tapped {
                Signal::BecomesTapped
            } else {
                Signal::BecomesUntapped
            },
            actor,
            object: Some(before.id),
            related: Some(before.id),
        },
    )
}

pub(in crate::protocol::game) fn update_combat(tx: &mut Tx, before: &Object) -> Result<()> {
    let id = before.id;
    if tx.game.objects.iter().any(|o| {
        matches!(
            o.status.links23,
            Some(links23::Link::Paired { .. } | links23::Link::Hidden { .. })
        )
    }) {
        let field = layers::evaluate(&tx.game)?;
        links23::pair_cleanup(tx, &field)?;
    }
    let Some(after) = permanent(&tx.game, id)? else {
        return Ok(());
    };
    let control = after.controller != before.controller;
    if control {
        variant22::clear_bearer(&mut tx.game, id);
        counter23::control_changed(tx.game.object_mut(id)?);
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
    modify_for(tx, id, changes, false)
}

pub(in crate::protocol::game) fn modify_for(
    tx: &mut Tx,
    id: Id,
    changes: Vec<Modification>,
    until_end: bool,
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
        until_end,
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
    change_face(tx, Some(frame), id, convert)
}

pub(in crate::protocol::game) fn bound_face(tx: &mut Tx, id: Id) -> Result<()> {
    change_face(tx, None, id, false)
}

fn change_face(tx: &mut Tx, frame: Option<&Frame>, id: Id, convert: bool) -> Result<()> {
    let Some(before) = permanent(&tx.game, id)? else {
        return Ok(());
    };
    let o = tx.game.object(id)?;
    let Some(back) = &o.back else {
        return Ok(());
    };
    if frame.is_some()
        && before
            .front
            .traits23
            .as_ref()
            .is_some_and(|p| p.daybound || p.nightbound)
    {
        return Ok(());
    }
    let epoch = if let Some(frame) = frame.filter(|f| !f.spell && f.source == id) {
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
    // Read the projected face once, before combat updates or trigger observation.
    // In particular a copy or ability-loss layer can replace the printed text.
    if let Some(next) = permanent(&tx.game, id)? {
        if let Some(program) = &next.front.as_transforms {
            changes::apply(
                tx,
                Adjustment {
                    source: Some(id),
                    face: Some(next.front.clone()),
                    controller: next.controller.unwrap_or(next.owner),
                    target: Target::Object(id),
                    kind: Change::Plus,
                    amount: program.plus,
                    combat: false,
                },
            )?;
            tx.emit(
                &["701.27i"],
                "asTransforms",
                json!({"object":id,"plus":program.plus}),
            );
        }
    }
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
    if raw.status.concealed.is_none() {
        return Err(unsupported("708.8", "otherFaceDownOrigin"));
    }
    if faces::reveal_instead(tx, id)? {
        return Ok(());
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
    apply_replacing(tx, frame, id, effect, &mut Vec::new())
}

fn apply_replacing(
    tx: &mut Tx,
    frame: &Frame,
    id: Id,
    effect: &Effect,
    armor: &mut Vec<Id>,
) -> Result<()> {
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
                match status22::destruction(tx, &o)? {
                    status22::Destruction::Umbra(aura) => {
                        tx.spend()?;
                        tx.game.object_mut(id)?.status.damage = 0;
                        tx.emit(&["702.89a"], "umbraArmor", json!({"object":id,"aura":aura}));
                        if armor.contains(&aura) || armor.len() >= 32 {
                            return Err(unsupported("614.5", "nestedArmorDestruction"));
                        }
                        armor.push(aura);
                        return apply_replacing(tx, frame, aura, effect, armor);
                    }
                    status22::Destruction::Graveyard => {
                        tx.emit(&["701.8a"], "destroyed", json!({"object":id}));
                        (Zone::Graveyard, owner)
                    }
                    status22::Destruction::Exile => {
                        tx.emit(
                            &["614.6"],
                            "destructionReplaced",
                            json!({"object":id,"to":"exile"}),
                        );
                        (Zone::Exile, owner)
                    }
                    outcome => {
                        let regeneration = status22::regenerate(
                            tx,
                            &o,
                            matches!(outcome, status22::Destruction::Shield),
                        )?;
                        return status22::observe_regenerations(tx, &[regeneration]);
                    }
                }
            } else {
                let Sacrifice { player, .. } = effect else {
                    unreachable!()
                };
                if o.controller != Some(player.unwrap_or(frame.controller)) {
                    return Ok(());
                }
                tx.emit(&["701.21a"], "sacrificed", json!({"object":id}));
                return zones::sacrifice(tx, id).map(|_| ());
            }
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
    changes::simultaneous(tx, batch)?;
    let after = layers::evaluate(&tx.game)?;
    let participants: Vec<_> = after
        .iter()
        .filter(|o| o.id == a || o.id == b)
        .map(|o| Occurrence {
            event: Signal::Fights,
            actor: o.controller.unwrap_or(o.owner),
            object: Some(o.id),
            related: Some(o.id),
        })
        .collect();
    settle::observe_batch(tx, &after, &participants)
}
