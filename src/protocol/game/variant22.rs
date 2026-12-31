use super::*;
use serde::Serialize;
use std::collections::{BTreeSet, VecDeque};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Assemble { object: Id },
    Venture { quality: Option<String> },
    Open {},
    Roll { die: u8 },
    Tempt {},
    SacrificeBlocker { blocker: Id },
    LoseThree {},
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OpenReplacement {
    Prevent,
    Exile,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct State {
    attraction_deck: Option<VecDeque<Id>>,
    open_replacement: Option<OpenReplacement>,
    turn_rolls: VecDeque<u8>,
    dungeons: Vec<Dungeon>,
    current: Option<Marker>,
    completed: u64,
    ring: Option<Ring>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Dungeon {
    quality: Option<String>,
    #[serde(default)]
    requires_quality: bool,
    rooms: Vec<Room>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Room {
    next: Vec<usize>,
    effects: Vec<Effect>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    dungeon: usize,
    room: usize,
    source: Id,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Ring {
    emblem: Id,
    times: u64,
    bearer: Option<Id>,
}

fn state(game: &mut Game, seat: Seat) -> Result<&mut State> {
    Ok(game
        .player_mut(seat)?
        .variant22
        .get_or_insert_with(State::default))
}

fn subtype(o: &Object, name: &str) -> bool {
    o.front.subtypes.iter().any(|s| s == name)
}

fn supplied_artifact(o: &Object, name: &str) -> bool {
    !o.token
        && subtype(o, name)
        && o.front.types.contains(&Kind::Artifact)
        && !o
            .front
            .types
            .iter()
            .any(|ty| matches!(ty, Kind::Instant | Kind::Sorcery))
}

pub(super) fn in_deck(game: &Game, o: &Object) -> bool {
    game.player(o.owner)
        .ok()
        .and_then(|p| p.variant22.as_ref())
        .and_then(|s| s.attraction_deck.as_ref())
        .is_some_and(|deck| deck.contains(&o.id))
}

pub(super) fn validate(game: &Game) -> Result<()> {
    let bad = || Stop::InvalidState {
        reason: "variant22",
    };
    let mut ids: BTreeSet<_> = game.objects.iter().map(|o| o.id).collect();
    let mut field = None;
    for (seat, player) in game.players.iter().enumerate() {
        let Some(s) = &player.variant22 else { continue };
        if s.dungeons.len() > 128 || s.turn_rolls.len() > 4096 {
            return Err(capacity());
        }
        let mut identity = |id| id > 0 && id < game.next_id && ids.insert(id);
        if let Some(deck) = &s.attraction_deck {
            let mut cards = BTreeSet::new();
            for &id in deck {
                let o = game.object(id).map_err(|_| bad())?;
                if o.zone != Zone::Command
                    || usize::from(o.owner) != seat
                    || !supplied_artifact(o, "Attraction")
                    || !cards.insert(id)
                {
                    return Err(bad());
                }
            }
        }
        if s.turn_rolls.iter().any(|d| !(1..=6).contains(d)) {
            return Err(bad());
        }
        for dungeon in &s.dungeons {
            let rooms = &dungeon.rooms;
            if rooms.len() > 256 {
                return Err(capacity());
            }
            if rooms.is_empty() || dungeon.requires_quality && dungeon.quality.is_none() {
                return Err(bad());
            }
            let mut reached = BTreeSet::from([0usize]);
            for (i, room) in rooms.iter().enumerate() {
                let mut adjacent = BTreeSet::new();
                if !reached.contains(&i)
                    || (room.next.is_empty() != (i + 1 == rooms.len()))
                    || room
                        .next
                        .iter()
                        .any(|&j| j <= i || j >= rooms.len() || !adjacent.insert(j))
                {
                    return Err(bad());
                }
                reached.extend(adjacent);
            }
        }
        if let Some(m) = s.current {
            if !identity(m.source)
                || s.dungeons
                    .get(m.dungeon)
                    .and_then(|d| d.rooms.get(m.room))
                    .is_none()
            {
                return Err(bad());
            }
        }
        if let Some(r) = s.ring {
            if !identity(r.emblem)
                || r.times == 0
                || r.bearer.is_some_and(|id| id == 0 || id >= game.next_id)
            {
                return Err(bad());
            }
            if let Some(id) = r.bearer {
                if field.is_none() {
                    field = Some(layers::evaluate(game)?);
                }
                if !field.as_ref().is_some_and(|objects| {
                    objects
                        .iter()
                        .any(|o| o.id == id && o.controller.map(usize::from) == Some(seat))
                }) {
                    return Err(bad());
                }
            }
        }
    }
    Ok(())
}

fn signal(tx: &mut Tx, actor: Seat, event: Signal, object: Option<Id>) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event,
            actor,
            object,
            related: object,
        },
    )
}

pub(super) fn queue(
    tx: &mut Tx,
    actor: Seat,
    source: Id,
    effects: Vec<Effect>,
    rule: &'static str,
) {
    tx.game.waiting.push(Frame {
        counter23: None,
        battle23: None,
        pending_target: None,
        cast23: None,
        battle_trigger: false,
        resources: Vec::new(),
        announced_x: None,
        ward_key: None,
        revealed: Vec::new(),
        related_components: Vec::new(),
        source,
        controller: actor,
        effects,
        spell: false,
        targets: vec![],
        target_groups: vec![],
        target_group_ids: vec![],
        target_kind: TargetKind::Any,
        distribution: vec![],
        condition: None,
        resolved_targets: None,
        related: None,
        last_known: None,
        last_controller: Some(actor),
        last_monstrous_x: None,
        transform_epoch: None,
    });
    tx.emit(
        &[rule, "603.2"],
        "triggered",
        json!({"source":source,"controller":actor}),
    );
}

fn complete(tx: &mut Tx, seat: Seat) -> Result<()> {
    let s = state(&mut tx.game, seat)?;
    if let Some(m) = s.current.take() {
        s.completed = s.completed.checked_add(1).ok_or_else(capacity)?;
        tx.emit(
            &["309.7"],
            "dungeonCompleted",
            json!({"player":seat,"dungeon":m.dungeon,"source":m.source}),
        );
        signal(tx, seat, Signal::CompletedDungeon, Some(m.source))?;
    }
    Ok(())
}

pub(super) fn finish_dungeons(tx: &mut Tx) -> Result<()> {
    for seat in tx.game.apnap() {
        let Some(s) = &tx.game.player(seat)?.variant22 else {
            continue;
        };
        if let Some(m) = s.current {
            if s.dungeons[m.dungeon].rooms[m.room].next.is_empty()
                && !tx
                    .game
                    .waiting
                    .iter()
                    .chain(&tx.game.stack)
                    .any(|f| f.source == m.source)
            {
                complete(tx, seat)?;
            }
        }
    }
    Ok(())
}

fn venture(tx: &mut Tx, seat: Seat, quality: Option<&str>) -> Result<()> {
    let s = state(&mut tx.game, seat)?;
    let mut next = None;
    if let Some(m) = s.current {
        let edges = s.dungeons[m.dungeon].rooms[m.room].next.clone();
        if edges.is_empty() {
            complete(tx, seat)?;
        } else {
            let i = tx.choose(seat, "701.49b", edges.iter().map(|j| json!(j)).collect())?;
            next = Some(Marker {
                room: edges[i],
                ..m
            });
        }
    }
    let m = if let Some(m) = next {
        m
    } else {
        let options: Vec<_> = state(&mut tx.game, seat)?
            .dungeons
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                quality.map_or(!d.requires_quality, |q| d.quality.as_deref() == Some(q))
            })
            .map(|(i, _)| i)
            .collect();
        if options.is_empty() {
            return Ok(());
        }
        let i = tx.choose(
            seat,
            if quality.is_some() {
                "701.49d"
            } else {
                "701.49a"
            },
            options.iter().map(|j| json!(j)).collect(),
        )?;
        Marker {
            dungeon: options[i],
            room: 0,
            source: tx.game.allocate()?,
        }
    };
    let s = state(&mut tx.game, seat)?;
    s.current = Some(m);
    let effects = s.dungeons[m.dungeon].rooms[m.room].effects.clone();
    tx.emit(
        &["309.4c", "701.49"],
        "roomEntered",
        json!({"player":seat,"marker":m}),
    );
    queue(tx, seat, m.source, effects, "309.4c");
    Ok(())
}

