use super::*;
use crate::judge_identity22::{can_meld, HalfIdentity};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExileReplacement {
    id: Id,
    source: Option<Id>,
    target: Id,
    zone: Zone,
    #[serde(default)]
    optional: bool,
}

pub(super) fn validate_replacements(game: &Game) -> Result<()> {
    if game.airbend_replacements.is_empty() {
        return Ok(());
    }
    if !game.batch_choices || game.range.is_some() {
        return Err(unsupported("616.1", "airbendReplacementScope"));
    }
    if game.airbend_replacements.len() > 128 {
        return Err(capacity());
    }
    let mut ids = BTreeSet::new();
    for r in &game.airbend_replacements {
        if r.id == 0
            || !ids.insert(r.id)
            || r.target == 0
            || r.target >= game.next_id
            || r.source.is_some_and(|s| s == 0 || s >= game.next_id)
            || !matches!(r.zone, Zone::Graveyard | Zone::Hand)
        {
            return Err(Stop::InvalidState {
                reason: "airbendReplacement",
            });
        }
    }
    Ok(())
}

fn destinations(tx: &mut Tx, field: &[Object], ids: &[Id]) -> Result<BTreeMap<Id, Zone>> {
    let mut dest = BTreeMap::new();
    if tx.game.airbend_replacements.is_empty() {
        return Ok(dest);
    }
    for actor in tx.game.apnap() {
        for &id in ids {
            tx.spend()?;
            let o = field
                .iter()
                .find(|o| o.id == id)
                .unwrap_or(tx.game.object(id)?);
            if o.controller.unwrap_or(o.owner) != actor {
                continue;
            }
            let mut rules: Vec<_> = tx
                .game
                .airbend_replacements
                .iter()
                .filter(|r| {
                    r.target == id && r.source.is_none_or(|s| field.iter().any(|o| o.id == s))
                })
                .cloned()
                .collect();
            while !rules.is_empty() {
                tx.spend()?;
                let i = tx.choose(actor, "616.1", rules.iter().map(|r| json!(r.id)).collect())?;
                let r = rules.remove(i);
                if r.optional && tx.choose(actor, "616.1e", vec![json!(false), json!(true)])? == 0 {
                    continue;
                }
                tx.emit(
                    &["614.6", "616.1f"],
                    "airbendReplaced",
                    json!({"object":id,"replacement":r.id,"zone":r.zone}),
                );
                dest.insert(id, r.zone);
                break;
            }
        }
    }
    Ok(dest)
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AsTransforms {
    pub plus: u64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Half {
    pub pair: u64,
    // Exactly one printed half of a pair carries its combined-face definition.
    pub combined: Option<Box<Face>>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Convert { subject: Subject },
    CopyFrontSpell { subject: Subject },
    EnterTransformed {},
    EnterConverted {},
    Meld { first: Subject, second: Subject },
    Incubate { count: u64 },
    Airbend { subjects: Vec<Subject> },
    Earthbend { subject: Subject, count: u64 },
    ReturnEarthbent {},
    Assimilate { subject: Subject, link: Option<u16> },
}

fn object(game: &Game, f: &Frame, s: &Subject) -> Result<Option<Id>> {
    Ok(match effects::subject(game, f, s)? {
        Some(Target::Object(id)) => Some(id),
        _ => None,
    })
}

impl Instruction {
    pub(super) fn targeting(&self, f: &Frame) -> Result<()> {
        if let Self::Earthbend { subject, .. } = self {
            if !matches!(subject,Subject::Target(i) if *i<f.targets.len() && f.target_groups.get(*i).copied().unwrap_or(f.target_kind)==TargetKind::ControlledLand)
            {
                return Err(unsupported("701.66a", "earthbendTargetGroup"));
            }
        }
        Ok(())
    }
    pub(super) fn bind(&mut self, slot: impl Fn(&mut Subject) -> Result<bool>) -> Result<bool> {
        match self {
            Self::Convert { subject }
            | Self::CopyFrontSpell { subject }
            | Self::Earthbend { subject, .. }
            | Self::Assimilate { subject, .. } => slot(subject),
            Self::Meld { first, second } => Ok(slot(first)? & slot(second)?),
            Self::Airbend { subjects } => {
                let mut kept = Vec::new();
                for mut s in std::mem::take(subjects) {
                    if slot(&mut s)? {
                        kept.push(s)
                    }
                }
                *subjects = kept;
                Ok(!subjects.is_empty())
            }
            Self::EnterConverted {}
            | Self::EnterTransformed {}
            | Self::Incubate { .. }
            | Self::ReturnEarthbent {} => Ok(true),
        }
    }
}

fn movement(id: Id, zone: Zone, player: Seat) -> Movement {
    Movement {
        id,
        zone,
        player,
        bottom: false,
    }
}

fn signal(tx: &mut Tx, event: Signal, actor: Seat) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event,
            actor,
            object: None,
            related: None,
        },
    )
}

