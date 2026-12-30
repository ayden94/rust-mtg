use super::*;
use crate::judge_zones::{destination, Disposition, Place};

fn place(zone: Zone) -> Place {
    match zone {
        Zone::Library => Place::Library,
        Zone::Hand => Place::Hand,
        Zone::Battlefield => Place::Battlefield,
        Zone::Graveyard => Place::Graveyard,
        Zone::Stack => Place::Stack,
        Zone::Exile => Place::Exile,
        Zone::Command => Place::Command,
    }
}

fn field_object(field: &[Object], id: Id) -> Result<&Object> {
    field
        .iter()
        .find(|o| o.id == id)
        .ok_or(Stop::InvalidState { reason: "field" })
}

fn controller(o: &Object) -> Result<Seat> {
    o.controller.ok_or(Stop::InvalidState {
        reason: "controller",
    })
}

fn timestamp(game: &Game, fresh: Id) -> Result<u64> {
    let latest = game
        .objects
        .iter()
        .map(|o| o.status.timestamp)
        .chain(game.layers.iter().map(|e| e.timestamp))
        .max()
        .unwrap_or(0);
    Ok(fresh.max(latest.checked_add(1).ok_or_else(capacity)?))
}

fn entry_counters(tx: &mut Tx, entrant: &Object) -> Result<()> {
    let face = &entrant.front;
    for (ty, kind, amount) in [
        (Kind::Planeswalker, Change::Loyalty, face.loyalty),
        (Kind::Battle, Change::Defense, face.defense),
    ] {
        if face.types.contains(&ty) && amount > 0 {
            changes::apply(
                tx,
                Adjustment {
                    source: Some(entrant.id),
                    face: Some(face.clone()),
                    controller: controller(entrant)?,
                    target: Target::Object(entrant.id),
                    kind,
                    amount,
                    combat: false,
                },
            )?;
        }
    }
    Ok(())
}

fn enter(tx: &mut Tx, ids: &[Id]) -> Result<()> {
    if ids.len() > 1 && !tx.game.entry.is_empty() && !tx.game.batch_choices {
        return Err(unsupported("614.12", "simultaneousEntryReplacements"));
    }
    if ids.len() > 1 && tx.game.batch_choices {
        // Token creation inserts the batch at the front in reverse allocation
        // order. Project only the current entrant over the unchanged old field.
        let arrivals: Vec<_> = tx.game.objects.drain(..ids.len()).collect();
        let mut ready = Vec::with_capacity(ids.len());
        for (entrant, &id) in arrivals.into_iter().rev().zip(ids) {
            if entrant.id != id {
                return Err(Stop::InvalidState { reason: "entrant" });
            }
            tx.game.objects.push(entrant);
            entry::replace(tx, id)?;
            attachments::on_entry(tx, id)?;
            let entrant = tx
                .game
                .objects
                .pop()
                .ok_or(Stop::InvalidState { reason: "entrant" })?;
            ready.push(entrant);
        }
        tx.game.objects.splice(..0, ready.into_iter().rev());
    } else {
        for &id in ids {
            entry::replace(tx, id)?;
            attachments::on_entry(tx, id)?;
        }
    }
    let field = layers::evaluate(&tx.game)?;
    for &id in ids {
        tx.spend()?;
        entry_counters(tx, field_object(&field, id)?)?;
    }
    let field = layers::evaluate(&tx.game)?;
    for &id in ids {
        tx.spend()?;
        settle::observe(
            tx,
            &field,
            Occurrence {
                event: Signal::Enters,
                actor: controller(field_object(&field, id)?)?,
                object: Some(id),
                related: Some(id),
            },
        )?;
    }
    Ok(())
}

fn leave_combat(tx: &mut Tx, id: Id) {
    let combat = &mut tx.game.combat;
    // If the attacked permanent left, the attacker remains in combat, attacking
    // nothing (506.4c). Its defender's retired object id cannot be reused.
    combat.attacks.retain(|a| a.attacker != id);
    combat
        .blocks
        .retain(|b| b.attacker != id && b.blocker != id);
    combat.blocked.retain(|a| *a != id);
    combat.first_strikers.retain(|a| *a != id);
}

