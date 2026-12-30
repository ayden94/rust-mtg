use super::*;

// Choices name the next card from the top down. This represents every
// ordering without constructing a factorial number of options.
fn order(tx: &mut Tx, p: Seat, rule: &'static str, mut ids: Vec<Id>, n: usize) -> Result<Vec<Id>> {
    let mut ordered = Vec::new();
    while ordered.len() < n && !ids.is_empty() {
        tx.spend()?;
        let index = tx.choose(p, rule, ids.iter().map(|id| json!(id)).collect())?;
        ordered.push(ids.remove(index));
    }
    Ok(ordered)
}

fn position(tx: &mut Tx, id: Id, bottom: bool) -> Result<()> {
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
        Effect::Mill { .. } => (Zone::Library, "701.17a", "mill"),
        Effect::Scry { .. } => (Zone::Library, "701.22a", "scry"),
        Effect::Surveil { .. } => (Zone::Library, "701.25a", "surveil"),
        _ => return Err(unsupported("608.2c", "cardEffect")),
    };
    if count == 0 {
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
    let mut grave = Vec::new();
    match effect {
        Effect::Discard { .. } => grave = order(tx, p, rule, cards, count)?,
        Effect::Mill { .. } => grave = order(tx, p, "404.3", cards, count)?,
        _ => {
            let scry = matches!(effect, Effect::Scry { .. });
            let other = if scry { "bottom" } else { "graveyard" };
            let mut kept = Vec::new();
            let mut moved = Vec::new();
            for id in cards {
                tx.spend()?;
                let options = vec![json!({"top":id}), json!({(other):id})];
                if tx.choose(p, rule, options)? == 0 {
                    kept.push(id);
                } else {
                    moved.push(id);
                }
            }
            for id in order(tx, p, "401.4", kept, count)?.into_iter().rev() {
                position(tx, id, false)?;
            }
            if scry {
                for id in order(tx, p, "401.4", moved, count)? {
                    position(tx, id, true)?;
                }
            } else {
                grave = order(tx, p, "404.3", moved, count)?;
            }
        }
    }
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
        Effect::Scry { .. } => hidden22::observe(tx, Signal::Scried, p, None),
        Effect::Surveil { .. } => hidden22::observe(tx, Signal::Surveilled, p, None),
        _ => Ok(()),
    }
}
