use super::*;
use crate::judge_identity22::{can_meld, HalfIdentity};
use serde::Serialize;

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
            Self::EnterConverted {} | Self::Incubate { .. } | Self::ReturnEarthbent {} => Ok(true),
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
    if ids.len() > 1
        && (!tx.game.delayed.is_empty()
            || !tx.game.layers.is_empty()
            || layers::evaluate(&tx.game)?.iter().any(|o| {
                !o.status.earthbent.is_empty()
                    || o.front.triggers.iter().any(|t| t.event == Signal::Leaves)
            }))
    {
        return Err(unsupported("701.65a", "simultaneousAirbendObservers"));
    }
    let mut exiled = Vec::new();
    for &id in &ids {
        let o = tx.game.object(id)?;
        let token = o.token;
        if token && o.zone == Zone::Stack {
            return Err(unsupported("701.65a", "copiedSpellIdentity"));
        }
        let other = o.status.melded.as_ref().map(|x| x.card);
        let fresh = zones::relocate(tx, movement(id, Zone::Exile, f.controller))?;
        tx.game
            .stack
            .retain(|entry| !entry.spell || entry.source != id);
        if !token {
            tx.game.object_mut(fresh)?.status.airbent = true;
        }
        exiled.push(fresh);
        if let Some(card) = other {
            let second = tx
                .game
                .objects
                .iter_mut()
                .find(|x| x.card == card && x.zone == Zone::Exile)
                .ok_or(Stop::InvalidState {
                    reason: "splitIdentity",
                })?;
            second.status.airbent = true;
            exiled.push(second.id);
        }
    }
    tx.emit(
        &["701.65a", "701.65b"],
        "airbent",
        json!({"actor":f.controller,"objects":ids,"exiled":exiled}),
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
    new_id: Id,
    zone: Zone,
    marks: &[(Id, Seat)],
) -> Result<()> {
    if !matches!(zone, Zone::Exile | Zone::Graveyard) {
        return Ok(());
    }
    for &(source, controller) in marks {
        tx.spend()?;
        if !tx.game.live(controller) {
            continue;
        }
        tx.game.waiting.push(Frame {
            pending_target: None,
            battle_trigger: false,
            resources: Vec::new(),
            announced_x: None,
            ward_key: None,
            revealed: Vec::new(),
            related_components: Vec::new(),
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
    if first.commander || second.commander {
        return Err(unsupported("713.8d", "meldedCommander"));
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
) -> Result<()> {
    if !matches!(
        zone,
        Zone::Hand | Zone::Exile | Zone::Graveyard | Zone::Library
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
    let order = if matches!(zone, Zone::Exile | Zone::Library | Zone::Graveyard) {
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
    tx.emit(&["713.8","713.8e"],"splitMeld",json!({"first":primary,"second":mate.id,"cards":[first,mate.card],"zone":zone,"bottom":bottom}));
    tx.game.objects.insert(i + usize::from(order == 0), mate);
    Ok(())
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
        Instruction::EnterConverted {} => {
            if !f.spell || tx.game.object(f.source)?.zone != Zone::Stack {
                return Err(illegal("701.28h", "notResolvingSpell"));
            }
            let o = tx.game.object(f.source)?;
            if !permanent_card(&o.front) || o.token {
                return Err(unsupported("701.28h", "convertedEntrySource"));
            }
            let Some(back) = &o.back else {
                return Err(illegal("701.28h", "notDoubleFacedSpell"));
            };
            if o.status.transformed || o.status.face_down || o.meld.is_some() {
                return Err(illegal("701.28h", "notFrontFace"));
            }
            let zone = if permanent_card(back) {
                Zone::Battlefield
            } else {
                Zone::Graveyard
            };
            zones::relocate_with(tx, movement(f.source, zone, f.controller), |tx, id| {
                tx.game.object_mut(id)?.status.transformed = true;
                Ok(())
            })?;
            tx.emit(
                &["701.28h"],
                "enterConverted",
                json!({"spell":f.source,"zone":zone}),
            );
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
            if let Some(id) = object(&tx.game, f, &Subject::Related)? {
                let o = tx.game.object(id)?;
                if !o.token && matches!(o.zone, Zone::Exile | Zone::Graveyard) {
                    zones::relocate_with(
                        tx,
                        movement(id, Zone::Battlefield, f.controller),
                        |tx, new| {
                            tx.game.object_mut(new)?.status.tapped = true;
                            Ok(())
                        },
                    )?;
                }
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