pub(super) fn entry_plus(tx: &mut Tx, id: Id, count: u64) -> Result<()> {
    if count != 0 && tx.game.replacements.iter().any(|r| r.kind == Change::Plus) {
        return Err(unsupported("122.6", "entryCounterReplacement"));
    }
    tx.game.object_mut(id)?.status.plus = count;
    Ok(())
}

fn plus(tx: &mut Tx, f: &Frame, id: Id, count: u64) -> Result<()> {
    changes::apply(
        tx,
        Adjustment {
            source: (f.source != 0).then_some(f.source),
            face: f.last_known.as_deref().cloned(),
            controller: f.controller,
            target: Target::Object(id),
            kind: Change::Plus,
            amount: count,
            combat: false,
        },
    )
}

fn permanent_card(face: &Face) -> bool {
    face.types.iter().any(|k| {
        matches!(
            k,
            Kind::Creature
                | Kind::Artifact
                | Kind::Land
                | Kind::Enchantment
                | Kind::Planeswalker
                | Kind::Battle
        )
    }) && !face
        .types
        .iter()
        .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
}

fn copy_front_spell(tx: &mut Tx, actor: Seat, original: Id) -> Result<()> {
    let Some(mut frame) = tx
        .game
        .stack
        .iter()
        .find(|f| f.spell && f.source == original)
        .cloned()
    else {
        return Ok(());
    };
    let mut copy = tx.game.object(original)?.clone();
    if copy.back.is_none()
        || !permanent_card(&copy.front)
        || copy.status.copy.is_some()
        || copy.status.face_down
        || copy.status.transformed
        || copy.token
        || !frame.targets.is_empty()
        || !frame.revealed.is_empty()
    {
        return Err(unsupported("707.10g", "frontSpellCopyProfile"));
    }
    let id = zones::synthetic_id(tx)?;
    copy.id = id;
    copy.card = id;
    copy.owner = actor;
    copy.controller = Some(actor);
    copy.commander = false;
    copy.status = Permanent {
        spell_copy: true,
        timestamp: zones::timestamp(&tx.game, id)?,
        offspring_paid: copy.status.offspring_paid,
        counter23: counter23::History {
            x: copy.status.counter23.x,
            impending: copy.status.counter23.impending,
            ..counter23::History::default()
        },
        ..Permanent::default()
    };
    frame.source = id;
    frame.controller = actor;
    frame.last_controller = Some(actor);
    tx.game.objects.insert(0, copy);
    tx.game.stack.insert(0, frame);
    tx.emit(
        &["707.10", "707.10g"],
        "copiedFrontSpell",
        json!({"original":original,"source":id,"controller":actor}),
    );
    Ok(())
}

fn incubate(tx: &mut Tx, f: &Frame, count: u64) -> Result<()> {
    let front = Face {
        name: "Incubator Token".into(),
        types: vec![Kind::Artifact],
        subtypes: vec!["Incubator".into()],
        abilities: vec![Ability {
            cost: Some(Cost {
                generic: 2,
                ..Cost::default()
            }),
            effects: vec![Effect::Transform {
                subject: Subject::Source,
            }],
            ..Ability::default()
        }],
        ..Face::default()
    };
    let back = Face {
        name: "Phyrexian Token".into(),
        types: vec![Kind::Artifact, Kind::Creature],
        subtypes: vec!["Phyrexian".into()],
        ..Face::default()
    };
    let id = zones::incubate(tx, f.controller, front, back, count)?;
    tx.emit(
        &["701.53a", "701.53b", "111.10i"],
        "incubated",
        json!({"object":id,"count":count}),
    );
    Ok(())
}

