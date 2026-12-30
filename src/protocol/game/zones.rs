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

pub(super) fn timestamp(game: &Game, fresh: Id) -> Result<u64> {
    let latest = game
        .objects
        .iter()
        .map(objects21::latest)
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
        let entrant = field_object(&field, id)?;
        defenders::enter(tx, entrant)?;
        entry_counters(tx, entrant)?;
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
    relocate_as(tx, movement, None)
}

// The callers check who may pay. Classify the sacrificed object before
// leaving, not by its printed face or by the destination of a zone move.
pub(super) fn sacrifice(tx: &mut Tx, id: Id) -> Result<Id> {
    let field = layers::evaluate(&tx.game)?;
    let permanent = field_object(&field, id)?;
    let actor = controller(permanent)?;
    let fresh = relocate(
        tx,
        Movement {
            id,
            zone: Zone::Graveyard,
            player: permanent.owner,
            bottom: false,
        },
    )?;
    if fresh != id
        && permanent
            .front
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Clue"))
    {
        settle::observe(
            tx,
            &field,
            Occurrence {
                event: Signal::SacrificedClue,
                actor,
                object: Some(id),
                related: Some(fresh),
            },
        )?;
    }
    Ok(fresh)
}

pub(super) fn relocate_as(
    tx: &mut Tx,
    movement: Movement,
    concealed: Option<hidden22::Origin>,
) -> Result<Id> {
    relocate_inner(tx, movement, false, concealed, |_, _| Ok(()))?
        .first()
        .copied()
        .ok_or(Stop::InvalidState {
            reason: "missingSuccessor",
        })
}

pub(super) fn relocate_many(tx: &mut Tx, movement: Movement) -> Result<Vec<Id>> {
    relocate_inner(tx, movement, false, None, |_, _| Ok(()))
}

// A returning group enters together. All survivor IDs must still be current;
// a second zone change is not a reason to go looking for the physical card.
pub(super) fn follow(tx: &mut Tx, ids: &[Id], zone: Zone, controller: Option<Seat>) -> Result<()> {
    if zone == Zone::Stack {
        return Err(unsupported("601.2", "moveToStack"));
    }
    let mut entrants = Vec::new();
    for &id in ids {
        tx.spend()?;
        let Some(card) = tx.game.objects.iter().find(|o| o.id == id && !o.token) else {
            continue;
        };
        if !matches!(card.zone, Zone::Graveyard | Zone::Exile | Zone::Command) {
            return Err(Stop::InvalidState {
                reason: "relatedZone",
            });
        }
        let movement = Movement {
            id,
            zone,
            player: controller.unwrap_or(card.owner),
            bottom: false,
        };
        let fresh = relocate_inner(tx, movement, true, None, |_, _| Ok(()))?;
        if zone == Zone::Battlefield {
            entrants.extend(fresh.into_iter().filter(|&next| next != id));
        }
    }
    if !entrants.is_empty() {
        enter(tx, &entrants)?;
    }
    Ok(())
}

pub(super) fn departure(
    tx: &mut Tx,
    field: &[Object],
    actor: Seat,
    id: Id,
    ids: &[Id],
) -> Result<()> {
    let (&first, rest) = ids.split_first().ok_or(Stop::InvalidState {
        reason: "missingSuccessor",
    })?;
    let zone = tx.game.object(first)?.zone;
    let hidden = !rest.is_empty() && matches!(zone, Zone::Hand | Zone::Library);
    let start = tx.game.waiting.len();
    for event in [Signal::Leaves, Signal::Dies] {
        if event == Signal::Dies && zone != Zone::Graveyard {
            continue;
        }
        settle::observe(
            tx,
            field,
            Occurrence {
                event,
                actor,
                object: Some(id),
                related: (!hidden).then_some(first),
            },
        )?;
    }
    // Include ordinary and delayed registrations, but not delayed abilities
    // that remember a different object. One trigger, not one per component.
    if !rest.is_empty() {
        for frame in &mut tx.game.waiting[start..] {
            if crate::judge_objects21::tracks(!hidden, id, first, frame.related) {
                frame.related_components.extend_from_slice(rest);
            }
        }
    }
    Ok(())
}

pub(super) fn relocate_with(
    tx: &mut Tx,
    movement: Movement,
    prepare: impl FnOnce(&mut Tx, Id) -> Result<()>,
) -> Result<Id> {
    relocate_inner(tx, movement, false, None, prepare)?
        .first()
        .copied()
        .ok_or(Stop::InvalidState {
            reason: "missingSuccessor",
        })
}

