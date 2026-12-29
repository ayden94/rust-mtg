use super::*;
use crate::judge_shields;

pub(super) fn protected(game: &Game, field: &[Object], event: &Adjustment) -> Result<bool> {
    let Target::Object(id) = event.target else {
        return Ok(false);
    };
    if event.kind != Change::Damage
        || !field
            .iter()
            .any(|o| o.id == id && !o.front.protection.is_empty())
    {
        return Ok(false);
    }
    if event.face.is_none() && !field.iter().any(|o| Some(o.id) == event.source) {
        return Err(unsupported("702.16e", "missingSourceQuality"));
    }
    attachments::prevents(game, event)
}

pub(super) fn protect(tx: &mut Tx, event: &mut Adjustment) {
    tx.emit(
        &["702.16e", "615.6", "616.1f"],
        "damagePrevented",
        json!({"protection":true,"source":event.source,"target":event.target,
            "prevented":event.amount,"damage":0}),
    );
    event.amount = 0;
}

fn local_event(
    game: &Game,
    field: &[Object],
    actor: Seat,
    event: &Adjustment,
    check_source: bool,
) -> Result<bool> {
    if check_source {
        let in_range = match field.iter().find(|o| Some(o.id) == event.source) {
            Some(o) => shields::local(game, actor, o)?,
            None => range::in_range(game, actor, event.controller),
        };
        if !in_range {
            return Ok(false);
        }
    }
    match event.target {
        Target::Player(p) => Ok(range::in_range(game, actor, p)),
        Target::Object(id) => match field.iter().find(|o| o.id == id) {
            Some(o) => shields::local(game, actor, o),
            None => Ok(false),
        },
    }
}

pub(super) fn replacement_in_range(
    game: &Game,
    field: &[Object],
    replacement: &Replacement,
    event: &Adjustment,
) -> Result<bool> {
    if game.range.is_none()
        || event.kind != Change::Damage
        || !matches!(replacement.rewrite, Rewrite::Prevent | Rewrite::Reduce(_))
    {
        return Ok(true);
    }
    // Legacy source denotes the permanent granting prevention, not the
    // source of damage. Untargeted global prevention must reach both ends.
    let origin = field
        .iter()
        .find(|o| Some(o.id) == replacement.source)
        .ok_or_else(|| unsupported("801.13b", "missingPreventionController"))?;
    local_event(
        game,
        field,
        origin.controller.unwrap_or(origin.owner),
        event,
        replacement.target.is_none(),
    )
}

pub(super) fn eligible(tx: &mut Tx, field: &[Object], event: &Adjustment) -> Result<Vec<usize>> {
    let mut indices = Vec::new();
    if event.kind == Change::Damage {
        for i in 0..tx.game.shields.len() {
            tx.spend()?;
            let shield = &tx.game.shields[i];
            if event.target == shield.target
                && (shield.source.is_none() || shield.source == event.source)
                && (tx.game.range.is_none()
                    || local_event(
                        &tx.game,
                        field,
                        shield.controller,
                        event,
                        shield.source.is_some(),
                    )?)
            {
                indices.push(i);
            }
        }
    }
    Ok(indices)
}