fn airbend(tx: &mut Tx, f: &Frame, subjects: &[Subject]) -> Result<()> {
    let mut ids = Vec::new();
    for s in subjects {
        tx.spend()?;
        if let Some(id) = object(&tx.game, f, s)? {
            if matches!(tx.game.object(id)?.zone, Zone::Battlefield | Zone::Stack)
                && !ids.contains(&id)
            {
                ids.push(id);
            }
        }
    }
    if ids.is_empty() {
        return Ok(());
    }
    let before = layers::evaluate(&tx.game)?;
    if !tx.game.batch_choices
        && ids.len() > 1
        && (!tx.game.delayed.is_empty()
            || !tx.game.layers.is_empty()
            || before.iter().any(|o| {
                !o.status.earthbent.is_empty()
                    || o.front
                        .triggers
                        .iter()
                        .any(|t| matches!(t.event, Signal::Leaves | Signal::BecomesUnattached))
            }))
    {
        return Err(unsupported("701.65a", "simultaneousAirbendObservers"));
    }
    let mut exiled = Vec::new();
    let mut bent = Vec::new();
    let destinations = destinations(tx, &before, &ids)?;
    let mut spell_kinds = Vec::new();
    let mut departures = Vec::new();
    let mut components = BTreeMap::new();
    let mut graves = BTreeMap::<Seat, Vec<Id>>::new();
    let mut grave_groups = BTreeSet::new();
    for &id in &ids {
        let o = tx.game.object(id)?;
        let token = o.token;
        if (token || o.status.spell_copy) && o.zone == Zone::Stack {
            return Err(unsupported("701.65a", "copiedSpellIdentity"));
        }
        let stack = o.zone == Zone::Stack;
        let zone = destinations.get(&id).copied().unwrap_or(Zone::Exile);
        let moved = if tx.game.batch_choices {
            zones::group_move(tx, movement(id, zone, f.controller), &before)?
        } else {
            zones::relocate_many(tx, movement(id, zone, f.controller))?
        };
        let fresh = moved[0];
        let actual = tx.game.object(fresh)?.zone;
        if actual == Zone::Graveyard {
            let owner = tx.game.object(fresh)?.owner;
            let ids = graves.entry(owner).or_default();
            let previous = ids.len();
            for &next in &moved {
                if !tx.game.object(next)?.token {
                    ids.push(next);
                }
            }
            if previous > 0 && ids.len() > previous {
                grave_groups.insert(owner);
            }
        }
        if tx.game.batch_choices && !stack {
            let actor = before
                .iter()
                .find(|o| o.id == id)
                .and_then(|o| o.controller)
                .ok_or(Stop::InvalidState {
                    reason: "departingController",
                })?;
            let related = (!zones::split_hidden(&tx.game, &moved)).then_some(fresh);
            for event in [Signal::Leaves, Signal::Dies] {
                if event == Signal::Dies && actual != Zone::Graveyard {
                    continue;
                }
                departures.push(Occurrence {
                    event,
                    actor,
                    object: Some(id),
                    related,
                });
            }
            if moved.len() > 1 && related.is_some() {
                components.insert(fresh, moved[1..].to_vec());
            }
        }
        tx.game
            .stack
            .retain(|entry| !entry.spell || entry.source != id);
        if actual != Zone::Exile {
            continue;
        }
        bent.push(id);
        spell_kinds.push(stack);
        for new in moved {
            let piece = tx.game.object_mut(new)?;
            piece.status.airbent = !piece.token;
            exiled.push(new);
        }
    }
    for owner in tx
        .game
        .apnap()
        .into_iter()
        .filter(|p| grave_groups.contains(p))
    {
        let Some(mut ids) = graves.remove(&owner) else {
            continue;
        };
        // Slots, not moves: these cards already have their new identities.
        let slots: Vec<_> = tx
            .game
            .objects
            .iter()
            .enumerate()
            .filter_map(|(i, o)| ids.contains(&o.id).then_some(i))
            .collect();
        for slot in slots {
            tx.spend()?;
            let pick = tx.choose(owner, "404.3", ids.iter().map(|id| json!(id)).collect())?;
            let chosen = ids.remove(pick);
            let i =
                tx.game
                    .objects
                    .iter()
                    .position(|o| o.id == chosen)
                    .ok_or(Stop::InvalidState {
                        reason: "graveyardOrder",
                    })?;
            tx.game.objects.swap(slot, i);
        }
    }
    if tx.game.batch_choices && !departures.is_empty() {
        zones::reconcile_control(tx, &before)?;
        let start = tx.game.waiting.len();
        settle::observe_batch(tx, &before, &departures)?;
        for frame in &mut tx.game.waiting[start..] {
            if let Some(rest) = frame.related.and_then(|id| components.get(&id)) {
                frame.related_components.clone_from(rest);
            }
        }
    }
    if exiled.is_empty() {
        return Ok(());
    }
    let spells = crate::judge_identity22::airbent_spells(&spell_kinds);
    tx.emit(
        &["701.65a", "701.65b"],
        "airbent",
        json!({"actor":f.controller,"objects":bent,"exiled":exiled,"spells":spells}),
    );
    signal(tx, Signal::Airbends, f.controller)
}

