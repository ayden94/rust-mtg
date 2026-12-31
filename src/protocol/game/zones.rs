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
        (
            Kind::Planeswalker,
            Change::Loyalty,
            price23::loyalty(entrant),
        ),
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
    enter_with_counters(tx, ids, 0)
}

fn prepare_entry(tx: &mut Tx, id: Id, plus: u64) -> Result<()> {
    let turn = tx.game.turn;
    let night = tx
        .game
        .traits23
        .as_ref()
        .is_some_and(|c| c.night == Some(true));
    let o = tx.game.object_mut(id)?;
    if !o.status.face_down
        && o.back.is_some()
        && night
        && o.front.traits23.as_ref().is_some_and(|p| p.daybound)
    {
        o.status.transformed = true;
    }
    if o.front
        .traits23
        .as_ref()
        .is_some_and(|p| !p.power_up.is_empty())
    {
        o.status
            .traits23
            .get_or_insert_with(Default::default)
            .entered_turn = Some(turn);
    }
    entry::replace(tx, id)?;
    counter23::enter(tx, id)?;
    let plus = plus
        .checked_add(origin23::counters(tx.game.object(id)?))
        .ok_or_else(capacity)?;
    if plus != 0 {
        let controller = controller(tx.game.object(id)?)?;
        changes::apply(
            tx,
            Adjustment {
                source: None,
                face: None,
                controller,
                target: Target::Object(id),
                kind: Change::Plus,
                amount: plus,
                combat: false,
            },
        )?;
    }
    attachments::on_entry(tx, id)
}

fn enter_with_counters(tx: &mut Tx, ids: &[Id], plus: u64) -> Result<()> {
    prepare_batch(tx, ids, plus)?;
    observe_entry(tx, ids)
}

pub(super) fn prepare_batch(tx: &mut Tx, ids: &[Id], plus: u64) -> Result<()> {
    if ids.len() > 1 && !tx.game.entry.is_empty() && !tx.game.batch_choices {
        return Err(unsupported("614.12", "simultaneousEntryReplacements"));
    }
    if ids.len() > 1 && (tx.game.batch_choices || counter23::isolate_batch(&tx.game, ids)?) {
        // Token creation inserts the batch at the front in reverse allocation
        // order. Project only the current entrant over the unchanged old field.
        let arrivals: Vec<_> = tx.game.objects.drain(..ids.len()).collect();
        let mut ready = Vec::with_capacity(ids.len());
        for (entrant, &id) in arrivals.into_iter().rev().zip(ids) {
            if entrant.id != id {
                return Err(Stop::InvalidState { reason: "entrant" });
            }
            tx.game.objects.push(entrant);
            prepare_entry(tx, id, plus)?;
            // Devour may add graveyard objects during the projection.
            let index = tx
                .game
                .objects
                .iter()
                .position(|o| o.id == id)
                .ok_or(Stop::InvalidState { reason: "entrant" })?;
            ready.push(tx.game.objects.remove(index));
        }
        tx.game.objects.splice(..0, ready.into_iter().rev());
    } else {
        for &id in ids {
            prepare_entry(tx, id, plus)?;
        }
    }
    Ok(())
}

// The exchange fixes the host, including for non-Auras. Check the actual
// prospective entrant after replacement, before any ETB observers run.
pub(super) fn enter_attached(
    tx: &mut Tx,
    movement: Movement,
    host: attachments::Host,
) -> Result<Option<Id>> {
    let old = movement.id;
    let ids = relocate_inner(tx, movement, true, Arrival::Normal, None, |_, _| Ok(()))?;
    let [id] = ids.as_slice() else {
        return Err(unsupported("701.12e", "multipleExchangeEntrants"));
    };
    if *id == old {
        return Ok(None);
    }
    entry::replace(tx, *id)?;
    counter23::enter(tx, *id)?;
    attachments::attach(tx, *id, host)?;
    if tx.game.object(*id)?.status.attached_to != Some(host) {
        return Ok(None);
    }
    observe_entry(tx, &ids)?;
    Ok(Some(*id))
}

