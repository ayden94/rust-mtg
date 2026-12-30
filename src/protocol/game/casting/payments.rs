use super::*;
use crate::judge_casting::{affordable, debit, Debit, Settlement};
use crate::judge_cost19::{mill_balance, schedule};

#[derive(Clone, Copy)]
pub(super) enum Component {
    Mana,
    Life,
    Tap,
    Sacrifice,
    Discard,
    Selected(SpecialCost, Id),
    Mill(u16),
}

pub(super) fn plan(tx: &mut Tx, cost: &Cost, p: &Proposal) -> Result<Vec<Component>> {
    let mut parts = Vec::new();
    let mut ids = p.special_objects.iter();
    for &payment in &cost.special {
        tx.spend()?;
        parts.push(match payment {
            SpecialCost::Mill { count } => Component::Mill(count),
            _ => Component::Selected(
                payment,
                *ids.next()
                    .ok_or_else(|| illegal("601.2h", "missingCostObject"))?,
            ),
        });
    }
    if ids.next().is_some() {
        return Err(illegal("601.2h", "extraCostObject"));
    }
    // The implicit zero payment also checks for unexpected spending.
    let mut order = Vec::new();
    for (present, part) in [
        (true, Component::Mana),
        (cost.life != 0, Component::Life),
        (cost.tap, Component::Tap),
        (cost.sacrifice, Component::Sacrifice),
        (cost.discard != 0, Component::Discard),
    ] {
        if present {
            order.push(parts.len());
            parts.push(part);
        }
    }
    let library: Vec<_> = parts
        .iter()
        .map(|c| matches!(c, Component::Mill(_)))
        .collect();
    for last in [false, true] {
        order.extend((0..cost.special.len()).filter(|&i| library[i] == last));
    }
    let order = p.payment_order.as_ref().unwrap_or(&order);
    // The checked permutation scan is quadratic; bound the adapter's work.
    if parts.len() > 256 {
        return Err(capacity());
    }
    if !schedule(order, &library) {
        return Err(illegal("601.2h", "paymentOrder"));
    }
    if !cost.special.is_empty() || p.payment_order.is_some() {
        tx.emit(&["601.2h"], "paymentOrder", json!({"order":order}));
    }
    Ok(order.iter().map(|&i| parts[i]).collect())
}

pub(super) fn apply(
    tx: &mut Tx,
    payer: &Payer<'_>,
    cost: &Cost,
    p: &Proposal,
    part: Component,
) -> Result<()> {
    let actor = payer.actor;
    match part {
        Component::Mana => {
            let player = tx.game.player_mut(actor)?;
            player.mana = match debit(Settlement {
                required: cost.required,
                generic: cost.generic,
                pool: player.mana,
                paid: p.payment,
                life: player.life,
                life_cost: 0,
            }) {
                Debit::Paid(remaining) => remaining,
                Debit::Mana => return Err(illegal("601.2h", "manaPayment")),
                Debit::Life => return Err(illegal("119.4", "lifePayment")),
            };
        }
        Component::Life => {
            if !affordable(tx.game.player(actor)?.life, cost.life) {
                return Err(illegal("119.4", "lifePayment"));
            }
            changes::apply(
                tx,
                Adjustment {
                    source: Some(payer.source),
                    face: payer.face.cloned(),
                    controller: actor,
                    target: Target::Player(actor),
                    kind: Change::LoseLife,
                    amount: cost.life,
                    combat: false,
                },
            )?;
        }
        Component::Tap => tap(tx, &controlled(&tx.game, actor, payer.source)?)?,
        Component::Sacrifice => {
            let permanent = controlled(&tx.game, actor, payer.source)?;
            move_card(tx, permanent.id, Zone::Graveyard, permanent.owner)?;
        }
        Component::Discard => {
            let mut discarded = BTreeSet::new();
            for &id in &p.discard {
                tx.spend()?;
                let card = tx.game.object(id)?;
                if !discarded.insert(id) || card.zone != Zone::Hand || card.owner != actor {
                    return Err(illegal("601.2h", "discardCard"));
                }
                move_card(tx, id, Zone::Graveyard, actor)?;
            }
        }
        Component::Selected(payment, id) => selected(tx, actor, payment, id)?,
        Component::Mill(count) => mill(tx, actor, count)?,
    }
    Ok(())
}

fn selected(tx: &mut Tx, actor: Seat, payment: SpecialCost, id: Id) -> Result<()> {
    let rule = match payment {
        SpecialCost::Tap { kind } | SpecialCost::Sacrifice { kind } => {
            let permanent = controlled(&tx.game, actor, id)?;
            if kind.is_some_and(|ty| !permanent.front.types.contains(&ty)) {
                return Err(illegal("118.3", "permanentCostType"));
            }
            if matches!(payment, SpecialCost::Tap { .. }) {
                // This is not the tap symbol. Summoning sickness does not apply.
                if permanent.status.tapped {
                    return Err(illegal("701.26a", "alreadyTapped"));
                }
                effects::set_tapped(tx, &permanent, true)?;
                "701.26a"
            } else {
                move_card(tx, id, Zone::Graveyard, permanent.owner)?;
                "701.21a"
            }
        }
        SpecialCost::ExileGraveyard { kind } => {
            let card = tx.game.object(id)?;
            if card.zone != Zone::Graveyard || card.owner != actor || card.token {
                return Err(illegal("118.3", "graveyardCostCard"));
            }
            if let Some(ty) = kind {
                if !definitions::inspect(&tx.game, id)?.types.contains(&ty) {
                    return Err(illegal("118.3", "graveyardCostType"));
                }
            }
            move_card(tx, id, Zone::Exile, actor)?;
            "701.13a"
        }
        SpecialCost::Mill { .. } => return Err(Stop::InvalidState { reason: "costPlan" }),
    };
    tx.emit(
        &["118.3", "601.2h", rule],
        "paidObject",
        json!({"actor":actor,"object":id,"cost":payment}),
    );
    Ok(())
}

fn mill(tx: &mut Tx, actor: Seat, count: u16) -> Result<()> {
    if tx.irreversible && tx.mill_log.is_empty() {
        return Err(unsupported("734.1", "mixedLibraryCosts"));
    }
    let mut cards: Vec<_> = tx
        .game
        .objects
        .iter()
        .filter(|o| o.zone == Zone::Library && o.owner == actor)
        .take(usize::from(count))
        .map(|o| o.id)
        .collect();
    if mill_balance(cards.len(), count).is_none() {
        return Err(illegal("701.17b", "millCostShortfall"));
    }
    let mut top_first = Vec::new();
    while !cards.is_empty() {
        tx.spend()?;
        let i = tx.choose(actor, "404.3", cards.iter().map(|id| json!(id)).collect())?;
        top_first.push(cards.remove(i));
    }
    if !top_first.is_empty() {
        retain_mill(tx, actor, &top_first)?;
        tx.mill_log.push(top_first);
    }
    Ok(())
}

pub(in crate::protocol::game) fn retain_mill(
    tx: &mut Tx,
    actor: Seat,
    top_first: &[Id],
) -> Result<()> {
    for &id in top_first.iter().rev() {
        move_card(tx, id, Zone::Graveyard, actor)?;
    }
    tx.emit(
        &["601.2h", "701.17a", "404.3"],
        "millCost",
        json!({"actor":actor,"topFirst":top_first}),
    );
    Ok(())
}
