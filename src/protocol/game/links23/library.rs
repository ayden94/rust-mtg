use super::*;

pub(in crate::protocol::game) fn dredge(tx: &mut Tx, draw: &Adjustment) -> Result<bool> {
    let (Change::Draw, Target::Player(player)) = (draw.kind, &draw.target) else {
        return Ok(false);
    };
    let player = *player;
    let size = tx
        .game
        .objects
        .iter()
        .filter(|o| o.owner == player && o.zone == Zone::Library)
        .count();
    let mut candidates = Vec::new();
    for o in tx
        .game
        .objects
        .iter()
        .filter(|o| o.owner == player && o.zone == Zone::Graveyard && !o.token)
    {
        for profile in &o.front.links23 {
            if let Profile::Dredge { count } = profile {
                if crate::judge_links23::library_remainder(size, *count).is_some() {
                    candidates.push((o.id, *count));
                }
            }
        }
    }
    if candidates.is_empty() {
        return Ok(false);
    }
    let mut options = vec![json!("continueDraw")];
    options.extend(
        candidates
            .iter()
            .map(|(id, n)| json!({"dredge":id,"count":n})),
    );
    let pick = tx.choose(player, "702.52a", options)?;
    if pick == 0 {
        return Ok(false);
    }
    let (source, n) = candidates[pick - 1];
    if tx
        .game
        .replacements
        .iter()
        .any(|r| r.kind == Change::Mill && matches!(r.rewrite, Rewrite::Replace(Change::Draw)))
    {
        return Err(unsupported("614.5", "nestedDredgeDraw"));
    }
    changes::apply(
        tx,
        Adjustment {
            kind: Change::Mill,
            amount: u64::from(n),
            ..draw.clone()
        },
    )?;
    move_to(tx, source, Zone::Hand)?;
    tx.emit(
        &["702.52a"],
        "dredged",
        json!({"player":player,"source":source,"count":n}),
    );
    Ok(true)
}

pub(super) fn hideaway(tx: &mut Tx, frame: &Frame, count: u16) -> Result<()> {
    let seat = frame.controller;
    let mut cards: Vec<_> = keywords::library(&tx.game, seat, usize::from(count))
        .iter()
        .map(|&i| tx.game.objects[i].id)
        .collect();
    if cards.is_empty() {
        return Ok(());
    }
    let mark = tx.disclosures.len();
    tx.disclosures
        .extend(cards.iter().map(|&id| (id, Some(seat))));
    let pick = tx.choose(seat, "702.75a", cards.iter().map(|id| json!(id)).collect())?;
    tx.disclosures.truncate(mark);
    let chosen = cards.remove(pick);
    if cards.len() > 1 {
        let order = tx.links23_random.pop_front().ok_or(Stop::InvalidRequest {
            reason: "missingHideawayPermutation",
        })?;
        let slots = cards
            .iter()
            .map(|id| {
                tx.game
                    .objects
                    .iter()
                    .position(|o| o.id == *id)
                    .ok_or_else(capacity)
            })
            .collect::<Result<Vec<_>>>()?;
        cards = keywords::shuffled_order(tx, &slots, &order)?;
    }
    let fresh = move_to(tx, chosen, Zone::Exile)?;
    let status = &mut tx.game.object_mut(fresh)?.status;
    status.face_down = true;
    status.links23 = Some(Link::Hidden {
        source: frame.source,
        viewers: 1 << seat,
    });
    for id in cards {
        effects::position(tx, id, true)?;
    }
    tx.irreversible = true;
    tx.emit(
        &["702.75a"],
        "hiddenAway",
        json!({"source":frame.source,"object":fresh}),
    );
    Ok(())
}

pub(super) fn retain_viewers(game: &mut Game, field: &[Object]) {
    for o in &mut game.objects {
        if let Some(Link::Hidden { source, viewers }) = &mut o.status.links23 {
            if let Some(seat) = field
                .iter()
                .find(|o| o.id == *source)
                .and_then(|o| o.controller)
            {
                *viewers |= 1 << seat;
            }
        }
    }
}
