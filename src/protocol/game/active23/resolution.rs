use super::*;

pub(in crate::protocol::game) fn resolve(tx: &mut Tx, f: &Frame, work: &Work) -> Result<()> {
    if f.source == 0 || f.spell {
        return Err(Stop::InvalidState {
            reason: "keywordFrame",
        });
    }
    let id = f.source;
    if !matches!(
        work,
        Work::Embalm | Work::Eternalize | Work::Encore | Work::Scavenge | Work::Craft
    ) && !tx
        .game
        .objects
        .iter()
        .any(|o| o.id == id && o.zone == Zone::Battlefield)
    {
        return Ok(());
    }
    match work {
        Work::Embalm | Work::Eternalize | Work::Encore => tokens::create(tx, f, work),
        Work::Scavenge => {
            let Some(Target::Object(target)) = effects::subject(&tx.game, f, &Subject::Target(0))?
            else {
                return Ok(());
            };
            let power = match f.related.filter(|&id| tx.game.object(id).is_ok()) {
                Some(exiled) => definitions::inspect(&tx.game, exiled)?.power,
                None => {
                    f.last_known
                        .as_ref()
                        .ok_or(Stop::InvalidState {
                            reason: "scavengePower",
                        })?
                        .power
                }
            };
            changes::apply(
                tx,
                Adjustment {
                    source: Some(id),
                    face: f.last_known.as_deref().cloned(),
                    controller: f.controller,
                    target: Target::Object(target),
                    kind: Change::Plus,
                    amount: kernel::counters(0, power).ok_or_else(capacity)?,
                    combat: false,
                },
            )
        }
        Work::Craft => transform(tx, f),
        Work::AuraSwap => swap(tx, f),
        Work::LevelUp => {
            let n = &mut tx.game.object_mut(id)?.status.active23.level;
            *n = kernel::counters(*n, 1).ok_or_else(capacity)?;
            tx.emit(&["702.87a"], "levelUp", json!({"source":id,"amount":1}));
            Ok(())
        }
        Work::Crew => {
            effects::modify_many(
                tx,
                id,
                vec![
                    Modification::AddType(Kind::Artifact),
                    Modification::AddType(Kind::Creature),
                ],
            )?;
            tx.game
                .layers
                .last_mut()
                .ok_or(Stop::InvalidState {
                    reason: "crewLayer",
                })?
                .until_end = true;
            tx.emit(&["702.122a", "702.122e"], "crewed", json!({"source":id}));
            let field = layers::evaluate(&tx.game)?;
            settle::observe(
                tx,
                &field,
                Occurrence {
                    event: Signal::BecomesCrewed,
                    actor: f.controller,
                    object: Some(id),
                    related: Some(id),
                },
            )
        }
        Work::Saddle => {
            tx.game.object_mut(id)?.status.active23.saddled = true;
            tx.emit(&["702.171a", "702.171b"], "saddled", json!({"source":id}));
            Ok(())
        }
        Work::Station { creature, power } => {
            let current = layers::evaluate(&tx.game)?
                .into_iter()
                .find(|o| o.id == *creature)
                .map_or(*power, |o| o.front.power);
            changes::apply(
                tx,
                Adjustment {
                    source: Some(id),
                    face: f.last_known.as_deref().cloned(),
                    controller: f.controller,
                    target: Target::Object(id),
                    kind: Change::Charge,
                    amount: kernel::counters(0, current).ok_or_else(capacity)?,
                    combat: false,
                },
            )?;
            tx.emit(
                &["702.184a"],
                "station",
                json!({"source":id,"creature":creature,"amount":current.max(0)}),
            );
            Ok(())
        }
    }
}

fn swap(tx: &mut Tx, f: &Frame) -> Result<()> {
    let actor = f.controller;
    let item = tx.game.object(f.source)?;
    if item.owner != actor || item.status.attached_to.is_none() {
        return Ok(());
    }
    if item.commander || item.token {
        return Err(unsupported("702.65b", "nonstandardAuraExchange"));
    }
    let mut options = vec![None];
    for card in &tx.game.objects {
        if card.zone == Zone::Hand
            && card.owner == actor
            && !card.token
            && card.front.types.contains(&Kind::Enchantment)
            && card
                .front
                .subtypes
                .iter()
                .any(|name| name.eq_ignore_ascii_case("Aura"))
        {
            options.push(Some(card.id));
        }
    }
    let i = tx.choose(
        actor,
        "702.65a",
        options.iter().map(|id| json!(id)).collect(),
    )?;
    if let Some(id) = options[i] {
        actions::exchange::transfer(tx, actor, &[f.source], Zone::Hand, &[id])?
    }
    Ok(())
}

fn transform(tx: &mut Tx, f: &Frame) -> Result<()> {
    let Some(card) = tx
        .game
        .objects
        .iter()
        .find(|o| Some(o.id) == f.related && o.zone == Zone::Exile && !o.token)
    else {
        return Ok(());
    };
    if card.modal
        || !card.back.as_ref().is_some_and(|b| {
            !b.types
                .iter()
                .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
        })
    {
        return Ok(());
    }
    let movement = Movement {
        id: card.id,
        zone: Zone::Battlefield,
        player: card.owner,
        bottom: false,
    };
    let id = zones::relocate_with(tx, movement, |tx, id| {
        let status = &mut tx.game.object_mut(id)?.status;
        status.transformed = true;
        status.active23.materials.clone_from(&f.related_components);
        Ok(())
    })?;
    tx.emit(
        &["702.167a", "702.167c"],
        "crafted",
        json!({"object":id,"materials":f.related_components}),
    );
    Ok(())
}