fn roll(tx: &mut Tx, seat: Seat, die: u8) -> Result<()> {
    if !(1..=6).contains(&die) {
        return Err(illegal("701.52a", "visitDie"));
    }
    tx.irreversible = true;
    tx.emit(&["701.52a"], "visitRoll", json!({"player":seat,"die":die}));
    let field = layers::evaluate(&tx.game)?;
    for o in &field {
        if o.controller != Some(seat) || !subtype(o, "Attraction") {
            continue;
        }
        tx.spend()?;
        let lights = o
            .front
            .lights
            .as_ref()
            .ok_or_else(|| unsupported("718.1", "missingAttractionLights"))?;
        if crate::judge_variant22::visit(lights, die) == Some(true) {
            tx.emit(
                &["701.52a"],
                "visited",
                json!({"player":seat,"object":o.id}),
            );
            settle::observe(
                tx,
                &field,
                Occurrence {
                    event: Signal::Visited,
                    actor: seat,
                    object: Some(o.id),
                    related: Some(o.id),
                },
            )?;
        }
    }
    Ok(())
}

pub(super) fn turn_visit(tx: &mut Tx, seat: Seat) -> Result<()> {
    if layers::evaluate(&tx.game)?
        .iter()
        .any(|o| o.controller == Some(seat) && subtype(o, "Attraction"))
    {
        let die = state(&mut tx.game, seat)?
            .turn_rolls
            .pop_front()
            .ok_or_else(|| unsupported("505.5", "attractionVisit"))?;
        roll(tx, seat, die)?;
    }
    Ok(())
}