pub(super) fn relocate(tx: &mut Tx, movement: Movement) -> Result<Id> {
    tx.spend()?;
    let Movement {
        id,
        mut zone,
        player,
        bottom,
    } = movement;
    tx.game.player(player)?;
    let index = tx
        .game
        .objects
        .iter()
        .position(|o| o.id == id)
        .ok_or_else(|| illegal("400.7", "unknownObject"))?;
    let object = &tx.game.objects[index];
    let (from, owner, card, token) = (object.zone, object.owner, object.card, object.token);
    let spell_only =
        object.front.types.contains(&Kind::Instant) || object.front.types.contains(&Kind::Sorcery);
    if tx.game.variant == Variant::Commander
        && object.commander
        && matches!(zone, Zone::Library | Zone::Hand)
        && tx.choose(owner, "903.9b", vec![json!(zone), json!(Zone::Command)])? == 1
    {
        zone = Zone::Command;
    }
    let dest = destination(
        crate::judge_zones::Source {
            zone: place(from),
            token,
            instant_or_sorcery: spell_only,
            id,
            card,
            owner,
        },
        place(zone),
        tx.game.next_id,
        player,
    )
    .ok_or(Stop::InvalidState { reason: "nextId" })?;
    match dest.disposition {
        Disposition::Stay => return Ok(id),
        Disposition::Position => {
            let object = tx.game.objects.remove(index);
            tx.irreversible = true;
            if bottom {
                tx.game.objects.push(object);
            } else {
                tx.game.objects.insert(0, object);
            }
            tx.emit(
                &["400.5"],
                "positioned",
                json!({"object":id,"player":dest.player,"bottom":bottom}),
            );
            return Ok(id);
        }
        Disposition::Arrive => (),
    }
    let before = if from == Zone::Battlefield {
        layers::evaluate(&tx.game)?
    } else {
        Vec::new()
    };
    let new_id = tx.game.allocate()?;
    if new_id != dest.id {
        return Err(Stop::InvalidState { reason: "nextId" });
    }
    let time = timestamp(&tx.game, new_id)?;
    let mut object = tx.game.objects.remove(index);
    object.id = dest.id;
    object.card = dest.card;
    object.zone = zone;
    object.controller = matches!(zone, Zone::Battlefield | Zone::Stack).then_some(dest.player);
    object.status = Permanent {
        sick: zone == Zone::Battlefield,
        face_down: from == Zone::Stack && zone == Zone::Battlefield && object.status.face_down,
        timestamp: time,
        ..Permanent::default()
    };
    if bottom {
        tx.game.objects.push(object);
    } else {
        tx.game.objects.insert(0, object);
    }
    if zone == Zone::Library || (from == Zone::Library && zone != Zone::Stack) {
        tx.irreversible = true;
    }
    let rule = match (from, zone) {
        (Zone::Exile, Zone::Exile) => "400.8",
        (Zone::Command, Zone::Command) => "400.10",
        _ => "400.7",
    };
    tx.emit(
        &[rule, "400.3", "122.2"],
        "moved",
        json!({"oldId":id,"newId":new_id,"card":card,"from":from,"to":zone,"player":dest.player}),
    );
    if from == Zone::Battlefield {
        leave_combat(tx, id);
        for retained in layers::evaluate(&tx.game)? {
            tx.spend()?;
            if field_object(&before, retained.id)?.controller != retained.controller {
                tx.game.object_mut(retained.id)?.status.sick = true;
                leave_combat(tx, retained.id);
                if tx
                    .game
                    .combat
                    .attacks
                    .iter()
                    .any(|a| a.defender == Target::Object(retained.id))
                {
                    return Err(unsupported("506.4", "attackingNothing"));
                }
                tx.emit(
                    &["302.6", "506.4"],
                    "controlReverted",
                    json!({"object":retained.id,"controller":retained.controller}),
                );
            }
        }
        // A source can change after activation. An independent ability
        // remembers its last evaluated face, not its face at activation.
        let last = field_object(&before, id)?;
        let actor = controller(last)?;
        tx.departed.insert(id, (last.front.clone(), actor));
        for delayed in &mut tx.game.delayed {
            if delayed.source == id {
                delayed.last_known = Some(Box::new(last.front.clone()));
                delayed.last_controller = Some(actor);
            }
        }
        for frame in tx.game.stack.iter_mut().chain(tx.game.waiting.iter_mut()) {
            if !frame.spell && frame.source == id {
                frame.last_known = Some(Box::new(last.front.clone()));
                frame.last_controller = Some(actor);
            }
        }
        for i in 0..tx.game.objects.len() {
            tx.spend()?;
            let status = &mut tx.game.objects[i].status;
            if status.attached_to == Some(id) {
                status.attached_to = None;
            }
        }
        for event in [Signal::Leaves, Signal::Dies] {
            if event == Signal::Dies && zone != Zone::Graveyard {
                continue;
            }
            settle::observe(
                tx,
                &before,
                Occurrence {
                    event,
                    actor,
                    object: Some(id),
                    related: Some(new_id),
                },
            )?;
        }
    }
    if zone == Zone::Battlefield {
        enter(tx, &[new_id])?;
    }
    Ok(new_id)
}

fn insert_token(tx: &mut Tx, player: Seat, face: Face) -> Result<Id> {
    tx.spend()?;
    if !tx.game.live(player) {
        return Err(illegal("111.2", "tokenOwner"));
    }
    if face.types.contains(&Kind::Instant) || face.types.contains(&Kind::Sorcery) {
        return Err(unsupported("111.5", "tokenCannotEnter"));
    }
    // A snapshot's physical card numbers need not share the object-id cursor.
    let id = loop {
        tx.spend()?;
        let candidate = tx.game.allocate()?;
        if !tx.game.objects.iter().any(|o| o.card == candidate)
            && !tx.game.players.iter().any(|p| {
                p.commander_damage.contains_key(&candidate)
                    || p.commander_casts.contains_key(&candidate)
            })
        {
            break candidate;
        }
    };
    let time = timestamp(&tx.game, id)?;
    tx.game.objects.insert(
        0,
        Object {
            id,
            card: id,
            owner: player,
            zone: Zone::Battlefield,
            controller: Some(player),
            front: face,
            back: None,
            token: true,
            commander: false,
            status: Permanent {
                sick: true,
                timestamp: time,
                ..Permanent::default()
            },
        },
    );
    tx.emit(
        &["111.2", "701.7a"],
        "tokenCreated",
        json!({"id":id,"controller":player}),
    );
    Ok(id)
}

pub(super) fn create(tx: &mut Tx, player: Seat, face: Face) -> Result<Id> {
    let id = insert_token(tx, player, face)?;
    enter(tx, &[id])?;
    Ok(id)
}

pub(super) fn create_batch(tx: &mut Tx, player: Seat, face: Face, count: u16) -> Result<()> {
    if count == 0 {
        return Ok(());
    }
    let mut ids = Vec::new();
    for _ in 0..count {
        ids.push(insert_token(tx, player, face.clone())?);
    }
    enter(tx, &ids)
}
