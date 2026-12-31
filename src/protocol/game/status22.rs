use super::*;
use crate::judge_status22::increment;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instruction {
    pub(super) subject: Subject,
    action: Operation,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
enum Operation {
    DoubleStats(Stats),
    TripleStats(Stats),
    DoubleLife,
    DoubleMana(u8),
    DoubleCounters(Change),
    DoubleDamage,
    Goad,
    Regenerate,
    Detain,
    Monstrosity(Count),
    Suspect,
    ClearSuspicion,
    Endure(Count),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Stats {
    power: bool,
    toughness: bool,
    #[serde(default)]
    until_end: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum Count {
    Fixed(u64),
    Reference(Reference),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Reference {
    AnnouncedX,
    MonstrousX,
}

pub(super) fn monstrous_x(tx: &Tx, frame: &Frame) -> Option<u64> {
    if let Some(source) = tx.game.objects.iter().find(|o| o.id == frame.source) {
        source.status.monstrous_count
    } else {
        tx.departed_monstrous
            .get(&frame.source)
            .copied()
            .or(frame.last_monstrous_x)
    }
}

impl Count {
    fn resolve(&self, tx: &Tx, frame: &Frame) -> Result<u64> {
        match self {
            Self::Fixed(n) => Ok(*n),
            Self::Reference(Reference::AnnouncedX) => frame
                .announced_x
                .ok_or_else(|| unsupported("107.3", "missingAnnouncedX")),
            Self::Reference(Reference::MonstrousX) => {
                monstrous_x(tx, frame).ok_or_else(|| unsupported("701.37c", "missingMonstrousX"))
            }
        }
    }
}

pub(super) fn validate(game: &Game, o: &Object) -> Result<()> {
    let s = &o.status;
    if o.zone != Zone::Battlefield
        && (s.monstrous_count.is_some()
            || s.suspected_layer.is_some()
            || s.regeneration > 0
            || !s.goaded_by.is_empty()
            || !s.detained_by.is_empty())
    {
        return Err(Stop::InvalidState {
            reason: "nonPermanentDesignation",
        });
    }
    for seats in [&s.goaded_by, &s.detained_by] {
        for (i, p) in seats.iter().enumerate() {
            if game.player(*p).is_err() || seats[..i].contains(p) {
                return Err(Stop::InvalidState {
                    reason: "designationController",
                });
            }
        }
    }
    if s.suspected_layer.is_some_and(|id| {
        !game.layers.iter().any(|e| {
            e.id == id
                && e.source.is_none()
                && !e.until_end
                && matches!(e.selector, Selector::Object(target) if target == o.id)
                && matches!(
                    e.changes.as_slice(),
                    [
                        Modification::Grant(Keyword::Menace),
                        Modification::Grant(Keyword::CantBlock)
                    ]
                )
        })
    }) {
        return Err(Stop::InvalidState {
            reason: "suspectedLayer",
        });
    }
    Ok(())
}

pub(super) fn can_activate(o: &Object) -> Result<()> {
    if o.status.detained_by.is_empty() {
        Ok(())
    } else {
        Err(illegal("701.35a", "detainedAbility"))
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum Destruction {
    Umbra(Id),
    Graveyard,
    Static,
    Shield,
    Exile,
}

pub(super) fn destruction(tx: &mut Tx, o: &Object) -> Result<Destruction> {
    let (repeatable, shield) = crate::judge_status22::regeneration_options(
        o.status.regeneration,
        o.front.keywords.contains(&Keyword::StaticRegeneration),
        o.front.keywords.contains(&Keyword::CantRegenerate),
    );
    let mut options: Vec<_> = [
        (repeatable, Destruction::Static),
        (shield, Destruction::Shield),
        (
            o.front
                .keywords
                .contains(&Keyword::ExileInsteadOfDestruction),
            Destruction::Exile,
        ),
    ]
    .into_iter()
    .filter_map(|(eligible, outcome)| eligible.then_some(outcome))
    .collect();
    options.extend(
        layers::evaluate(&tx.game)?
            .iter()
            .filter(|a| {
                a.status.attached_to == Some(attachments::Host::Object(o.id))
                    && a.front.subtypes.iter().any(|s| s == "Aura")
                    && a.front.traits23.as_ref().is_some_and(|p| p.umbra_armor)
            })
            .map(|a| Destruction::Umbra(a.id)),
    );
    if options.is_empty() {
        return Ok(Destruction::Graveyard);
    }
    let pick = tx.choose(
        o.controller.unwrap_or(o.owner),
        "616.1",
        options.iter().map(|outcome| json!(outcome)).collect(),
    )?;
    Ok(options[pick])
}

pub(super) struct Regeneration {
    id: Id,
    became_tapped: bool,
}

pub(super) fn regenerate(tx: &mut Tx, o: &Object, use_shield: bool) -> Result<Regeneration> {
    let s = &mut tx.game.object_mut(o.id)?.status;
    s.regeneration = crate::judge_status22::remaining_shields(s.regeneration, use_shield).ok_or(
        Stop::InvalidState {
            reason: "missingRegenerationShield",
        },
    )?;
    s.damage = 0;
    s.deathtouch = false;
    let became_tapped = effects::permanents::change_orientation(tx, o, true)?;
    let combat = &mut tx.game.combat;
    combat.attacks.retain(|a| a.attacker != o.id);
    combat
        .blocks
        .retain(|b| b.blocker != o.id && b.attacker != o.id);
    combat.first_strikers.retain(|id| *id != o.id);
    combat.blocked.retain(|id| *id != o.id);
    combat.defenders.remove(&o.id);
    combat.attacking_nothing.remove(&o.id);
    tx.emit(
        &[if use_shield { "701.19a" } else { "701.19b" }],
        "regenerated",
        json!({"object":o.id}),
    );
    Ok(Regeneration {
        id: o.id,
        became_tapped,
    })
}

// Neither signal looks back (603.10). Finish simultaneous departures
// before sampling the observers and the affected permanent's controller.
pub(super) fn observe_regenerations(tx: &mut Tx, batch: &[Regeneration]) -> Result<()> {
    if batch.is_empty() {
        return Ok(());
    }
    let after = layers::evaluate(&tx.game)?;
    let mut occurrences = Vec::new();
    for change in batch {
        let id = change.id;
        let Some(o) = after.iter().find(|o| o.id == id) else {
            continue;
        };
        let actor = o.controller.ok_or(Stop::InvalidState {
            reason: "regenerationController",
        })?;
        let occurrence = |event| Occurrence {
            event,
            actor,
            object: Some(id),
            related: Some(id),
        };
        if change.became_tapped {
            occurrences.push(occurrence(Signal::BecomesTapped));
        }
        occurrences.push(occurrence(Signal::Regenerated));
    }
    settle::observe_batch(tx, &after, &occurrences)
}

fn spirit(tx: &mut Tx, controller: Seat, n: u64) -> Result<()> {
    let stat = i64::try_from(n).map_err(|_| capacity())?;
    zones::create(
        tx,
        controller,
        Face {
            name: "Spirit Token".to_owned(),
            types: vec![Kind::Creature],
            subtypes: vec!["Spirit".to_owned()],
            colors: vec![0],
            power: stat,
            toughness: stat,
            ..Face::default()
        },
    )?;
    Ok(())
}

pub(super) fn apply(tx: &mut Tx, frame: &Frame, i: &Instruction) -> Result<()> {
    use Operation::*;
    let actor = frame.controller;
    let Some(target) = effects::subject(&tx.game, frame, &i.subject)? else {
        if let (Endure(count), Subject::Source) = (&i.action, &i.subject) {
            let n = count.resolve(tx, frame)?;
            if n != 0 {
                let controller = tx
                    .departed
                    .get(&frame.source)
                    .map(|p| p.1)
                    .or(frame.last_controller)
                    .ok_or_else(|| unsupported("701.63a", "missingEndureController"))?;
                if tx.game.live(controller) && range::in_range(&tx.game, actor, controller) {
                    spirit(tx, controller, n)?;
                }
            }
        }
        return Ok(());
    };
    if let Target::Player(p) = target {
        if !range::in_range(&tx.game, actor, p) {
            return Ok(());
        }
        let player = tx.game.player(p)?;
        let rule = match i.action {
            DoubleLife => {
                let life = player.life;
                mechanics::change(
                    tx,
                    frame,
                    target.clone(),
                    if life < 0 {
                        Change::LoseLife
                    } else {
                        Change::GainLife
                    },
                    life.unsigned_abs(),
                )?;
                "701.10d"
            }
            DoubleCounters(Change::Poison) => {
                let n = player.poison;
                mechanics::change(tx, frame, target.clone(), Change::Poison, n)?;
                "701.10e"
            }
            DoubleMana(lane) => {
                let amount = tx
                    .game
                    .player_mut(p)?
                    .mana
                    .get_mut(usize::from(lane))
                    .ok_or_else(|| illegal("106.1b", "manaType"))?;
                *amount = amount.checked_add(*amount).ok_or_else(capacity)?;
                "701.10f"
            }
            _ => return Err(illegal("701.1", "statusSubject")),
        };
        tx.emit(&[rule], "doubled", json!({"target":target}));
        return Ok(());
    }
    let Target::Object(id) = target else {
        unreachable!()
    };
    let object = tx.game.object(id)?;
    if matches!(i.action, DoubleDamage) {
        if tx.game.range.is_some() {
            return Err(unsupported("801.13a", "doubleDamageRange"));
        }
        if tx.game.replacements.len() >= 128 {
            return Err(capacity());
        }
        let key = loop {
            tx.spend()?;
            let key = tx.game.allocate()?;
            if !tx.game.replacements.iter().any(|r| r.id == key)
                && !tx.game.shields.iter().any(|s| s.id == key)
            {
                break key;
            }
        };
        tx.game.replacements.push(Replacement {
            duration: None,
            id: key,
            source: None,
            kind: Change::Damage,
            target: None,
            rewrite: Rewrite::DoubleDamageFrom(id),
            optional: false,
            once: false,
            until_end: true,
        });
        tx.emit(
            &["701.10g"],
            "damageDoublerCreated",
            json!({"source":id,"replacement":key}),
        );
        return Ok(());
    }
    if object.zone != Zone::Battlefield {
        return Ok(());
    }
    let Some(o) = layers::evaluate(&tx.game)?.into_iter().find(|o| o.id == id) else {
        return Ok(());
    };
    if !shields::local(&tx.game, actor, &o)? {
        return Ok(());
    }
    let creature = o.front.types.contains(&Kind::Creature);
    let rule = match &i.action {
        DoubleStats(stats) | TripleStats(stats) if creature => {
            let triple = matches!(i.action, TripleStats(_));
            let power = increment(if stats.power { o.front.power } else { 0 }, triple)
                .ok_or_else(capacity)?;
            let toughness = increment(
                if stats.toughness {
                    o.front.toughness
                } else {
                    0
                },
                triple,
            )
            .ok_or_else(capacity)?;
            if tx.game.layers.len() >= 128 {
                return Err(capacity());
            }
            effects::modify(tx, id, Modification::Adjust { power, toughness })?;
            tx.game.layers.last_mut().ok_or_else(capacity)?.until_end = stats.until_end;
            if triple {
                "701.11b"
            } else {
                "701.10b"
            }
        }
        DoubleCounters(kind) => {
            let n = match kind {
                Change::Plus => o.status.plus,
                Change::Minus => o.status.minus,
                Change::Defense => o.status.defense,
                Change::Age => o.status.counter23.age,
                Change::Fade => o.status.counter23.fade,
                Change::Charge => o.status.counter23.charge,
                Change::Lore => o.status.counter23.lore,
                Change::Loyalty => o.status.loyalty,
                _ => return Err(illegal("701.10e", "counterKind")),
            };
            mechanics::change(tx, frame, target, *kind, n)?;
            "701.10e"
        }
        Goad if creature => {
            let list = &mut tx.game.object_mut(id)?.status.goaded_by;
            if list.contains(&actor) {
                return Ok(());
            }
            list.push(actor);
            "701.15a"
        }
        Detain => {
            let list = &mut tx.game.object_mut(id)?.status.detained_by;
            if !list.contains(&actor) {
                list.push(actor);
            }
            "701.35a"
        }
        Regenerate => {
            tx.game.object_mut(id)?.status.regeneration =
                o.status.regeneration.checked_add(1).ok_or_else(capacity)?;
            "701.19a"
        }
        Monstrosity(count) => {
            if o.status.monstrous_count.is_some() {
                return Ok(());
            }
            let n = count.resolve(tx, frame)?;
            mechanics::change(tx, frame, target, Change::Plus, n)?;
            tx.game.object_mut(id)?.status.monstrous_count = Some(n);
            "701.37a"
        }
        Suspect if creature => {
            if o.status.suspected_layer.is_some() {
                return Ok(());
            }
            if tx.game.layers.len() >= 128 {
                return Err(capacity());
            }
            effects::modify(tx, id, Modification::Grant(Keyword::Menace))?;
            let layer = tx.game.layers.last_mut().ok_or_else(capacity)?;
            layer.changes.push(Modification::Grant(Keyword::CantBlock));
            let key = layer.id;
            tx.game.object_mut(id)?.status.suspected_layer = Some(key);
            "701.60a"
        }
        ClearSuspicion => {
            let Some(key) = tx.game.object_mut(id)?.status.suspected_layer.take() else {
                return Ok(());
            };
            tx.game.layers.retain(|e| e.id != key);
            "701.60a"
        }
        Endure(count) => {
            let n = count.resolve(tx, frame)?;
            if n == 0 {
                return Ok(());
            }
            let controller = o.controller.unwrap_or(o.owner);
            if tx.choose(
                controller,
                "701.63a",
                vec![json!("spirit"), json!("counters")],
            )? == 0
            {
                spirit(tx, controller, n)?;
            } else {
                mechanics::change(tx, frame, target, Change::Plus, n)?;
            }
            "701.63a"
        }
        DoubleStats(_) | TripleStats(_) | Suspect | Goad => return Ok(()),
        _ => return Err(illegal("701.1", "statusSubject")),
    };
    tx.emit(
        &[rule],
        "statusAction",
        json!({"object":id,"action":i.action}),
    );
    let event = match i.action {
        Monstrosity(_) => Signal::BecameMonstrous,
        Suspect => Signal::BecameSuspected,
        ClearSuspicion => Signal::SuspicionCleared,
        _ => return Ok(()),
    };
    observe(tx, event, id)
}

fn observe(tx: &mut Tx, event: Signal, id: Id) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let controller = field
        .iter()
        .find(|p| p.id == id)
        .and_then(|p| p.controller)
        .ok_or(Stop::InvalidState {
            reason: "designationController",
        })?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event,
            actor: controller,
            object: Some(id),
            related: Some(id),
        },
    )?;
    Ok(())
}