fn earthbend(tx: &mut Tx, f: &Frame, id: Id, count: u64) -> Result<()> {
    if !layers::evaluate(&tx.game)?.iter().any(|o| {
        o.id == id && o.controller == Some(f.controller) && o.front.types.contains(&Kind::Land)
    }) {
        return Ok(());
    }
    effects::modify_many(
        tx,
        id,
        vec![
            Modification::AddType(Kind::Creature),
            Modification::Grant(Keyword::Haste),
            Modification::Set {
                power: 0,
                toughness: 0,
            },
        ],
    )?;
    plus(tx, f, id, count)?;
    tx.game
        .object_mut(id)?
        .status
        .earthbent
        .push((f.source, f.controller));
    tx.emit(
        &["701.66a", "701.66b"],
        "earthbent",
        json!({"object":id,"controller":f.controller,"count":count}),
    );
    signal(tx, Signal::Earthbends, f.controller)
}

pub(super) fn earth_returns(
    tx: &mut Tx,
    id: Id,
    successors: &[Id],
    zone: Zone,
    marks: &[(Id, Seat)],
) -> Result<()> {
    if marks.is_empty() || !matches!(zone, Zone::Exile | Zone::Graveyard) {
        return Ok(());
    }
    let (&new_id, rest) = successors.split_first().ok_or(Stop::InvalidState {
        reason: "missingSuccessor",
    })?;
    if !rest.is_empty() && !tx.game.batch_choices {
        return Err(unsupported("731.3c", "earthbendReturnComponents"));
    }
    for &(source, controller) in marks {
        tx.spend()?;
        if !tx.game.live(controller) {
            continue;
        }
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
            related_components: rest.to_vec(),
            condition: None,
            transform_epoch: None,
            target_groups: vec![],
            target_group_ids: vec![],
            resolved_targets: None,
            controller,
            source,
            spell: false,
            targets: vec![],
            target_kind: TargetKind::Any,
            distribution: vec![],
            last_known: None,
            last_controller: Some(controller),
            last_monstrous_x: None,
            related: Some(new_id),
            effects: vec![Effect::Identity22 {
                instruction: Box::new(Instruction::ReturnEarthbent {}),
            }],
        });
        tx.emit(
            &["701.66a", "603.7c"],
            "earthbendReturnTriggered",
            json!({"land":id,"related":new_id,"controller":controller}),
        );
    }
    Ok(())
}