pub(super) fn observe_entry(tx: &mut Tx, ids: &[Id]) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    traits23::permanent_ascend(tx, &field)?;
    for &id in ids {
        tx.spend()?;
        let entrant = field_object(&field, id)?;
        defenders::enter(tx, entrant)?;
        entry_counters(tx, entrant)?;
    }
    let field = layers::evaluate(&tx.game)?;
    for &id in ids {
        tx.spend()?;
        cast23::enter(tx, field_object(&field, id)?)?;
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

pub(super) fn discard(
    tx: &mut Tx,
    player: Seat,
    id: Id,
    required: Option<Kind>,
) -> Result<(Id, bool)> {
    let card = tx.game.object(id)?;
    if card.zone != Zone::Hand || card.owner != player || card.token {
        return Err(illegal("701.9a", "discardCard"));
    }
    let replacement = tx.game.player(player)?.discard_to_library;
    let madness = matches!(
        card.front.origin23.as_deref(),
        Some(origin23::Profile::Madness { .. })
    );
    if madness && replacement.is_some() {
        return Err(unsupported("702.35a", "competingDiscardReplacement"));
    }
    if replacement.is_some()
        && (card.commander || card.front.subtypes.iter().any(|s| s == "Attraction"))
    {
        return Err(unsupported("701.9c", "competingDiscardReplacement"));
    }
    let reveal = replacement.is_some_and(|r| r.reveal);
    let visible = reveal
        || choices22::public(&tx.game, id)
        || resource22::revealed(&tx.game, card)
        || tx.disclosures.contains(&(id, None));
    let defined =
        crate::judge_tokens22::discard_result(replacement.is_some(), visible, required.is_some())
            .ok_or_else(|| illegal("701.9c", "undefinedDiscardCost"))?;
    if let Some(kind) = required {
        if !definitions::inspect(&tx.game, id)?.types.contains(&kind) {
            return Err(illegal("118.3", "discardCostType"));
        }
    }
    if reveal {
        choices22::disclose(tx, player, id, None)?;
    }
    let zone = if replacement.is_some() {
        tx.emit(
            &["701.9c"],
            "discardReplacement",
            json!({"object":id,"defined":defined}),
        );
        Zone::Library
    } else if madness {
        Zone::Exile
    } else {
        Zone::Graveyard
    };
    let fresh = relocate(
        tx,
        Movement {
            id,
            zone,
            player,
            bottom: false,
        },
    )?;
    origin23::discarded(tx, fresh, player)?;
    let field = layers::evaluate(&tx.game)?;
    if field.iter().any(|o| {
        o.front
            .triggers
            .iter()
            .any(|t| t.event == Signal::CycledOrDiscarded)
    }) || !tx.game.delayed.is_empty()
    {
        settle::observe(
            tx,
            &field,
            Occurrence {
                event: Signal::CycledOrDiscarded,
                actor: player,
                object: Some(fresh),
                related: Some(fresh),
            },
        )?;
    }
    Ok((fresh, defined))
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

enum Arrival {
    Normal,
    Concealed(hidden22::Origin),
    BackLand,
}

pub(super) fn play_land(tx: &mut Tx, id: Id, player: Seat, back: bool) -> Result<Id> {
    let movement = Movement {
        id,
        player,
        zone: Zone::Battlefield,
        bottom: false,
    };
    if !back {
        return relocate(tx, movement);
    }
    let ids = relocate_inner(tx, movement, false, Arrival::BackLand, None, |_, _| Ok(()))?;
    match ids.as_slice() {
        [fresh] if *fresh != id => Ok(*fresh),
        _ => Err(unsupported("712.9", "backLandEntry")),
    }
}

pub(super) fn relocate_as(
    tx: &mut Tx,
    movement: Movement,
    concealed: Option<hidden22::Origin>,
) -> Result<Id> {
    let arrival = concealed.map_or(Arrival::Normal, Arrival::Concealed);
    relocate_inner(tx, movement, false, arrival, None, |_, _| Ok(()))?
        .first()
        .copied()
        .ok_or(Stop::InvalidState {
            reason: "missingSuccessor",
        })
}

pub(super) fn relocate_many(tx: &mut Tx, movement: Movement) -> Result<Vec<Id>> {
    relocate_inner(tx, movement, false, Arrival::Normal, None, |_, _| Ok(()))
}

pub(super) fn group_move(tx: &mut Tx, movement: Movement, before: &[Object]) -> Result<Vec<Id>> {
    relocate_inner(
        tx,
        movement,
        false,
        Arrival::Normal,
        Some(before),
        |_, _| Ok(()),
    )
}

// A returning group enters together. All survivor IDs must still be current;
// a second zone change is not a reason to go looking for the physical card.
pub(super) fn follow(tx: &mut Tx, ids: &[Id], zone: Zone, controller: Option<Seat>) -> Result<()> {
    follow_as(tx, ids, zone, controller, false)
}

pub(super) fn return_earthbent(tx: &mut Tx, ids: &[Id], controller: Seat) -> Result<()> {
    follow_as(tx, ids, Zone::Battlefield, Some(controller), true)
}

fn follow_as(
    tx: &mut Tx,
    ids: &[Id],
    zone: Zone,
    controller: Option<Seat>,
    tapped: bool,
) -> Result<()> {
    if zone == Zone::Stack {
        return Err(unsupported("601.2", "moveToStack"));
    }
    let mut entrants = Vec::new();
    for &id in ids {
        tx.spend()?;
        let Some(card) = tx.game.objects.iter().find(|o| o.id == id && !o.token) else {
            continue;
        };
        if tapped && !matches!(card.zone, Zone::Graveyard | Zone::Exile) {
            continue;
        }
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
        let fresh = relocate_inner(tx, movement, true, Arrival::Normal, None, |_, _| Ok(()))?;
        if zone == Zone::Battlefield {
            if tapped {
                for &new in &fresh {
                    if new != id {
                        tx.game.object_mut(new)?.status.tapped = true;
                    }
                }
            }
            entrants.extend(fresh.into_iter().filter(|&next| next != id));
        }
    }
    if !entrants.is_empty() {
        enter(tx, &entrants)?;
    }
    Ok(())
}

pub(super) fn split_hidden(game: &Game, ids: &[Id]) -> bool {
    ids.len() > 1
        && ids.iter().any(|&id| {
            game.object(id)
                .is_ok_and(|o| matches!(o.zone, Zone::Hand | Zone::Library))
        })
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
    let hidden = split_hidden(&tx.game, ids);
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
    relocate_inner(tx, movement, false, Arrival::Normal, None, prepare)?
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
    arrival: Arrival,
    group_before: Option<&[Object]>,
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
    if let Some(rule) = origin23::redirect(&tx.game.objects[index]) {
        if zone != Zone::Exile && zone != tx.game.objects[index].zone {
            tx.emit(
                &[rule],
                "exileInstead",
                json!({"object":id,"insteadOf":zone}),
            );
            zone = Zone::Exile;
        }
    }
    if tx.game.objects[index].zone == Zone::Stack
        && tx.game.objects[index].status.active23.beamed
        && !matches!(zone, Zone::Stack | Zone::Exile)
    {
        tx.emit(
            &["702.196a"],
            "beamExile",
            json!({"object":id,"insteadOf":zone}),
        );
        zone = Zone::Exile;
    }
    let object = &tx.game.objects[index];
    if traits23::phased_out(object) {
        return Err(illegal("702.26b", "phasedOutObject"));
    }
    if object.zone == Zone::Command && object.front.types.contains(&Kind::Conspiracy) {
        tx.emit(&["315.3"], "conspiracyRemains", json!({"object":id}));
        return Ok(vec![id]);
    }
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
    let back_land = matches!(arrival, Arrival::BackLand);
    let concealed = match arrival {
        Arrival::Concealed(origin) => Some(origin),
        _ => None,
    };
    let spell_face = if back_land {
        object
            .back
            .as_ref()
            .filter(|_| object.modal)
            .ok_or_else(|| illegal("712.9", "notModalBack"))?
    } else {
        object.stack_face()
    };
    let spell_only =
        spell_face.types.contains(&Kind::Instant) || spell_face.types.contains(&Kind::Sorcery);
    let primary_commander = object.commander;
    let mate_commander = object.status.melded.as_ref().is_some_and(|m| m.commander);
    let mut mate_zone = zone;
    if tx.game.variant == Variant::Commander
        && (primary_commander || mate_commander)
        && matches!(zone, Zone::Library | Zone::Hand)
    {
        let chosen = tx.choose(owner, "903.9b", vec![json!(zone), json!(Zone::Command)])? == 1;
        let (first, second) =
            crate::judge_faces22::redirect(primary_commander, mate_commander, chosen);
        if first {
            zone = Zone::Command;
        }
        if second {
            mate_zone = Zone::Command;
        }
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
    let snapshot = if group_before.is_none()
        && (from == Zone::Battlefield
            || tx
                .game
                .objects
                .iter()
                .any(|o| o.status.attached_to == Some(attachments::Host::Object(id))))
    {
        layers::evaluate(&tx.game)?
    } else {
        Vec::new()
    };
    let before = group_before.unwrap_or(&snapshot);
    if from != Zone::Battlefield
        && (tx
            .game
            .stack
            .iter()
            .chain(&tx.game.waiting)
            .any(|f| !f.spell && f.source == id)
            || tx.game.delayed.iter().any(|d| d.source == id))
    {
        let mut last = tx.game.objects[index].clone();
        last.front = definitions::inspect(&tx.game, id)?;
        remember_departure(tx, &last, last.controller.unwrap_or(owner));
    }
    let new_id = tx.game.allocate()?;
    if tx.game.objects[index].status.melded.is_some()
        && !tx.game.objects[index].status.earthbent.is_empty()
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
    // The group snapshot identifies observers, but an earlier host exit
    // in this group may already have consumed the departing item's link.
    let attached_to = object.status.attached_to;
    if let Some(key) = object.status.suspected_layer {
        tx.game.layers.retain(|e| e.id != key);
    }
    let merge = object.status.merged.take();
    let companion = object.status.melded.take();
    let earthbent = std::mem::take(&mut object.status.earthbent);
    let history = origin23::carry(&object, zone);
    object.id = dest.id;
    object.card = dest.card;
    object.zone = zone;
    let spell_copy = object.status.spell_copy;
    if spell_copy && zone == Zone::Battlefield {
        object.token = true;
    }
    object.controller = matches!(zone, Zone::Battlefield | Zone::Stack).then_some(dest.player);
    object.status = Permanent {
        counter23: if from == Zone::Stack && zone == Zone::Battlefield {
            object.status.counter23
        } else {
            counter23::History::default()
        },
        bestowed: object.status.bestowed && from == Zone::Stack && zone == Zone::Battlefield,
        offspring_paid: if from == Zone::Stack && zone == Zone::Battlefield {
            object.status.offspring_paid
        } else {
            Vec::new()
        },
        price23: if from == Zone::Stack && zone == Zone::Battlefield {
            object.status.price23.take()
        } else {
            None
        },
        origin23: history,
        spell_copy: spell_copy && zone != Zone::Battlefield,
        sick: zone == Zone::Battlefield,
        face_down: concealed.is_some()
            || from == Zone::Stack && zone == Zone::Battlefield && object.status.face_down,
        concealed,
        transformed: back_land
            || from == Zone::Stack
                && zone == Zone::Battlefield
                && object.status.transformed
                && !object.status.face_down,
        timestamp: time,
        ..Permanent::default()
    };
    let mut successors = if let Some(merge) = merge {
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
    if let Some(host) = attached_to {
        attachments::unattached(tx, before, field_object(before, id)?, host, "701.3d")?;
    }
    attachments::retire_hosts(tx, before, from == Zone::Battlefield, |host| {
        host == attachments::Host::Object(id)
    })?;
    if let Some(other) = companion {
        successors.push(identity22::split(
            tx, new_id, *other, mate_zone, player, bottom,
        )?);
    }
    if from == Zone::Battlefield {
        let leaving = field_object(before, id)?;
        if zone == Zone::Graveyard {
            tx.game.cast23.graves = tx.game.cast23.graves.checked_add(1).ok_or_else(capacity)?;
        }
        if leaving.front.types.contains(&Kind::Battle) {
            defenders::remove_battle(&mut tx.game.combat, leaving)?;
        }
        leave_combat(tx, id);
        for encoded in &mut tx.game.objects {
            if encoded.status.encoded_on == Some(id) {
                encoded.status.encoded_on = None;
            }
        }
        variant22::clear_bearer(&mut tx.game, id);
        if group_before.is_none() {
            reconcile_control(tx, before)?;
        }
        // A source can change after activation. An independent ability
        // remembers its last evaluated face, not its face at activation.
        let last = field_object(before, id)?;
        let actor = controller(last)?;
        remember_departure(tx, last, actor);
        if group_before.is_none() {
            departure(tx, before, actor, id, &successors)?;
        }
        identity22::earth_returns(tx, id, &successors, zone, &earthbent)?;
    }
    if zone == Zone::Battlefield && !defer_entry {
        prepare(tx, new_id)?;
        enter(tx, &[new_id])?;
    }
    Ok(successors)
}

pub(super) fn reconcile_control(tx: &mut Tx, before: &[Object]) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    links23::pair_cleanup(tx, &field)?;
    for retained in field {
        tx.spend()?;
        let previous = field_object(before, retained.id)?;
        if previous.controller != retained.controller {
            counter23::control_changed(tx.game.object_mut(retained.id)?);
            leave_combat(tx, retained.id);
            variant22::clear_bearer(&mut tx.game, retained.id);
            if tx
                .game
                .combat
                .attacks
                .iter()
                .any(|a| a.defender == Target::Object(retained.id))
            {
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
    Ok(())
}

pub(super) fn remember_departure(tx: &mut Tx, last: &Object, actor: Seat) {
    counter23::departed(&mut tx.game, last);
    let id = last.id;
    tx.departed.insert(id, (last.front.clone(), actor));
    if let Some(x) = last.status.monstrous_count {
        tx.departed_monstrous.insert(id, x);
    }
    for delayed in &mut tx.game.delayed {
        if delayed.source == id {
            delayed.last_known = Some(Box::new(last.front.clone()));
            delayed.last_controller = Some(actor);
            delayed.last_monstrous_x = last.status.monstrous_count;
        }
    }
    for frame in tx.game.stack.iter_mut().chain(tx.game.waiting.iter_mut()) {
        if let Some(battle23::Pending::Enlist(recruit, power)) = &mut frame.battle23 {
            if *recruit == id {
                *power = last.front.power;
            }
        }
        active23::remember(frame, last);
        if !frame.spell && frame.source == id {
            frame.last_known = Some(Box::new(last.front.clone()));
            frame.last_controller = Some(actor);
            frame.last_monstrous_x = last.status.monstrous_count;
        }
    }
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

pub(super) fn insert_token(tx: &mut Tx, player: Seat, face: Face) -> Result<Id> {
    tx.spend()?;
    if !tx.game.live(player) {
        return Err(illegal("111.2", "tokenOwner"));
    }
    if face.types.contains(&Kind::Instant) || face.types.contains(&Kind::Sorcery) {
        return Err(unsupported("111.5", "tokenCannotEnter"));
    }
    let id = synthetic_id(tx)?;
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

// Spell copies and tokens must not alias physical card numbers.
pub(super) fn synthetic_id(tx: &mut Tx) -> Result<Id> {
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
    Ok(id)
}

pub(super) fn create(tx: &mut Tx, player: Seat, face: Face) -> Result<Id> {
    create_group(tx, player, face, None, false, 0, (1, false))
}

#[derive(Clone, Debug, serde::Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenCopies {
    pub(super) count: u16,
    original: Box<Face>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    back: Option<Box<Face>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    transformed: bool,
}

impl TokenCopies {
    pub(super) fn of(game: &Game, id: Id, count: u16) -> Result<Self> {
        let source = game.object(id)?;
        let mut front = layers::copiable(game, id)?;
        let mut back = None;
        let mut transformed = false;
        if source.back.is_some() && !source.status.face_down {
            // 707.8a: project both sides at layer one, without copying
            // the payments or counters of the permanent being copied.
            transformed = source.status.transformed;
            let mut snapshot = game.clone();
            snapshot.object_mut(id)?.status.transformed = !transformed;
            let mut other = layers::copiable(&snapshot, id)?;
            if transformed {
                std::mem::swap(&mut front, &mut other);
            }
            back = Some(Box::new(other));
        }
        Ok(Self {
            count,
            original: Box::new(front),
            back,
            transformed,
        })
    }

    pub(super) fn create(self, tx: &mut Tx, player: Seat) -> Result<Id> {
        create_group(
            tx,
            player,
            *self.original,
            self.back.map(|face| *face),
            self.transformed,
            0,
            (self.count, false),
        )
    }
}

pub(super) fn incubate(tx: &mut Tx, actor: Seat, face: Face, back: Face, count: u64) -> Result<Id> {
    create_group(tx, actor, face, Some(back), false, count, (1, false))
}

pub(super) fn create_batch(tx: &mut Tx, player: Seat, face: Face, count: u16) -> Result<()> {
    if count == 0 {
        return Ok(());
    }
    create_group(tx, player, face, None, false, 0, (count, false)).map(|_| ())
}

pub(super) fn create_tapped(tx: &mut Tx, player: Seat, face: Face) -> Result<()> {
    create_group(tx, player, face, None, false, 0, (1, true)).map(|_| ())
}

fn create_group(
    tx: &mut Tx,
    player: Seat,
    front: Face,
    back: Option<Face>,
    transformed: bool,
    plus: u64,
    (requested, tapped): (u16, bool),
) -> Result<Id> {
    let raw = if transformed {
        back.as_ref().unwrap_or(&front)
    } else {
        &front
    };
    let count = creation_count(tx, player, raw, requested)?;
    let mut ids = Vec::new();
    for _ in 0..count {
        if tx.game.objects.len() >= 4096 {
            return Err(capacity());
        }
        let id = insert_token(tx, player, front.clone())?;
        let token = tx.game.object_mut(id)?;
        token.back.clone_from(&back);
        token.status.transformed = transformed;
        token.status.tapped = tapped;
        if !tx.game.batch_choices {
            identity22::entry_plus(tx, id, plus)?;
        }
        ids.push(id);
    }
    let initial = if tx.game.batch_choices { plus } else { 0 };
    enter_with_counters(tx, &ids, initial)?;
    ids.first().copied().ok_or_else(capacity)
}

pub(super) fn creation_count(tx: &mut Tx, player: Seat, raw: &Face, requested: u16) -> Result<u32> {
    let doubles = tx
        .game
        .player(player)?
        .double_tokens_of_type
        .is_some_and(|kind| raw.types.contains(&kind));
    let count = crate::judge_tokens22::creation_count(requested, doubles);
    if doubles {
        tx.emit(
            &["701.7b"],
            "creationReplacement",
            json!({"player":player,"requested":requested,"count":count}),
        );
    }
    Ok(count)
}
