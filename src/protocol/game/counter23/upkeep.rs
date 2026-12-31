use super::*;

fn total(unit: &Cost, count: u64) -> Result<Cost> {
    if unit.tap || unit.sacrifice || unit.discard != 0 || !unit.special.is_empty() {
        return Err(unsupported("118.12", "upkeepNonManaSelection"));
    }
    let scale = |amount| kernel::scale(amount, count).ok_or_else(capacity);
    let mut cost = Cost {
        generic: scale(unit.generic)?,
        life: scale(unit.life)?,
        ..Cost::default()
    };
    for (out, amount) in cost.required.iter_mut().zip(unit.required) {
        *out = scale(amount)?;
    }
    Ok(cost)
}

// Pay from the current pool. Players may activate sources while the
// triggered ability is on the stack, before passing to resolve it.
pub(super) fn pay(tx: &mut Tx, f: &Frame, unit: &Cost, cumulative: bool) -> Result<bool> {
    let count = if cumulative {
        mechanics::change(tx, f, Target::Object(f.source), Change::Age, 1)?;
        tx.game.object(f.source)?.status.counter23.age
    } else {
        1
    };
    let cost = total(unit, count)?;
    let player = tx.game.player(f.controller)?;
    let mut spare = player.mana;
    if cost.life != 0
        && (tx.game.pool_has(f.controller, |p| p.cant_lose_life)?
            || !crate::judge_casting::affordable(player.life, cost.life))
    {
        return Ok(false);
    }
    for (lane, required) in spare.iter_mut().zip(cost.required) {
        let Some(left) = lane.checked_sub(required) else {
            return Ok(false);
        };
        *lane = left;
    }
    let rule = if cumulative { "702.24a" } else { "702.30a" };
    if spare.iter().copied().fold(0u64, u64::saturating_add) < cost.generic
        || !yes(tx, f.controller, rule)?
    {
        return Ok(false);
    }
    let mut proposal = Proposal {
        payment: cost.required,
        ..Proposal::default()
    };
    let mut remaining = cost.generic;
    while remaining > 0 {
        tx.spend()?;
        let lanes: Vec<_> = (0..6).filter(|&i| spare[i] != 0).collect();
        let index = tx.choose(
            f.controller,
            rule,
            lanes.iter().map(|i| json!({"lane":i})).collect(),
        )?;
        let i = lanes[index];
        let paid = if lanes.len() == 1 { remaining } else { 1 };
        spare[i] -= paid;
        proposal.payment[i] += paid;
        remaining -= paid;
    }
    casting::pay(tx, f.into(), &cost, &proposal)?;
    Ok(true)
}
