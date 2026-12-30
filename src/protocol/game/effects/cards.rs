use super::*;

// Choices name the next card from the top down. This represents every
// ordering without constructing a factorial number of options.
pub(in crate::protocol::game) fn order(
    tx: &mut Tx,
    p: Seat,
    rule: &'static str,
    mut ids: Vec<Id>,
    n: usize,
) -> Result<Vec<Id>> {
    let mut ordered = Vec::new();
    while ordered.len() < n && !ids.is_empty() {
        tx.spend()?;
        let index = tx.choose(p, rule, ids.iter().map(|id| json!(id)).collect())?;
        ordered.push(ids.remove(index));
    }
    Ok(ordered)
}

fn select_discards(
    tx: &mut Tx,
    owner: Seat,
    mut hand: Vec<Id>,
    count: usize,
    selection: Option<&DiscardSelection>,
) -> Result<Vec<Id>> {
    let n = hand.len().min(count);
    let chosen = match selection {
        None => return order(tx, owner, "701.9b", hand, n),
        Some(DiscardSelection::Player(actor)) => {
            if !tx.game.live(*actor) || !range::in_range(&tx.game, *actor, owner) {
                return Err(unsupported("701.9b", "discardChooser"));
            }
            let mark = tx.disclosures.len();
            tx.disclosures
                .extend(hand.iter().map(|&id| (id, Some(*actor))));
            let picks = order(tx, *actor, "701.9b", hand, n)?;
            tx.disclosures.truncate(mark);
            picks
        }
        Some(DiscardSelection::Random(indices)) => {
            if indices.len() != n {
                return Err(Stop::InvalidRequest {
                    reason: "discardRandomLength",
                });
            }
            if n == 0 {
                return Ok(Vec::new());
            }
            let mut picks = Vec::new();
            for &index in indices {
                tx.spend()?;
                if index >= hand.len() {
                    return Err(Stop::InvalidRequest {
                        reason: "discardRandomIndex",
                    });
                }
                picks.push(hand.remove(index));
            }
            tx.irreversible = true;
            tx.emit(
                &["701.9b"],
                "randomDiscard",
                json!({"player":owner,"indices":indices}),
            );
            picks
        }
    };
    let rule = if tx.game.player(owner)?.discard_to_library.is_some() {
        "401.4"
    } else {
        "404.3"
    };
    order(tx, owner, rule, chosen, n)
}

pub(in crate::protocol::game) fn position(tx: &mut Tx, id: Id, bottom: bool) -> Result<()> {
    tx.spend()?;
    let id = choices22::reordered(tx, id)?;
    // Reordering a commander already in the library isn't a zone change.
    let objects = &mut tx.game.objects;
    let i = objects
        .iter()
        .position(|o| o.id == id)
        .ok_or(Stop::InvalidState { reason: "library" })?;
    let card = objects.remove(i);
    if bottom {
        objects.push(card);
    } else {
        objects.insert(0, card);
    }
    Ok(())
}

pub(super) fn apply(tx: &mut Tx, p: Seat, count: usize, effect: &Effect) -> Result<()> {
    let (zone, rule, event) = match effect {
        Effect::Discard { .. } => (Zone::Hand, "701.9b", "discard"),
        Effect::Scry { .. } => return lib22::scry(tx, &[p], count),
        Effect::Surveil { .. } => (Zone::Library, "701.25a", "surveil"),
        _ => return Err(unsupported("608.2c", "cardEffect")),
    };
    if count == 0 && zone != Zone::Hand {
        return Ok(());
    }
    let mut cards: Vec<_> = tx
        .game
        .objects
        .iter()
        .filter(|o| o.owner == p && o.zone == zone)
        .map(|o| o.id)
        .collect();
    if zone == Zone::Library {
        cards.truncate(count);
        tx.irreversible |= !cards.is_empty();
    }
    let grave = match effect {
        Effect::Discard { selection, .. } => {
            let selected = select_discards(tx, p, cards, count, selection.as_ref())?;
            if count == 0 {
                return Ok(());
            }
            let actual = selected.len();
            for id in selected.into_iter().rev() {
                zones::discard(tx, p, id, None)?;
            }
            tx.emit(&[rule, "701.9a"], event, json!({"player":p,"count":actual}));
            return Ok(());
        }
        _ => {
            let mut kept = Vec::new();
            let mut moved = Vec::new();
            for id in cards {
                tx.spend()?;
                let options = vec![json!({"top":id}), json!({"graveyard":id})];
                if tx.choose(p, rule, options)? == 0 {
                    kept.push(id);
                } else {
                    moved.push(id);
                }
            }
            for id in order(tx, p, "401.4", kept, count)?.into_iter().rev() {
                position(tx, id, false)?;
            }
            order(tx, p, "404.3", moved, count)?
        }
    };
    for id in grave.into_iter().rev() {
        zones::relocate(
            tx,
            Movement {
                id,
                zone: Zone::Graveyard,
                player: p,
                bottom: false,
            },
        )?;
    }
    tx.emit(&[rule], event, json!({"player":p,"count":count}));
    match effect {
        Effect::Surveil { .. } => hidden22::observe(tx, Signal::Surveilled, p, None),
        _ => Ok(()),
    }
}