fn assimilate(tx: &mut Tx, f: &Frame, id: Id, link: Option<u16>) -> Result<()> {
    let card = tx.game.object(id)?;
    let mark = |tx: &mut Tx, id| -> Result<()> {
        if let Some(link) = link {
            if f.source == 0 {
                return Err(illegal("701.72c", "missingLinkedSource"));
            }
            let marks = &mut tx.game.object_mut(id)?.status.assimilated;
            if !marks.contains(&(f.source, link)) {
                marks.push((f.source, link));
            }
        }
        Ok(())
    };
    let fresh = if card.zone == Zone::Battlefield {
        effects::modify_many(
            tx,
            id,
            vec![
                Modification::Control(f.controller),
                Modification::BorgArtifactCreature,
            ],
        )?;
        plus(tx, f, id, 1)?;
        mark(tx, id)?;
        id
    } else {
        if card.token || card.status.face_down || !permanent_card(&card.front) {
            return Ok(());
        }
        let from_stack = card.zone == Zone::Stack;
        let fresh = zones::relocate_with(
            tx,
            movement(id, Zone::Battlefield, f.controller),
            |tx, new_id| {
                effects::modify_many(tx, new_id, vec![Modification::BorgArtifactCreature])?;
                entry_plus(tx, new_id, 1)?;
                mark(tx, new_id)
            },
        )?;
        if from_stack {
            tx.game
                .stack
                .retain(|entry| !entry.spell || entry.source != id);
        }
        fresh
    };
    tx.emit(
        &[if fresh == id { "701.72a" } else { "701.72b" }],
        "assimilated",
        json!({"object":fresh,"source":f.source,"link":link}),
    );
    Ok(())
}

fn meld(tx: &mut Tx, actor: Seat, a: Id, b: Id) -> Result<()> {
    let first = tx.game.object(a)?;
    let second = tx.game.object(b)?;
    let half = |o: &Object| {
        o.meld.as_ref().map(|m| HalfIdentity {
            pair: m.pair,
            primary: m.combined.is_some(),
            owner: o.owner,
            card: o.card,
            token: o.token,
        })
    };
    if !half(first)
        .zip(half(second))
        .is_some_and(|(a, b)| can_meld(a, b))
    {
        tx.emit(
            &["701.42b", "701.42c"],
            "notMelded",
            json!({"objects":[a,b]}),
        );
        return Ok(());
    }
    if first.zone != Zone::Exile || second.zone != Zone::Exile {
        return Err(unsupported("713.1a", "meldOutsideExile"));
    }
    if actor != first.owner {
        return Err(unsupported("713.1a", "meldController"));
    }
    if first.commander && second.commander {
        return Err(unsupported("903.9c", "twoCommanderHalves"));
    }
    let (primary, mate) = if first.meld.as_ref().is_some_and(|m| m.combined.is_some()) {
        (a, b)
    } else {
        (b, a)
    };
    let pos = tx
        .game
        .objects
        .iter()
        .position(|o| o.id == mate)
        .ok_or(Stop::InvalidState { reason: "meldMate" })?;
    let mate = tx.game.objects.remove(pos);
    let fresh = zones::relocate_with(tx, movement(primary, Zone::Battlefield, actor), |tx, id| {
        let o = tx.game.object_mut(id)?;
        o.status.melded = Some(Box::new(mate));
        Ok(())
    })?;
    tx.emit(
        &["701.42a", "713.6"],
        "melded",
        json!({"objects":[a,b],"object":fresh}),
    );
    Ok(())
}

