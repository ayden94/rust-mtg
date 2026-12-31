use super::*;
use crate::judge_settle::{cancel_pairs, creature_fate, CreatureFate};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn observe(tx: &mut Tx, field: &[Object], occurrence: Occurrence) -> Result<()> {
    if tx.deferred_departure.is_some()
        && occurrence.object == tx.deferred_departure
        && matches!(occurrence.event, Signal::Leaves | Signal::Dies)
    {
        return Ok(());
    }
    observe_batch(tx, field, std::slice::from_ref(&occurrence))
}

pub(super) fn observe_batch(
    tx: &mut Tx,
    field: &[Object],
    occurrences: &[Occurrence],
) -> Result<()> {
    if tx
        .game
        .objects
        .iter()
        .any(|o| o.zone == Zone::Battlefield && o.front.keywords.contains(&Keyword::Storied))
        || field
            .iter()
            .any(|o| o.zone == Zone::Battlefield && o.front.keywords.contains(&Keyword::Storied))
    {
        active23::story(tx, &layers::evaluate(&tx.game)?)?;
    }
    for occurrence in occurrences {
        ordinary(tx, field, occurrence)?;
        links23::observe(tx, field, occurrence, occurrences)?;
        counter23::observe(tx, field, occurrence)?;
    }
    triggers::observe(tx, field, occurrences)
}

fn ordinary(tx: &mut Tx, field: &[Object], occurrence: &Occurrence) -> Result<()> {
    let object = trigger_object(occurrence);
    let command = formats26::listeners(&tx.game)?;
    for source in field.iter().chain(&command) {
        tx.spend()?;
        let controller = source.controller.ok_or(Stop::InvalidState {
            reason: "triggerController",
        })?;
        let linked = price23::entry_triggers(&tx.game, source, occurrence)?;
        for trigger in source.front.triggers.iter().chain(&linked) {
            tx.spend()?;
            if trigger.event != occurrence.event
                || !seats26::local(tx, field, (controller, occurrence))
                || trigger.event == Signal::ExertedAttacker && object != Some(source.id)
                || !triggers::face_matches(trigger, field, occurrence)
                || trigger.itself && object != Some(source.id)
                || trigger.controlled && !teams26::controlled(&tx.game, occurrence, controller)
            {
                continue;
            }
            if let Some(condition) = &trigger.condition {
                if !triggers::matches(&tx.game, condition, controller)? {
                    continue;
                }
            }
            if trigger.target.is_some() && tx.game.range.is_some() && tx.game.seats26.is_none() {
                return Err(unsupported("801.7", "triggerEventParticipants"));
            }
            enqueue(tx, source, controller, occurrence, trigger)?;
        }
    }
    Ok(())
}

pub(super) fn enqueue(
    tx: &mut Tx,
    source: &Object,
    controller: Seat,
    occurrence: &Occurrence,
    trigger: &Trigger,
) -> Result<()> {
    let frame = Frame {
        battle23: None,
        counter23: None,
        cast23: None,
        pending_target: trigger.target,
        battle_trigger: source.front.types.contains(&Kind::Battle),
        resources: Vec::new(),
        announced_x: None,
        ward_key: None,
        revealed: Vec::new(),
        transform_epoch: None,
        target_groups: Vec::new(),
        target_group_ids: Vec::new(),
        condition: trigger.condition.clone(),
        resolved_targets: None,
        source: source.id,
        controller,
        spell: false,
        targets: Vec::new(),
        effects: trigger.effects.clone(),
        target_kind: TargetKind::Any,
        distribution: Vec::new(),
        last_known: Some(Box::new(source.front.clone())),
        last_controller: Some(controller),
        last_monstrous_x: source.status.monstrous_count,
        related: occurrence.related,
        related_components: Vec::new(),
    };
    if let Some(per_player) = trigger.teams26 {
        return per_player.enqueue(tx, frame, occurrence);
    }
    tx.game.waiting.push(frame);
    tx.emit(
        &["603.2", "603.3a"],
        "triggered",
        json!({"source":source.id,"controller":controller,"signal":occurrence.event,
            "actor":occurrence.actor,"object":trigger_object(occurrence),"related":occurrence.related}),
    );
    Ok(())
}

