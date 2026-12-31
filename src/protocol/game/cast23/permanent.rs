use super::*;

pub(super) fn encode(tx: &mut Tx, f: &Frame) -> Result<()> {
    if !tx
        .game
        .objects
        .iter()
        .any(|o| o.id == f.source && o.zone == Zone::Stack && !o.status.spell_copy)
    {
        return Ok(());
    }
    let creatures: Vec<_> = layers::evaluate(&tx.game)?
        .into_iter()
        .filter(|o| o.controller == Some(f.controller) && o.front.types.contains(&Kind::Creature))
        .map(|o| o.id)
        .collect();
    let i = tx.choose(
        f.controller,
        "702.99a",
        std::iter::once(json!("decline"))
            .chain(creatures.iter().map(|id| json!(id)))
            .collect(),
    )?;
    if i > 0 {
        let id = copies::exile(tx, f.source, f.controller)?;
        tx.game.object_mut(id)?.status.encoded_on = Some(creatures[i - 1]);
        tx.emit(
            &["702.99a", "702.99c"],
            "encoded",
            json!({"card":id,"host":creatures[i-1]}),
        );
    }
    Ok(())
}

pub(in crate::protocol::game) fn hit(tx: &mut Tx, actor: Seat, source: &Object) -> Result<()> {
    let cards: Vec<_> = tx
        .game
        .objects
        .iter()
        .filter(|o| {
            o.zone == Zone::Exile
                && o.status.encoded_on == Some(source.id)
                && source.front.cipher_links.contains(&o.id)
        })
        .map(|o| o.id)
        .collect();
    for id in cards {
        tx.spend()?;
        enqueue(tx, source.id, actor, Triggered::Cipher(id));
    }
    Ok(())
}
pub(super) fn cipher(tx: &mut Tx, f: &Frame, id: Id) -> Result<()> {
    if let Some(o) = tx
        .game
        .objects
        .iter()
        .find(|o| o.id == id && o.zone == Zone::Exile)
    {
        let face = o.front.clone();
        copies::cast_card_copy(tx, f.controller, &face, "702.99a")?;
    }
    Ok(())
}

pub(in crate::protocol::game) fn enter(tx: &mut Tx, o: &Object) -> Result<()> {
    let id = o.id;
    for &index in &o.status.offspring_paid {
        if matches!(
            o.front.cast23.get(index),
            Some(KeywordAbility::Offspring(_))
        ) {
            let object = tx.game.object(id)?;
            if object.back.is_some()
                || object.status.merged.is_some()
                || object.status.melded.is_some()
            {
                return Err(unsupported("707.8a", "offspringCopyFaces"));
            }
            let face = layers::copiable(&tx.game, id)?;
            enqueue(
                tx,
                id,
                o.controller.ok_or(Stop::InvalidState {
                    reason: "offspringController",
                })?,
                Triggered::Offspring(face),
            );
        }
    }
    Ok(())
}
pub(super) fn offspring(tx: &mut Tx, f: &Frame, prior: &Face) -> Result<()> {
    let mut face = if tx
        .game
        .objects
        .iter()
        .any(|o| o.id == f.source && o.zone == Zone::Battlefield)
    {
        layers::copiable(&tx.game, f.source)?
    } else {
        prior.clone()
    };
    face.power = 1;
    face.toughness = 1;
    face.definitions.push(definitions::Definition::CopyExcept {
        fixed: vec![
            definitions::Characteristic::Power,
            definitions::Characteristic::Toughness,
        ],
    });
    definitions::copied(&mut face)?;
    zones::create_batch(tx, f.controller, face, 1)?;
    tx.emit(&["702.175a"], "offspring", json!({"source":f.source}));
    Ok(())
}

pub(super) fn prowess(tx: &mut Tx, f: &Frame) -> Result<()> {
    if !tx
        .game
        .objects
        .iter()
        .any(|o| o.id == f.source && o.zone == Zone::Battlefield)
    {
        return Ok(());
    }
    effects::modify(
        tx,
        f.source,
        Modification::Adjust {
            power: 1,
            toughness: 1,
        },
    )?;
    tx.game
        .layers
        .last_mut()
        .ok_or(Stop::InvalidState {
            reason: "prowessLayer",
        })?
        .until_end = true;
    tx.emit(&["702.108a"], "prowess", json!({"source":f.source}));
    Ok(())
}

pub(super) fn extort(tx: &mut Tx, f: &Frame) -> Result<()> {
    let p = f.controller;
    let mana = tx.game.player(p)?.mana;
    let lanes: Vec<_> = [0usize, 2].into_iter().filter(|&i| mana[i] > 0).collect();
    let i = tx.choose(
        p,
        "702.101a",
        std::iter::once(json!("decline"))
            .chain(lanes.iter().map(|i| json!({"payLane":i})))
            .collect(),
    )?;
    if i == 0 {
        return Ok(());
    }
    tx.game.player_mut(p)?.mana[lanes[i - 1]] -= 1;
    let mut totals = Vec::new();
    let mut batch = Vec::new();
    for seat in tx
        .game
        .apnap()
        .into_iter()
        .filter(|&seat| tx.game.opponents(p, seat) && range::in_range(&tx.game, p, seat))
    {
        // Damage and loss are individual, but both heads mirror the same pool.
        if !tx.game.giant() || tx.game.representative(seat) == seat {
            totals.push((seat, tx.game.player(seat)?.life));
        }
        batch.push(Adjustment {
            source: Some(f.source),
            face: f.last_known.as_deref().cloned(),
            controller: p,
            target: Target::Player(seat),
            kind: Change::LoseLife,
            amount: 1,
            combat: false,
        });
    }
    changes::simultaneous(tx, batch)?;
    let mut gain = 0u64;
    for (seat, life) in totals {
        gain = gain
            .checked_add(crate::judge_cast23::lost(life, tx.game.player(seat)?.life))
            .ok_or_else(capacity)?;
    }
    mechanics::change(tx, f, Target::Player(p), Change::GainLife, gain)?;
    tx.emit(&["702.101a"], "extort", json!({"gain":gain}));
    Ok(())
}
