use super::*;

pub(in crate::protocol::game) fn pay_teamwork(
    tx: &mut Tx,
    actor: Seat,
    ids: &[Id],
    minimum: u64,
) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let mut seen = BTreeSet::new();
    let mut total = 0i128;
    for &id in ids {
        tx.spend()?;
        let o = field
            .iter()
            .find(|o| {
                o.id == id
                    && o.controller == Some(actor)
                    && o.front.types.contains(&Kind::Creature)
                    && !o.status.tapped
                    && seen.insert(id)
            })
            .ok_or_else(|| illegal("702.194a", "teamworkSelection"))?;
        total += i128::from(o.front.power);
        effects::set_tapped(tx, o, true)?;
    }
    if total < i128::from(minimum) {
        return Err(illegal("702.194a", "teamworkPower"));
    }
    tx.emit(
        &["702.194a"],
        "teamworkPaid",
        json!({"objects":ids,"power":total.to_string()}),
    );
    Ok(())
}

pub(in crate::protocol::game) fn power_price(
    tx: &mut Tx,
    origin: &Object,
    index: usize,
    cost: &mut Cost,
) -> Result<()> {
    if !origin
        .front
        .traits23
        .as_ref()
        .is_some_and(|p| p.power_up.contains(&index))
    {
        return Ok(());
    }
    let turn = tx.game.turn;
    let s = tx
        .game
        .object_mut(origin.id)?
        .status
        .traits23
        .get_or_insert_with(Status::default);
    if !s.used_power.insert(index) {
        return Err(illegal("702.193a", "powerUpAlreadyActivated"));
    }
    if s.entered_turn == Some(turn) {
        if let Some(mana) = &origin.front.mana_cost {
            cost.generic = cost.generic.saturating_sub(mana.generic);
            for (need, reduction) in cost.required.iter_mut().zip(mana.required) {
                (*need, cost.generic) =
                    crate::judge_traits23::discount_lane(*need, cost.generic, reduction);
            }
        }
    }
    tx.emit(
        &["702.193a", "702.193b"],
        "powerUpCost",
        json!({"object":origin.id,"cost":cost}),
    );
    Ok(())
}