fn relocate_inner(
    tx: &mut Tx,
    movement: Movement,
    defer_entry: bool,
    concealed: Option<hidden22::Origin>,
    prepare: impl FnOnce(&mut Tx, Id) -> Result<()>,
) -> Result<Vec<Id>> {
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
    if variant22::in_deck(&tx.game, object) {
        return Err(unsupported("718.2", "movingUnopenedAttraction"));
    }
    let (from, owner, card, token) = (object.zone, object.owner, object.card, object.token);
    if !token
        && object.front.subtypes.iter().any(|s| s == "Attraction")
        && !matches!(zone, Zone::Battlefield | Zone::Exile | Zone::Command)
    {
        zone = Zone::Command;
    }
    let spell_face = object.stack_face();
    let spell_only =
        spell_face.types.contains(&Kind::Instant) || spell_face.types.contains(&Kind::Sorcery);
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
            instant_or_sorcery: concealed.is_none() && spell_only,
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
        Disposition::Stay => return Ok(vec![id]),
        Disposition::Position => {
            let id = if from == Zone::Library {
                choices22::reordered(tx, id)?
            } else {
                id
            };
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
            return Ok(vec![id]);
        }
        Disposition::Arrive => (),
    }
    let before = if from == Zone::Battlefield {
        layers::evaluate(&tx.game)?
    } else {
        Vec::new()
    };
    let new_id = tx.game.allocate()?;
    if tx.game.objects[index].status.melded.is_some()
        && (!tx.game.objects[index].status.earthbent.is_empty()
            || !tx.game.delayed.is_empty()
            || before.iter().any(|o| {
                o.front
                    .triggers
                    .iter()
                    .any(|t| matches!(t.event, Signal::Leaves | Signal::Dies))
            }))
    {
        return Err(unsupported("713.8c", "multipleRelatedCards"));
    }
    if new_id != dest.id {
        return Err(Stop::InvalidState { reason: "nextId" });
    }
    let time = timestamp(&tx.game, new_id)?;
    if from == Zone::Battlefield && tx.game.objects[index].status.concealed.is_some() {
        let card = &tx.game.objects[index];
        let owner = card.owner;
        tx.emit(
            &["708.9"],
            "revealed",
            json!({"object":id,"front":card.front}),
        );
        choices22::observe_reveal(tx, owner, id)?;
    }
    let mut object = tx.game.objects.remove(index);
    let merge = object.status.merged.take();
    let companion = object.status.melded.take();
    let earthbent = std::mem::take(&mut object.status.earthbent);
    object.id = dest.id;
    object.card = dest.card;
    object.zone = zone;
    object.controller = matches!(zone, Zone::Battlefield | Zone::Stack).then_some(dest.player);
    object.status = Permanent {
        sick: zone == Zone::Battlefield,
        face_down: concealed.is_some()
            || from == Zone::Stack && zone == Zone::Battlefield && object.status.face_down,
        concealed,
        transformed: from == Zone::Stack
            && zone == Zone::Battlefield
            && object.status.transformed
            && !object.status.face_down,
        timestamp: time,
        ..Permanent::default()
    };
    let successors = if let Some(merge) = merge {
        separate(tx, id, object, merge, player, bottom)?
    } else if bottom {
        tx.game.objects.push(object);
        vec![new_id]
    } else {
        tx.game.objects.insert(0, object);
        vec![new_id]
    };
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
    attachments::retire(tx, from == Zone::Battlefield, |host| {
        host == attachments::Host::Object(id)
    })?;
    if let Some(other) = companion {
        identity22::split(tx, new_id, *other, zone, player, bottom)?;
    }
    if from == Zone::Battlefield {
        let leaving = field_object(&before, id)?;
        if leaving.front.types.contains(&Kind::Battle) {
            defenders::remove_battle(&mut tx.game.combat, leaving)?;
        }
        leave_combat(tx, id);
        variant22::clear_bearer(&mut tx.game, id);
        for retained in layers::evaluate(&tx.game)? {
            tx.spend()?;
            if field_object(&before, retained.id)?.controller != retained.controller {
                tx.game.object_mut(retained.id)?.status.sick = true;
                leave_combat(tx, retained.id);
                variant22::clear_bearer(&mut tx.game, retained.id);
                if tx
                    .game
                    .combat
                    .attacks
                    .iter()
                    .any(|a| a.defender == Target::Object(retained.id))
                {
                    let previous = field_object(&before, retained.id)?;
                    if previous.front.types.contains(&Kind::Battle) {
                        defenders::remove_battle(&mut tx.game.combat, previous)?;
                    } else {
                        return Err(unsupported("506.4", "attackingNothing"));
                    }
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
        departure(tx, &before, actor, id, &successors)?;
        identity22::earth_returns(tx, id, new_id, zone, &earthbent)?;
    }
    if zone == Zone::Battlefield && !defer_entry {
        prepare(tx, new_id)?;
        enter(tx, &[new_id])?;
    }
    Ok(successors)
}

fn separate(
    tx: &mut Tx,
    old: Id,
    top: Object,
    merge: objects21::Merge,
    player: Seat,
    bottom: bool,
) -> Result<Vec<Id>> {
    let zone = top.zone;
    let owner = top.owner;
    let mut time = top.status.timestamp;
    let mut pieces = vec![top];
    for part in merge.under {
        tx.spend()?;
        pieces.push(Object {
            id: tx.game.allocate()?,
            card: part.card,
            meld: None,
            modal: false,
            owner,
            zone,
            controller: None,
            front: part.front,
            back: None,
            split: None,
            token: part.token,
            commander: false,
            status: Permanent::default(),
        });
    }
    let mut ids = Vec::new();
    for piece in &pieces {
        let fresh = crate::judge_objects21::successor(old, ids.last().copied(), piece.id).ok_or(
            Stop::InvalidState {
                reason: "componentIdentity",
            },
        )?;
        ids.push(fresh);
    }
    let mut ordered = Vec::new();
    while !pieces.is_empty() {
        tx.spend()?;
        let index = match zone {
            Zone::Library | Zone::Graveyard | Zone::Exile => {
                let (actor, rule) = if zone == Zone::Exile {
                    (player, "731.3b")
                } else {
                    (owner, "731.3a")
                };
                tx.choose(actor, rule, pieces.iter().map(|o| json!(o.card)).collect())?
            }
            _ => 0,
        };
        let mut piece = pieces.remove(index);
        piece.status.timestamp = time;
        ordered.push(piece);
        if !pieces.is_empty() {
            time = time.checked_add(1).ok_or_else(capacity)?;
        }
    }
    tx.emit(
        &["731.3", "731.3c", "400.7"],
        "separated",
        json!({"oldId":old,"successors":ids,"zone":zone}),
    );
    let offset = if bottom { tx.game.objects.len() } else { 0 };
    tx.game.objects.splice(offset..offset, ordered);
    Ok(ids)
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
        if !tx.game.objects.iter().any(|o| {
            objects21::contains(o, candidate)
                || o.status
                    .melded
                    .as_ref()
                    .is_some_and(|m| m.card == candidate)
        }) && !tx.game.players.iter().any(|p| {
            p.commander_damage.contains_key(&candidate)
                || p.commander_casts.contains_key(&candidate)
        }) && !tx
            .game
            .outside_cards
            .iter()
            .flatten()
            .any(|c| c.card == candidate)
        {
            break candidate;
        }
    };
    let time = timestamp(&tx.game, id)?;
    tx.game.objects.insert(
        0,
        Object {
            meld: None,
            modal: false,
            id,
            card: id,
            owner: player,
            zone: Zone::Battlefield,
            controller: Some(player),
            front: face,
            split: None,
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

pub(super) fn populate_double(tx: &mut Tx, player: Seat, original: Id) -> Result<Id> {
    // Project each face through layer one, not the evaluated battlefield
    // face, and install the orientation before any entry replacements.
    let mut snapshot = tx.game.clone();
    let transformed = snapshot.object(original)?.status.transformed;
    snapshot.object_mut(original)?.status.transformed = false;
    let front = layers::copiable(&snapshot, original)?;
    snapshot.object_mut(original)?.status.transformed = true;
    let back = layers::copiable(&snapshot, original)?;
    let id = insert_token(tx, player, front)?;
    let copy = tx.game.object_mut(id)?;
    copy.back = Some(back);
    copy.status.transformed = transformed;
    enter(tx, &[id])?;
    Ok(id)
}

pub(super) fn incubate(tx: &mut Tx, actor: Seat, face: Face, back: Face, count: u64) -> Result<Id> {
    let id = insert_token(tx, actor, face)?;
    tx.game.object_mut(id)?.back = Some(back);
    identity22::entry_plus(tx, id, count)?;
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