fn trigger_object(event: &Occurrence) -> Option<Id> {
    match event.event {
        Signal::Draws | Signal::GainLife | Signal::Upkeep | Signal::EndStep => None,
        _ => event.object,
    }
}

fn loss_rule(game: &Game, seat: Seat) -> Result<Option<&'static str>> {
    let player = game.player(seat)?;
    Ok(if player.lost || game.pool_has(seat, |p| p.cant_lose)? {
        None
    } else if player.life <= 0 {
        Some(if game.giant() { "704.6a" } else { "704.5a" })
    } else if player.failed_draw {
        Some("704.5b")
    } else if player.poison >= if game.giant() { 15 } else { 10 } {
        Some(if game.giant() { "704.6b" } else { "704.5c" })
    } else if game.variant == Variant::Commander
        && player.commander_damage.values().any(|&damage| damage >= 21)
    {
        Some("704.6c")
    } else {
        None
    })
}

fn permanent_rule(game: &Game, object: &Object) -> Result<Option<&'static str>> {
    let face = &object.front;
    let status = &object.status;
    if face.types.contains(&Kind::Battle) && status.defense == 0 {
        let siege = defenders::siege(object);
        let pending = game.waiting.iter().any(|f| f.source == object.id)
            || seats26::all_stacks(game).any(|f| f.source == object.id && f.battle_trigger);
        if crate::judge_link21::bury_at_zero(siege, pending) {
            return Ok(Some(if siege { "704.5v" } else { "704.5w" }));
        }
    }
    if face.subtypes.iter().any(|s| s == "Saga") && counter23::finished(game, object)? {
        return Ok(Some("704.5s"));
    }
    if face.types.contains(&Kind::Planeswalker) && status.loyalty == 0 {
        return Ok(Some("704.5i"));
    }
    if face.types.contains(&Kind::Creature) {
        return Ok(
            match creature_fate(
                face.toughness,
                status.damage,
                status.deathtouch,
                face.keywords.contains(&Keyword::Indestructible),
            ) {
                CreatureFate::Survives => None,
                CreatureFate::ZeroToughness => Some("704.5f"),
                CreatureFate::LethalDamage => Some("704.5g"),
                CreatureFate::Deathtouch => Some("704.5h"),
            },
        );
    }
    Ok(None)
}

fn push_waiting(tx: &mut Tx) -> Result<()> {
    let mut groups = BTreeMap::<Seat, Vec<Frame>>::new();
    let mark = tx.disclosures.len();
    for frame in std::mem::take(&mut tx.game.waiting) {
        tx.spend()?;
        if tx.game.live(frame.controller) {
            // Moving pending frames into local APNAP buckets must not end a
            // public disclosure before their ordering and targeting choices.
            tx.disclosures
                .extend(frame.revealed.iter().map(|&id| (id, None)));
            groups
                .entry(tx.game.representative(frame.controller))
                .or_default()
                .push(frame);
        }
    }
    for seat in tx.game.leaders() {
        let Some(mut frames) = groups.remove(&seat) else {
            continue;
        };
        while !frames.is_empty() {
            tx.spend()?;
            let rule = if tx.game.teams26.is_some() {
                "805.7"
            } else {
                "603.3b"
            };
            let index = tx.choose(seat, rule, frames.iter().map(|f| json!(f)).collect())?;
            let mut frame = frames.remove(index);
            if !frame.battle_trigger
                && tx.game.objects.iter().any(|o| {
                    o.id == frame.source
                        && o.zone == Zone::Battlefield
                        && o.front.types.contains(&Kind::Battle)
                })
            {
                frame.battle_trigger = true;
            }
            if frame.transform_epoch.is_none() {
                frame.transform_epoch = tx
                    .game
                    .objects
                    .iter()
                    .find(|o| o.id == frame.source)
                    .map(|o| o.status.transforms);
            }
            seats26::stack_trigger(tx, frame, rule)?;
        }
    }
    tx.disclosures.truncate(mark);
    Ok(())
}

