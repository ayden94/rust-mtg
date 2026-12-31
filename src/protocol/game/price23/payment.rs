use super::*;

pub(super) fn inspect(power: &Power, o: &Object) -> Result<()> {
    let types = &o.front.types;
    let legal = match power {
        Power::Offering { quality }
        | Power::Emerge {
            quality: Some(quality),
            ..
        } => layers::selects(quality, o),
        Power::Emerge { quality: None, .. } => types.contains(&Kind::Creature),
        Power::WebSlinging { .. } => o.status.tapped && types.contains(&Kind::Creature),
        Power::Bargain { .. } => {
            o.token || types.contains(&Kind::Artifact) || types.contains(&Kind::Enchantment)
        }
        _ => false,
    };
    if legal {
        Ok(())
    } else {
        Err(illegal(power.rule(), "priceQuality"))
    }
}

pub(super) fn mana_cost(o: &Object) -> Result<hidden22::ManaCost> {
    match &o.front.mana_cost {
        Some(cost) => Ok(cost.clone()),
        None if o.front.mana_value == 0 => Ok(hidden22::ManaCost::default()),
        None => Err(unsupported("702.48c", "missingOfferedManaCost")),
    }
}

pub(super) fn phyrexian(a: &mut Ability, symbols: &[u8], chosen: &[usize]) -> Result<u64> {
    let mut seen = BTreeSet::new();
    if chosen
        .iter()
        .any(|&i| i >= symbols.len() || !seen.insert(i))
    {
        return Err(illegal("601.2b", "lifeSymbol"));
    }
    let cost = a.cost.as_mut().ok_or_else(|| illegal("118.6", "noCost"))?;
    for (i, &color) in symbols.iter().enumerate() {
        if color >= 5 {
            return Err(Stop::InvalidState {
                reason: "phyrexianColor",
            });
        }
        if seen.contains(&i) {
            cost.life = cost.life.checked_add(2).ok_or_else(capacity)?;
        } else {
            let n = &mut cost.required[usize::from(color)];
            *n = n.checked_add(1).ok_or_else(capacity)?;
        }
    }
    u64::try_from(chosen.len()).map_err(|_| capacity())
}

pub(in crate::protocol::game) fn assist(
    tx: &mut Tx,
    actor: Seat,
    (cost, p): (&Cost, &Proposal),
) -> Result<bool> {
    let Some(c) = p.price23.as_ref().and_then(|c| c.assist.as_ref()) else {
        return Ok(false);
    };
    if cost.generic == 0
        || actor == c.player
        || !tx.game.live(c.player)
        || !range::in_range(&tx.game, actor, c.player)
    {
        return Err(illegal("702.132a", "assistPlayer"));
    }
    let options = vec![json!("decline"), json!(c)];
    if tx.choose(c.player, "702.132a", options)? == 0 {
        return Ok(false);
    }
    for &id in &c.mana_sources {
        tx.spend()?;
        casting::payment_mana(tx, c.player, id)?;
        tx.mana_log.retain(|&source| source != id);
    }
    Ok(true)
}

fn reduce(amount: &mut u64, n: u64) -> Result<()> {
    *amount = kernel::substitute(*amount, n).ok_or_else(|| illegal("601.2h", "unpaidSymbol"))?;
    Ok(())
}

impl Payment {
    fn apply(&self, tx: &mut Tx, actor: Seat, cost: &mut Cost) -> Result<()> {
        match *self {
            Self::Delve { object } => {
                let card = tx.game.object(object)?;
                if card.zone != Zone::Graveyard || card.owner != actor || card.token {
                    return Err(illegal("702.66a", "delveCard"));
                }
                reduce(&mut cost.generic, 1)?;
                zones::relocate(
                    tx,
                    Movement {
                        id: object,
                        zone: Zone::Exile,
                        player: actor,
                        bottom: false,
                    },
                )?;
            }
            Self::Improvise { object } | Self::Convoke { object, .. } => {
                let o = controlled(&tx.game, actor, object)?;
                let kind = if matches!(self, Self::Improvise { .. }) {
                    Kind::Artifact
                } else {
                    Kind::Creature
                };
                if o.status.tapped || !o.front.types.contains(&kind) {
                    return Err(illegal("601.2h", "tapSubstitute"));
                }
                if let Self::Convoke {
                    color: Some(color), ..
                } = *self
                {
                    if color >= 5 || !o.front.colors.contains(&color) {
                        return Err(illegal("702.51a", "convokeColor"));
                    }
                    reduce(&mut cost.required[usize::from(color)], 1)?;
                } else {
                    reduce(&mut cost.generic, 1)?;
                }
                effects::set_tapped(tx, &o, true)?;
            }
        }
        Ok(())
    }
}

pub(in crate::protocol::game) fn settle_cost(
    tx: &mut Tx,
    payer: &casting::Payer<'_>,
    (cost, p, accepted): (&Cost, &Proposal, bool),
) -> Result<(Option<Cost>, Mana)> {
    let Some(c) = &p.price23 else {
        return Ok((None, [0; 6]));
    };
    let mut rest = cost.clone();
    let mut contributed = [0; 6];
    let actor = payer.actor;
    let powers = payer
        .face
        .and_then(|face| face.spell.as_ref())
        .map_or(&[][..], |a| a.price23.as_slice());
    if let Some(help) = &c.assist {
        if accepted {
            for (pool, amount) in tx
                .game
                .player_mut(help.player)?
                .mana
                .iter_mut()
                .zip(help.payment)
            {
                reduce(pool, amount)?;
                reduce(&mut rest.generic, amount)?;
            }
            tx.spent_red(help.player)?;
            contributed = help.payment;
            tx.emit(&["702.132a"], "assisted", json!(help));
        }
    }
    for payment in &c.substitute {
        tx.spend()?;
        let power = powers
            .iter()
            .find(|power| {
                matches!(
                    (power, payment),
                    (Power::Convoke, Payment::Convoke { .. })
                        | (Power::Improvise, Payment::Improvise { .. })
                        | (Power::Delve, Payment::Delve { .. })
                )
            })
            .ok_or_else(|| illegal("601.2h", "noSubstitution"))?;
        payment.apply(tx, actor, &mut rest)?;
        tx.emit(&[power.rule(), "601.2h"], "manaSubstitute", json!(payment));
    }
    for pick in &c.take {
        let Some(id) = pick.object else {
            continue;
        };
        let power = powers
            .get(pick.index)
            .ok_or_else(|| illegal("601.2h", "missingPrice"))?;
        let o = controlled(&tx.game, actor, id)?;
        inspect(power, &o)?;
        if matches!(power, Power::WebSlinging { .. }) {
            zones::relocate(
                tx,
                Movement {
                    id,
                    zone: Zone::Hand,
                    player: o.owner,
                    bottom: false,
                },
            )?;
        } else {
            zones::sacrifice(tx, id)?;
        }
        tx.emit(
            &[power.rule(), "601.2h"],
            "paidPermanent",
            json!({"object":id}),
        );
    }
    Ok((Some(rest), contributed))
}