fn open(tx: &mut Tx, seat: Seat) -> Result<()> {
    let other_replacements = !tx.game.entry.is_empty();
    let s = state(&mut tx.game, seat)?;
    let replacement = s.open_replacement;
    let deck = s
        .attraction_deck
        .as_mut()
        .ok_or_else(|| illegal("701.51a", "noAttractionDeck"))?;
    if deck.is_empty() {
        return Ok(());
    }
    if replacement.is_some() && other_replacements {
        return Err(unsupported("616.1", "competingAttractionEntryReplacements"));
    }
    if matches!(replacement, Some(OpenReplacement::Prevent)) {
        tx.emit(
            &["701.51c", "614.6"],
            "openingPrevented",
            json!({"player":seat}),
        );
        return Ok(());
    }
    let Some(id) = deck.pop_front() else {
        return Ok(());
    };
    let zone = if replacement.is_some() {
        Zone::Exile
    } else {
        Zone::Battlefield
    };
    tx.irreversible = true;
    let id = zones::relocate(
        tx,
        Movement {
            id,
            zone,
            player: seat,
            bottom: false,
        },
    )?;
    if tx.game.object(id)?.zone == Zone::Battlefield {
        tx.emit(
            &["701.51b", "701.51c"],
            "opened",
            json!({"player":seat,"object":id}),
        );
        signal(tx, seat, Signal::Opened, Some(id))?;
    }
    Ok(())
}

pub(super) fn ring(game: &Game, o: &Object) -> Option<Ring> {
    let r = game.player(o.controller?).ok()?.variant22.as_ref()?.ring?;
    (o.zone == Zone::Battlefield && r.bearer == Some(o.id)).then_some(r)
}

pub(super) fn clear_bearer(game: &mut Game, id: Id) {
    for p in &mut game.players {
        if let Some(r) = p.variant22.as_mut().and_then(|s| s.ring.as_mut()) {
            if r.bearer == Some(id) {
                r.bearer = None;
            }
        }
    }
}

fn tempt(tx: &mut Tx, seat: Seat) -> Result<()> {
    let old = state(&mut tx.game, seat)?.ring;
    let mut r = if let Some(r) = old {
        r
    } else {
        let emblem = tx.game.allocate()?;
        tx.emit(
            &["701.54c"],
            "ringEmblem",
            json!({"player":seat,"emblem":emblem}),
        );
        Ring {
            emblem,
            times: 0,
            bearer: None,
        }
    };
    let options: Vec<_> = layers::evaluate(&tx.game)?
        .iter()
        .filter(|o| o.controller == Some(seat) && o.front.types.contains(&Kind::Creature))
        .map(|o| o.id)
        .collect();
    if !options.is_empty() {
        let i = tx.choose(
            seat,
            "701.54a",
            options.iter().map(|id| json!(id)).collect(),
        )?;
        r.bearer = Some(options[i]);
    }
    r.times = r.times.checked_add(1).ok_or_else(capacity)?;
    state(&mut tx.game, seat)?.ring = Some(r);
    tx.emit(
        &["701.54a", "701.54d"],
        "tempted",
        json!({"player":seat,"ring":r}),
    );
    signal(tx, seat, Signal::Tempted, None)
}