fn batch(tx: &mut Tx, field: &[Object], event_start: usize) -> Result<bool> {
    let mut burial = BTreeMap::<Id, &'static str>::new();
    let mut detach = Vec::new();
    let mut legends = BTreeMap::<(Seat, &str), Vec<Id>>::new();
    let mut worlds = Vec::new();
    for o in field {
        tx.spend()?;
        match attachments::check(&tx.game, o, field)? {
            attachments::Check::Keep => {}
            attachments::Check::Detach(rule) => detach.push((o.id, rule)),
            attachments::Check::Bury => {
                burial.insert(o.id, "704.5m");
            }
        }
        if let Some(rule) = permanent_rule(&tx.game, o)? {
            burial.entry(o.id).or_insert(rule);
        }
        if o.front.legendary && !o.front.name.is_empty() {
            let controller = o.controller.ok_or(Stop::InvalidState {
                reason: "legendController",
            })?;
            legends
                .entry((controller, &o.front.name))
                .or_default()
                .push(o.id);
        }
        if o.front.world {
            worlds.push((o.status.timestamp, o.id, o.controller.unwrap_or(o.owner)));
        }
    }
    if worlds.len() > 1 {
        worlds.sort_unstable();
        for &(timestamp, id, actor) in &worlds {
            if worlds
                .iter()
                .rev()
                .take_while(|w| w.0 >= timestamp)
                .any(|&(_, other, p)| {
                    id != other
                        && (tx.game.seats26.is_none() || range::in_range(&tx.game, actor, p))
                })
            {
                burial.insert(id, "704.5k");
            }
        }
    }

    let moved: BTreeSet<_> = tx.events[event_start..]
        .iter()
        .filter_map(|e| match e.event {
            "moved" => e.details["newId"].as_u64(),
            "splitMeld" => e.details["second"].as_u64(),
            _ => None,
        })
        .chain(std::mem::take(&mut tx.game.pending_commanders))
        .collect();
    let mut commanders = Vec::new();
    let pending = tx.game.apnap();
    let mut choosing: Vec<_> = pending
        .iter()
        .copied()
        .filter(|&seat| {
            tx.game.teams26.is_some()
                && (legends
                    .iter()
                    .any(|(&(s, _), ids)| seat == s && ids.len() > 1)
                    || field.iter().any(|o| {
                        o.controller == Some(seat)
                            && !burial.contains_key(&o.id)
                            && defenders::needs_protector(&tx.game, o)
                    }))
        })
        .collect();
    let decision_slots = choosing.clone();
    let mut order = Vec::new();
    let mut losers = Vec::new();
    let mut repaired = false;
    for original in pending {
        let seat = if decision_slots.contains(&original) {
            tx.next_decision(&mut choosing, "805.6")?
                .ok_or(Stop::InvalidState {
                    reason: "decisionOrder",
                })?
        } else {
            original
        };
        order.push(seat);
        tx.spend()?;
        if let Some(rule) = loss_rule(&tx.game, seat)? {
            losers.push(seat);
            tx.emit(&[rule], "stateBasedLoss", json!({"player":seat}));
        }
        tx.game.player_mut(seat)?.failed_draw = false;
        for battle in field.iter().filter(|o| o.controller == Some(seat)) {
            if !burial.contains_key(&battle.id) && defenders::needs_protector(&tx.game, battle) {
                if let Some(rule) = defenders::repair(tx, battle)? {
                    burial.insert(battle.id, rule);
                }
                repaired = true;
            }
        }
        for (_, ids) in legends
            .iter()
            .filter(|((controller, _), ids)| *controller == seat && ids.len() > 1)
        {
            let keep = tx.choose(seat, "704.5j", ids.iter().map(|id| json!(id)).collect())?;
            for &id in ids.iter().filter(|&&id| id != ids[keep]) {
                burial.insert(id, "704.5j");
            }
        }
        if tx.game.variant == Variant::Commander {
            let eligible: Vec<_> = tx
                .game
                .objects
                .iter()
                .filter(|o| {
                    o.owner == seat
                        && o.commander
                        && matches!(o.zone, Zone::Graveyard | Zone::Exile)
                        && moved.contains(&o.id)
                        && !tx.commander_checked.contains(&o.id)
                })
                .map(|o| o.id)
                .collect();
            for id in eligible {
                tx.spend()?;
                tx.commander_checked.insert(id);
                if tx.choose(
                    seat,
                    "903.9a",
                    vec![json!({"stay":id}), json!({"command":id})],
                )? == 1
                {
                    commanders.push((id, seat));
                }
            }
        }
    }

    let ceased: Vec<_> = tx
        .game
        .objects
        .iter()
        .filter(|o| {
            o.token && o.zone != Zone::Battlefield || o.status.spell_copy && o.zone != Zone::Stack
        })
        .map(|o| (o.id, o.status.spell_copy))
        .collect();
    let mut changed = repaired
        || !burial.is_empty()
        || !losers.is_empty()
        || !ceased.is_empty()
        || !commanders.is_empty();
    for (id, rule) in detach {
        attachments::detach(tx, field, id, rule)?;
        changed = true;
    }
    // Multiple affected controllers choose between replacements in APNAP order.
    let mut replacements = Vec::new();
    let mut exiles = BTreeSet::new();
    for &seat in &order {
        for o in field.iter().filter(|o| o.controller == Some(seat)) {
            if matches!(burial.get(&o.id), Some(&"704.5g" | &"704.5h")) {
                match status22::destruction(tx, o)? {
                    status22::Destruction::Umbra(aura) => {
                        burial.remove(&o.id);
                        tx.game.object_mut(o.id)?.status.damage = 0;
                        let protector =
                            field
                                .iter()
                                .find(|a| a.id == aura)
                                .ok_or(Stop::InvalidState {
                                    reason: "missingUmbra",
                                })?;
                        if !protector.front.keywords.contains(&Keyword::Indestructible) {
                            if !matches!(
                                status22::destruction(tx, protector)?,
                                status22::Destruction::Graveyard
                            ) {
                                return Err(unsupported("702.89a", "nestedSbaArmorReplacement"));
                            }
                            burial.entry(aura).or_insert("702.89a");
                        }
                        tx.emit(
                            &["702.89a"],
                            "umbraArmor",
                            json!({"object":o.id,"aura":aura}),
                        );
                    }
                    status22::Destruction::Graveyard => (),
                    status22::Destruction::Exile => {
                        exiles.insert(o.id);
                    }
                    outcome => {
                        burial.remove(&o.id);
                        replacements.push((o, matches!(outcome, status22::Destruction::Shield)));
                    }
                }
            }
        }
    }
    let mut regenerations = Vec::new();
    for (o, shield) in replacements {
        regenerations.push(status22::regenerate(tx, o, shield)?);
    }
    for o in field {
        tx.spend()?;
        let (plus, minus) = (o.status.plus, o.status.minus);
        if plus != 0 && minus != 0 {
            let remaining = cancel_pairs(plus, minus);
            let status = &mut tx.game.object_mut(o.id)?.status;
            (status.plus, status.minus) = remaining;
            tx.emit(
                &["704.5q"],
                "cancelCounters",
                json!({"object":o.id,"pairs":plus.min(minus)}),
            );
            changed = true;
        }
        if o.status.deathtouch {
            tx.game.object_mut(o.id)?.status.deathtouch = false;
        }
    }
    for (id, copy) in ceased {
        tx.spend()?;
        tx.game.objects.retain(|o| o.id != id);
        tx.game.stack.retain(|f| !f.spell || f.source != id);
        if copy {
            tx.emit(&["704.5e"], "spellCopyCeased", json!({"object":id}));
        } else {
            tx.emit(&["704.5d"], "tokenCeased", json!({"object":id}));
        }
    }
    for (id, owner) in commanders {
        zones::relocate(
            tx,
            Movement {
                id,
                zone: Zone::Command,
                player: owner,
                bottom: false,
            },
        )?;
    }
    let mut departures = Vec::new();
    let mut components = BTreeMap::new();
    for seat in order {
        let mut objects: Vec<_> = field
            .iter()
            .filter(|o| o.owner == seat && burial.contains_key(&o.id))
            .collect();
        while !objects.is_empty() {
            tx.spend()?;
            let index = if let Some(index) = objects.iter().position(|o| exiles.contains(&o.id)) {
                index
            } else {
                tx.choose(seat, "404.3", objects.iter().map(|o| json!(o.id)).collect())?
            };
            let o = objects.remove(index);
            let rule = burial[&o.id];
            if rule == "704.5s" {
                tx.emit(&["715.4", "701.21a"], "sacrificed", json!({"object":o.id}));
            }
            tx.emit(&[rule, "704.3"], "stateBasedMove", json!({"object":o.id}));
            tx.deferred_departure = Some(o.id);
            let successors = zones::relocate_many(
                tx,
                Movement {
                    id: o.id,
                    zone: if exiles.contains(&o.id) {
                        Zone::Exile
                    } else {
                        Zone::Graveyard
                    },
                    player: seat,
                    bottom: false,
                },
            )?;
            tx.deferred_departure = None;
            let (&new_id, rest) = successors.split_first().ok_or(Stop::InvalidState {
                reason: "missingSuccessor",
            })?;
            if !rest.is_empty() {
                components.insert(new_id, rest.to_vec());
            }
            if new_id == o.id {
                continue;
            }
            let actor = o.controller.ok_or(Stop::InvalidState {
                reason: "departingController",
            })?;
            for event in [Signal::Leaves, Signal::Dies] {
                if event == Signal::Dies && tx.game.object(new_id)?.zone != Zone::Graveyard {
                    continue;
                }
                departures.push(Occurrence {
                    event,
                    actor,
                    object: Some(o.id),
                    related: Some(new_id),
                });
            }
            zones::remember_departure(tx, o, actor);
        }
    }
    // An earlier burial can remove the observer or a control layer. Use
    // the same look-back field as the leaves and dies occurrences.
    for mut event in std::mem::take(&mut tx.deferred_detach) {
        event.actor = field
            .iter()
            .find(|o| Some(o.id) == event.object)
            .and_then(|o| o.controller)
            .ok_or(Stop::InvalidState {
                reason: "detachController",
            })?;
        departures.push(event);
    }
    if !departures.is_empty() {
        let first_waiting = tx.game.waiting.len();
        observe_batch(tx, field, &departures)?;
        // Match a death witness to the selected successor, not every card in the batch.
        for frame in &mut tx.game.waiting[first_waiting..] {
            if let Some(rest) = frame.related.and_then(|id| components.get(&id)) {
                frame.related_components.clone_from(rest);
            }
        }
    }
    if !losers.is_empty() {
        variants::leave(tx, &losers)?;
    }
    status22::observe_regenerations(tx, &regenerations)?;
    Ok(changed)
}

