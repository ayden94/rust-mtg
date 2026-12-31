use super::*;
use crate::judge_mode19::{eligible, Candidate};

fn opponents(game: &Game, controller: Seat) -> Vec<Seat> {
    let mut order = game.apnap();
    order.sort_by_key(|&s| (s <= controller, s));
    let seats: Vec<_> = order
        .iter()
        .map(|&s| Candidate {
            opponent: game.opponents(controller, s),
            local: range::in_range(game, controller, s),
        })
        .collect();
    order
        .into_iter()
        .enumerate()
        .filter_map(|(i, seat)| eligible(&seats, i).then_some(seat))
        .collect()
}

// The controller chooses actual targets later. Each targeting phrase needs
// distinct candidates, but different phrases can reuse the same candidates.
fn targets_exist(
    tx: &mut Tx,
    frame: &Frame,
    context: &Context<'_>,
    groups: &[Group],
) -> Result<bool> {
    for group in groups {
        tx.spend()?;
        if group.min > group.max || group.max == 0 {
            return Err(Stop::InvalidState {
                reason: "targetGroupBounds",
            });
        }
        if group.min == 0 || !context.meets(&group.condition) {
            continue;
        }
        if group
            .divide
            .as_ref()
            .is_some_and(|d| d.amount < u64::from(group.min))
        {
            return Ok(false);
        }
        let mut needed = group.min;
        let players = tx.game.apnap();
        for i in 0..players.len() + tx.game.objects.len() {
            tx.spend()?;
            let target = match players.get(i) {
                Some(&seat) => Target::Player(seat),
                None => Target::Object(tx.game.objects[i - players.len()].id),
            };
            if effects::legal(&tx.game, frame, &target, group.kind)? {
                needed -= 1;
                if needed == 0 {
                    break;
                }
            }
        }
        if needed != 0 {
            return Ok(false);
        }
    }
    Ok(true)
}

// The proposed payment is not a veto over the opponent's choice. Count
// available one-mana abilities, reserving the source if the cost taps it.
fn affordable(game: &Game, frame: &Frame, field: &[Object], cost: &Cost) -> Result<bool> {
    if !cost.special.is_empty() {
        return Err(unsupported("700.2e", "externalSpecialPayment"));
    }
    let actor = frame.controller;
    let player = game.player(actor)?;
    if (cost.life > 0 && game.pool_has(actor, |p| p.cant_lose_life)?)
        || !crate::judge_casting::affordable(player.life, cost.life)
        || game
            .objects
            .iter()
            .filter(|o| o.owner == actor && o.zone == Zone::Hand)
            .count()
            < usize::from(cost.discard)
    {
        return Ok(false);
    }
    let mut mana = player.mana;
    let mut source_available = false;
    for object in field.iter().filter(|o| o.controller == Some(actor)) {
        let can_tap = casting::check_tap(object).is_ok();
        if object.id == frame.source {
            source_available = !cost.tap || can_tap;
            if cost.tap {
                continue;
            }
        }
        if let Some(lane) = object.front.mana_lane.filter(|&i| i < 6 && can_tap) {
            let pool = &mut mana[usize::from(lane)];
            *pool = pool.saturating_add(1);
        }
    }
    Ok((source_available || !(cost.tap || cost.sacrifice))
        && mana.iter().zip(cost.required).all(|(&n, due)| n >= due)
        && crate::progression::total(&mana)
            >= crate::progression::total(&cost.required) + u128::from(cost.generic))
}

pub(super) fn choose(
    tx: &mut Tx,
    frame: &Frame,
    tax: u64,
    ability: &Ability,
    selection: &Selection,
    context: &Context<'_>,
) -> Result<Vec<usize>> {
    let controller = frame.controller;
    let seats = opponents(&tx.game, controller);
    if seats.is_empty() {
        return Err(illegal("700.2e", "noModeChooser"));
    }
    if selection.modes.len() < 2 || selection.min_modes > selection.max_modes {
        return Err(Stop::InvalidState {
            reason: "externalModes",
        });
    }
    if frame.spell
        && frame
            .last_known
            .as_ref()
            .is_some_and(|face| face.enchant.is_some())
    {
        return Err(unsupported("303.4a", "externalAuraModes"));
    }
    if !targets_exist(tx, frame, context, &selection.groups)? {
        return Err(illegal("700.2a", "noLegalModes"));
    }
    let mut candidates = Vec::new();
    for (i, mode) in selection.modes.iter().enumerate() {
        tx.spend()?;
        if mode.weight.is_some() && selection.budget.is_none() {
            return Err(Stop::InvalidState {
                reason: "missingModeBudget",
            });
        }
        if context.meets(&mode.condition) && targets_exist(tx, frame, context, &mode.groups)? {
            candidates.push(i);
        }
    }
    let field = layers::evaluate(&tx.game)?;
    let budget = selection.budget.unwrap_or(u16::MAX);
    let mut options = Vec::new();
    let mut ordered: Vec<usize> = Vec::new();
    // Each level keeps the next candidate and the budget before its choice.
    // A complete option is a multiset, not a permutation of printed modes.
    let mut levels = vec![(0, budget)];
    let mut slots = 0usize;
    while let Some((next, remaining)) = levels.last_mut() {
        tx.spend()?;
        let first = ordered
            .last()
            .map_or(0, |&i| i + usize::from(!selection.repeat));
        if *next == first && count_allowed(selection.min_modes, selection.max_modes, ordered.len())
        {
            let costs: Vec<_> = ordered
                .iter()
                .filter_map(|&i| selection.modes[candidates[i]].cost.clone())
                .collect();
            let payable = match casting::price(tx, ability, context.proposal, tax, &costs) {
                Ok(cost) => affordable(&tx.game, frame, &field, &cost)?,
                Err(Stop::Illegal {
                    reason: "sourceUsedTwice",
                    ..
                }) => false,
                Err(stop) => return Err(stop),
            };
            if payable {
                slots += ordered.len().max(1);
                if slots > 65536 {
                    return Err(capacity());
                }
                options.push(ordered.iter().map(|&i| candidates[i]).collect::<Vec<_>>());
            }
        }
        if ordered.len() == usize::from(selection.max_modes) || *next == candidates.len() {
            levels.pop();
            ordered.pop();
            continue;
        }
        let i = *next;
        *next += 1;
        let mode = &selection.modes[candidates[i]];
        if let Some(rest) = occurrence(
            i,
            ordered.last().copied(),
            selection.repeat,
            true,
            mode.weight.unwrap_or(1),
            *remaining,
        ) {
            ordered.push(i);
            levels.push((i + usize::from(!selection.repeat), rest));
        }
    }
    if options.is_empty() {
        return Err(illegal("700.2a", "noLegalModes"));
    }
    let chooser = seats[tx.choose(
        controller,
        "700.2e",
        seats.iter().map(|s| json!({"chooser":s})).collect(),
    )?];
    let index = tx.choose(
        chooser,
        "700.2e",
        options.iter().map(|m| json!({"modes":m})).collect(),
    )?;
    let modes = options.swap_remove(index);
    tx.emit(
        &["700.2e", "801.5b", "801.5c"],
        "modesChosen",
        json!({"controller":controller,"chooser":chooser,"modes":modes}),
    );
    Ok(modes)
}
