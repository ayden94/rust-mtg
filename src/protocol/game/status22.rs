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

impl Count {
    fn resolve(&self, game: &Game, frame: &Frame) -> Result<u64> {
        match self {
            Self::Fixed(n) => Ok(*n),
            Self::Reference(Reference::AnnouncedX) => frame
                .announced_x
                .ok_or_else(|| unsupported("107.3", "missingAnnouncedX")),
            Self::Reference(Reference::MonstrousX) => game
                .objects
                .iter()
                .find(|o| o.id == frame.source)
                .and_then(|o| o.status.monstrous_count)
                .ok_or_else(|| unsupported("701.37c", "missingMonstrousX")),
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

pub(super) fn regenerate(tx: &mut Tx, o: &Object) -> Result<bool> {
    let permanent = o.front.keywords.contains(&Keyword::StaticRegeneration);
    let shield = o.status.regeneration != 0;
    if (!permanent && !shield) || o.front.keywords.contains(&Keyword::CantRegenerate) {
        return Ok(false);
    }
    let use_shield = shield
        && (!permanent
            || tx.choose(
                o.controller.unwrap_or(o.owner),
                "616.1",
                vec![json!("static"), json!("shield")],
            )? == 1);
    let s = &mut tx.game.object_mut(o.id)?.status;
    if use_shield {
        s.regeneration -= 1;
    }
    s.damage = 0;
    s.deathtouch = false;
    s.tapped = true;
    let combat = &mut tx.game.combat;
    combat.attacks.retain(|a| a.attacker != o.id);
    combat
        .blocks
        .retain(|b| b.blocker != o.id && b.attacker != o.id);
    combat.first_strikers.retain(|id| *id != o.id);
    combat.blocked.retain(|id| *id != o.id);
    combat.defenders.remove(&o.id);
    tx.emit(
        &[if use_shield { "701.19a" } else { "701.19b" }],
        "regenerated",
        json!({"object":o.id}),
    );
    Ok(true)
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
            let n = count.resolve(&tx.game, frame)?;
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
            let n = count.resolve(&tx.game, frame)?;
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
            if let Some(key) = tx.game.object_mut(id)?.status.suspected_layer.take() {
                tx.game.layers.retain(|e| e.id != key);
            }
            "701.60a"
        }
        Endure(count) => {
            let n = count.resolve(&tx.game, frame)?;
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
    Ok(())
}