// Each supported SBA removes a player, a permanent, a token, a commander
// outside command, a counter pair, an attachment or a missing/illegal
// protector. Later components may grow when earlier
// ones shrink (notably when a commander dies), so compare lexicographically.
fn rank(game: &Game, field: &[Object]) -> (usize, usize, usize, usize, usize, usize, usize, usize) {
    (
        game.players.iter().filter(|p| !p.lost).count(),
        game.objects
            .iter()
            .filter(|o| o.zone == Zone::Battlefield)
            .count(),
        game.objects.len(),
        game.objects
            .iter()
            .filter(|o| o.commander && o.zone != Zone::Command)
            .count(),
        game.objects
            .iter()
            .filter(|o| o.status.plus > 0 && o.status.minus > 0)
            .count(),
        game.objects
            .iter()
            .filter(|o| o.status.attached_to.is_some())
            .count(),
        field
            .iter()
            .filter(|o| defenders::needs_protector(game, o))
            .count(),
        game.objects
            .iter()
            .filter(|o| o.status.damage != 0 || o.status.deathtouch)
            .count(),
    )
}

pub(super) fn stabilize(tx: &mut Tx) -> Result<()> {
    let mut start = 0;
    while tx.game.outcome.is_none() {
        tx.spend()?;
        let next_start = tx.events.len();
        variant22::finish_dungeons(tx)?;
        let field = layers::evaluate(&tx.game)?;
        active23::story(tx, &field)?;
        let before = rank(&tx.game, &field);
        if traits23::designations(tx, &field)? {
            continue;
        }
        links23::pair_cleanup(tx, &field)?;
        let special = formats26::pending(&tx.game)?;
        let changed = batch(tx, &field, start)?;
        if changed
            && tx.game.outcome.is_none()
            && rank(&tx.game, &layers::evaluate(&tx.game)?) >= before
        {
            return Err(Stop::Indeterminate {
                rule: "704.3",
                reason: "nondecreasingStateBasedBatch",
            });
        }
        if tx.game.outcome.is_none() && special {
            formats26::cleanup(tx)?;
        } else if !changed {
            if tx.game.waiting.is_empty() {
                break;
            }
            push_waiting(tx)?;
        }
        start = next_start;
    }
    Ok(())
}