fn choose_share(
    tx: &mut Tx,
    actor: Seat,
    id: Id,
    event: &Adjustment,
    (mut low, mut high): (u64, u64),
) -> Result<u64> {
    // Large packets must not generate an amount-sized options array.
    while high - low > 64 {
        tx.spend()?;
        let mid = low + (high - low) / 2;
        let options = [[low, mid], [mid + 1, high]]
            .map(|range| json!({"shield":id,"source":event.source,"range":range}));
        if tx.choose(actor, "615.7", options.into())? == 0 {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    if low == high {
        return Ok(low);
    }
    let options = (low..=high)
        .map(|n| json!({"shield":id,"source":event.source,"prevent":n}))
        .collect();
    Ok(low + tx.choose(actor, "615.7", options)? as u64)
}

pub(super) fn apply(
    tx: &mut Tx,
    actor: Seat,
    index: usize,
    event: &mut Adjustment,
    later: u64,
) -> Result<()> {
    let shield = &tx.game.shields[index];
    let id = shield.id;
    let (rule, prevented, remaining) = if let Some(balance) = shield.remaining {
        let bounds = judge_shields::allocation(event.amount, balance, later);
        let share = choose_share(tx, actor, id, event, bounds)?;
        if share == 0 {
            return Ok(());
        }
        let (damage, left) = judge_shields::spend(event.amount, balance, share)
            .ok_or_else(|| illegal("615.7", "shieldAllocation"))?;
        event.amount = damage;
        ("615.7", share, left)
    } else {
        ("615.8", std::mem::take(&mut event.amount), 0)
    };
    if remaining == 0 {
        tx.game.shields.remove(index);
    } else {
        tx.game.shields[index].remaining = Some(remaining);
    }
    tx.emit(
        &[rule, "615.6", "616.1f"],
        "damagePrevented",
        json!({"shield":id,"source":event.source,"target":event.target,
            "prevented":prevented,"remaining":remaining,"damage":event.amount}),
    );
    Ok(())
}

fn allocate_target(
    tx: &mut Tx,
    field: &[Object],
    actor: Seat,
    target: &Target,
    events: &mut [Adjustment],
) -> Result<()> {
    loop {
        let mut packets = BTreeMap::<usize, Vec<usize>>::new();
        let mut protection = Vec::new();
        for (i, event) in events.iter().enumerate() {
            tx.spend()?;
            if event.amount == 0 || event.target != *target {
                continue;
            }
            for index in eligible(tx, field, event)? {
                packets.entry(index).or_default().push(i);
            }
            if protected(&tx.game, field, event)? {
                protection.push(i);
            }
        }
        let choices: Vec<_> = packets.keys().copied().collect();
        if choices.is_empty() {
            // No finite effect can compete with these mandatory protections.
            for i in protection {
                protect(tx, &mut events[i]);
            }
            return Ok(());
        }
        let options = choices
            .iter()
            .map(|&i| json!(tx.game.shields[i].id))
            .chain(
                protection
                    .iter()
                    .map(|&i| json!({"protection":events[i].source})),
            )
            .collect();
        let choice = tx.choose(actor, "616.1", options)?;
        if choice >= choices.len() {
            protect(tx, &mut events[protection[choice - choices.len()]]);
            continue;
        }
        let selected = choices[choice];
        // Saturation is exact for this comparison: no shield can exceed u64::MAX.
        let mut suffix = Vec::new();
        let mut total = 0u64;
        for &i in packets[&selected].iter().rev() {
            tx.spend()?;
            suffix.push((i, total));
            total = total.saturating_add(events[i].amount);
        }
        if suffix.len() > 1 && tx.game.shields[selected].source.is_some() {
            return Err(unsupported("615.8", "duplicateSourcePackets"));
        }
        let id = tx.game.shields[selected].id;
        for (i, later) in suffix.into_iter().rev() {
            apply(tx, actor, selected, &mut events[i], later)?;
            if tx.game.shields.get(selected).is_none_or(|s| s.id != id) {
                break;
            }
        }
    }
}

pub(super) fn allocate_batch(tx: &mut Tx, events: &mut [Adjustment]) -> Result<()> {
    // A redirect could merge originally disjoint groups. Do not let the
    // incoming packet order decide how a shared balance is consumed.
    if tx.game.replacements.iter().any(|r| {
        matches!(r.rewrite, Rewrite::Replace(Change::Damage))
            || (r.kind == Change::Damage && matches!(r.rewrite, Rewrite::Redirect(_)))
    }) {
        return Err(unsupported("616.2", "simultaneousShieldRewrite"));
    }
    if !events.iter().any(|e| e.kind == Change::Damage) {
        return Ok(());
    }
    let field = layers::evaluate(&tx.game)?;
    let mut targets = Vec::new();
    for event in events.iter() {
        tx.spend()?;
        if event.amount > 0
            && event.kind == Change::Damage
            && damageable(&tx.game, &field, &event.target)
            && !targets.contains(&event.target)
            && !eligible(tx, &field, event)?.is_empty()
        {
            targets.push(event.target.clone());
        }
    }
    if targets.is_empty() {
        return Ok(());
    }
    // When no packets compete for the same pool, use normal per-packet
    // selection. This includes a fight with protection and damage modifiers.
    if targets.iter().all(|target| {
        events
            .iter()
            .filter(|e| e.kind == Change::Damage && e.amount > 0 && e.target == *target)
            .nth(1)
            .is_none()
    }) {
        let order = tx.game.apnap();
        events.sort_by_key(|e| {
            let actor = recipient(&field, &e.target);
            order.iter().position(|&seat| Some(seat) == actor)
        });
        return Ok(());
    }
    if tx
        .game
        .replacements
        .iter()
        .any(|r| r.once || r.kind == Change::Damage)
    {
        return Err(unsupported("616.1", "simultaneousShieldReplacement"));
    }
    for actor in tx.game.apnap() {
        for target in &targets {
            if recipient(&field, target) == Some(actor) {
                allocate_target(tx, &field, actor, target, events)?;
            }
        }
    }
    Ok(())
}