pub(super) fn attack(tx: &mut Tx, seat: Seat, o: &Object) {
    if let Some(r) = ring(&tx.game, o).filter(|r| r.times >= 2) {
        queue(
            tx,
            seat,
            r.emblem,
            vec![
                Effect::Change {
                    subject: Subject::Controller,
                    kind: Change::Draw,
                    amount: 1,
                },
                Effect::Discard {
                    subject: Subject::Controller,
                    count: 1,
                    selection: None,
                },
            ],
            "701.54c",
        );
    }
}

pub(super) fn blocked(tx: &mut Tx, o: &Object, blocker: Id) {
    if let Some(r) = ring(&tx.game, o).filter(|r| r.times >= 3) {
        let instruction = triggers::Instruction::Next {
            trigger: Trigger {
                teams26: None,
                into: None,
                target: None,
                condition: None,
                event: Signal::EndCombat,
                itself: false,
                controlled: false,
                effects: vec![Effect::Variant22 {
                    instruction: Box::new(Instruction::SacrificeBlocker { blocker }),
                }],
            },
            remember: None,
        };
        queue(
            tx,
            o.controller.unwrap_or(o.owner),
            r.emblem,
            vec![Effect::Schedule {
                instruction: Box::new(instruction),
            }],
            "701.54c",
        );
    }
}

pub(super) fn hit(tx: &mut Tx, seat: Seat, o: &Object) {
    if let Some(r) = ring(&tx.game, o).filter(|r| r.times >= 4) {
        queue(
            tx,
            seat,
            r.emblem,
            vec![Effect::Variant22 {
                instruction: Box::new(Instruction::LoseThree {}),
            }],
            "701.54c",
        );
    }
}

pub(super) fn apply(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    let seat = frame.controller;
    match *instruction {
        Instruction::Assemble { object } => {
            let o = tx.game.object(object)?;
            if o.owner != seat || o.zone != Zone::Command || !supplied_artifact(o, "Contraption") {
                return Err(illegal("701.45a", "contraptionSource"));
            }
            let i = tx.choose(seat, "701.45a", vec![json!(1), json!(2), json!(3)])?;
            let id = zones::relocate(
                tx,
                Movement {
                    id: object,
                    zone: Zone::Battlefield,
                    player: seat,
                    bottom: false,
                },
            )?;
            tx.game.object_mut(id)?.status.sprocket = Some([1, 2, 3][i]);
            tx.emit(
                &["701.45a"],
                "assembled",
                json!({"player":seat,"object":id,"sprocket":i+1}),
            );
            Ok(())
        }
        Instruction::Venture { ref quality } => venture(tx, seat, quality.as_deref()),
        Instruction::Open {} => open(tx, seat),
        Instruction::Roll { die } => roll(tx, seat, die),
        Instruction::Tempt {} => tempt(tx, seat),
        Instruction::SacrificeBlocker { blocker } => {
            if let Some(o) = layers::evaluate(&tx.game)?
                .into_iter()
                .find(|o| o.id == blocker)
            {
                tx.emit(
                    &["701.21a", "701.54c"],
                    "sacrificed",
                    json!({"object":blocker,"player":o.controller}),
                );
                zones::sacrifice(tx, blocker)?;
            }
            Ok(())
        }
        Instruction::LoseThree {} => {
            let packets = tx
                .game
                .apnap()
                .into_iter()
                .filter(|&p| tx.game.opponents(seat, p) && range::in_range(&tx.game, seat, p))
                .map(|p| Adjustment {
                    source: Some(frame.source),
                    face: None,
                    controller: seat,
                    target: Target::Player(p),
                    kind: Change::LoseLife,
                    amount: 3,
                    combat: false,
                })
                .collect();
            changes::simultaneous(tx, packets)
        }
    }
}