pub(super) fn split(
    tx: &mut Tx,
    primary: Id,
    mut mate: Object,
    zone: Zone,
    actor: Seat,
    bottom: bool,
) -> Result<Id> {
    let primary_zone = tx.game.object(primary)?.zone;
    if !matches!(
        zone,
        Zone::Hand | Zone::Exile | Zone::Graveyard | Zone::Library | Zone::Command
    ) {
        return Err(unsupported("713.8", "meldDestination"));
    }
    let i = tx
        .game
        .objects
        .iter()
        .position(|o| o.id == primary)
        .ok_or(Stop::InvalidState {
            reason: "meldPrimary",
        })?;
    let first = tx.game.objects[i].card;
    let order =
        if primary_zone == zone && matches!(zone, Zone::Exile | Zone::Library | Zone::Graveyard) {
            let chooser = if zone == Zone::Exile {
                actor
            } else {
                mate.owner
            };
            tx.choose(
                chooser,
                if zone == Zone::Exile {
                    "713.8b"
                } else {
                    "713.8a"
                },
                vec![json!([first, mate.card]), json!([mate.card, first])],
            )?
        } else {
            0
        };
    mate.id = tx.game.allocate()?;
    mate.zone = zone;
    mate.controller = None;
    mate.status = Permanent::default();
    let stamp = tx.game.object(primary)?.status.timestamp;
    let later = stamp.checked_add(1).ok_or_else(capacity)?;
    mate.status.timestamp = if order == 0 { later } else { stamp };
    if order != 0 {
        tx.game.object_mut(primary)?.status.timestamp = later;
    }
    let second = mate.id;
    tx.emit(&["713.8","713.8e"],"splitMeld",json!({"first":primary,"second":second,"cards":[first,mate.card],"zone":primary_zone,"secondZone":zone,"bottom":bottom}));
    tx.game.objects.insert(i + usize::from(order == 0), mate);
    Ok(second)
}

pub(super) fn apply(tx: &mut Tx, f: &Frame, i: &Instruction) -> Result<()> {
    if f.source != 0 {
        i.targeting(f)?;
    }
    match i {
        Instruction::Convert { subject } => {
            if let Some(id) = object(&tx.game, f, subject)? {
                effects::turn_face(tx, f, id, true)?
            }
        }
        Instruction::CopyFrontSpell { subject } => {
            if let Some(id) = object(&tx.game, f, subject)? {
                copy_front_spell(tx, f.controller, id)?;
            }
        }
        Instruction::EnterConverted {} | Instruction::EnterTransformed {} => {
            let (rule, event) = if matches!(i, Instruction::EnterConverted {}) {
                ("701.28h", "enterConverted")
            } else {
                ("701.27j", "enterTransformed")
            };
            if !f.spell || tx.game.object(f.source)?.zone != Zone::Stack {
                return Err(illegal(rule, "notResolvingSpell"));
            }
            let o = tx.game.object(f.source)?;
            if !permanent_card(&o.front) || o.token || o.status.copy.is_some() {
                return Err(unsupported(rule, "convertedEntrySource"));
            }
            let Some(back) = &o.back else {
                return Err(illegal(rule, "notDoubleFacedSpell"));
            };
            if o.status.transformed || o.status.face_down || o.meld.is_some() {
                return Err(illegal(rule, "notFrontFace"));
            }
            let zone = if permanent_card(back) {
                Zone::Battlefield
            } else if back
                .types
                .iter()
                .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
            {
                Zone::Graveyard
            } else {
                return Err(unsupported(rule, "unknownBackType"));
            };
            zones::relocate_with(tx, movement(f.source, zone, f.controller), |tx, id| {
                tx.game.object_mut(id)?.status.transformed = true;
                Ok(())
            })?;
            tx.emit(&[rule], event, json!({"spell":f.source,"zone":zone}));
        }
        Instruction::Meld { first, second } => {
            if let (Some(a), Some(b)) = (object(&tx.game, f, first)?, object(&tx.game, f, second)?)
            {
                meld(tx, f.controller, a, b)?
            }
        }
        Instruction::Incubate { count } => incubate(tx, f, *count)?,
        Instruction::Airbend { subjects } => airbend(tx, f, subjects)?,
        Instruction::Earthbend { subject, count } => {
            if let Some(id) = object(&tx.game, f, subject)? {
                earthbend(tx, f, id, *count)?
            }
        }
        Instruction::ReturnEarthbent {} => {
            if let Some(id) = f.related {
                let mut ids = vec![id];
                ids.extend_from_slice(&f.related_components);
                zones::return_earthbent(tx, &ids, f.controller)?;
            }
        }
        Instruction::Assimilate { subject, link } => {
            if let Some(id) = object(&tx.game, f, subject)? {
                assimilate(tx, f, id, *link)?
            }
        }
    }
    Ok(())
}
