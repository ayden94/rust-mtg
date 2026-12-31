use super::*;
use Power::*;

pub(in crate::protocol::game) fn offers_flash(a: &Ability, p: &Proposal) -> bool {
    p.price23.as_ref().is_some_and(|c| {
        c.take
            .iter()
            .any(|pick| matches!(a.price23.get(pick.index), Some(Offering { .. })))
    })
}

pub(in crate::protocol::game) fn offering(cost: &mut Cost, a: &Ability) -> Result<u64> {
    let mut reduction = a.reduction;
    for paid in &a.offering23 {
        reduction = reduction.checked_add(paid.generic).ok_or_else(capacity)?;
        for (lane, amount) in cost.required.iter_mut().zip(paid.required) {
            let (left, excess) = kernel::offering(*lane, amount);
            *lane = left;
            reduction = reduction.checked_add(excess).ok_or_else(capacity)?;
        }
    }
    Ok(reduction)
}

fn alternative(power: &Power) -> Option<&Cost> {
    match power {
        Prowl { cost }
        | Overload { cost }
        | Awaken { cost, .. }
        | Surge { cost }
        | Emerge { cost, .. }
        | Spectacle { cost }
        | Cleave { cost, .. }
        | Freerunning { cost }
        | WebSlinging { cost } => Some(cost),
        _ => None,
    }
}

impl Plan {
    pub(in crate::protocol::game) fn announce(
        &mut self,
        tx: &mut Tx,
        cast: (Seat, Id, bool),
        input: (&mut Ability, &Proposal),
    ) -> Result<()> {
        let (actor, source, other_alternative) = cast;
        let (a, p) = input;
        if a.price23.is_empty() && p.price23.is_none() {
            return Ok(());
        }
        if p.mutate {
            return Err(unsupported("702.140a", "mutatingPrice"));
        }
        let mut spell = tx.game.object(source)?.clone();
        spell.front = definitions::inspect(&tx.game, source)?;
        let defaults = Choices::default();
        let c = p.price23.as_ref().unwrap_or(&defaults);
        let powers = std::mem::take(&mut a.price23);
        c.validate(&powers, p, other_alternative)?;
        for (index, power) in powers.iter().enumerate() {
            tx.spend()?;
            let pick = c.take.iter().find(|pick| pick.index == index);
            if pick.is_none() {
                match power {
                    Cleave { bracketed, .. } => {
                        self.clauses.push(bracketed.clone());
                        continue;
                    }
                    Affinity { .. }
                    | Undaunted
                    | Spree
                    | Tiered
                    | Escalate { .. }
                    | Compleated { .. }
                    | Assist
                    | Convoke
                    | Delve
                    | Improvise => (),
                    _ => continue,
                }
            }
            let times = pick.and_then(|x| x.times).unwrap_or(1);
            if let Some(cost) = alternative(power) {
                power.check_history(&tx.game, &spell)?;
                a.cost = Some(cost.clone());
            }
            // Only these costs require selecting the permanent before lock.
            // A mana ability can still tap the creature returned for Web-slinging.
            if let Some(id) = pick
                .and_then(|x| x.object)
                .filter(|_| matches!(power, Offering { .. } | Emerge { .. }))
            {
                let o = controlled(&tx.game, actor, id)?;
                payment::inspect(power, &o)?;
                match power {
                    Offering { .. } => a.offering23.push(payment::mana_cost(&o)?),
                    Emerge { .. } => {
                        a.reduction = a
                            .reduction
                            .checked_add(o.front.mana_value)
                            .ok_or_else(capacity)?
                    }
                    _ => (),
                }
            }
            match power {
                Buyback { cost } => {
                    if !instant_or_sorcery(&spell.front) {
                        return Err(Stop::InvalidState {
                            reason: "buybackPermanent",
                        });
                    }
                    a.mandatory.push(cost.clone());
                }
                Kicker { cost, .. } | Squad { cost } => {
                    for _ in 0..times {
                        tx.spend()?;
                        a.mandatory.push(cost.clone());
                    }
                }
                Affinity { .. } | Undaunted => {
                    let n = match power {
                        Affinity { quality } => layers::evaluate(&tx.game)?
                            .iter()
                            .filter(|o| o.controller == Some(actor) && layers::selects(quality, o))
                            .count(),
                        _ => tx
                            .game
                            .apnap()
                            .iter()
                            .filter(|&&s| tx.game.opponents(actor, s))
                            .count(),
                    };
                    a.reduction = a
                        .reduction
                        .checked_add(u64::try_from(n).map_err(|_| capacity())?)
                        .ok_or_else(capacity)?;
                }
                Entwine { .. } | Escalate { .. } | Spree | Tiered => {
                    modes::keyword_modes(a, p, power)?
                }
                Overload { .. } => text::overload(a)?,
                Awaken { count, .. } => self.clauses.push(text::awaken(*count)),
                Power::Gift { gift, .. } => {
                    let player = pick
                        .and_then(|x| x.player)
                        .filter(|&s| {
                            tx.game.opponents(actor, s) && range::in_range(&tx.game, actor, s)
                        })
                        .ok_or_else(|| illegal("702.174a", "giftOpponent"))?;
                    if instant_or_sorcery(&spell.front) {
                        self.gifts.push(instruction(Instruction::Give {
                            gift: *gift,
                            player,
                        }));
                    }
                }
                Compleated { symbols }
                    if !other_alternative
                        && !c
                            .take
                            .iter()
                            .any(|x| alternative(&powers[x.index]).is_some()) =>
                {
                    self.paid.life_symbols = payment::phyrexian(a, symbols, &c.life_symbols)?;
                }
                _ => (),
            }
            if instant_or_sorcery(&spell.front) {
                if let Kicker { linked, .. } | Bargain { linked } | Power::Gift { linked, .. } =
                    power
                {
                    self.clauses.push(linked.clone());
                }
            }
            tx.emit(
                &[power.rule(), "601.2b"],
                "priceAnnounced",
                json!({"source":source,"index":index,"pick":pick}),
            );
        }
        if !c.life_symbols.is_empty() && self.paid.life_symbols == 0 {
            return Err(illegal("702.150a", "unexpectedLifeSymbols"));
        }
        self.paid.picks.clone_from(&c.take);
        self.splice(tx, (&spell, actor), (a, &c.splice))?;
        Ok(())
    }
}

impl Choices {
    fn validate(&self, powers: &[Power], p: &Proposal, other_alternative: bool) -> Result<()> {
        let mut seen = BTreeSet::new();
        let mut alternatives = Vec::new();
        for pick in &self.take {
            let bad = || illegal("601.2b", "priceChoice");
            let power = powers.get(pick.index).ok_or_else(bad)?;
            if !seen.insert(pick.index)
                || pick.times == Some(0)
                || pick.times.is_some()
                    && !matches!(power, Kicker { multi: true, .. } | Squad { .. })
                || pick.object.is_some()
                    != matches!(
                        power,
                        Offering { .. } | Emerge { .. } | WebSlinging { .. } | Bargain { .. }
                    )
                || pick.player.is_some() != matches!(power, Power::Gift { .. })
                || matches!(
                    power,
                    Convoke
                        | Improvise
                        | Delve
                        | Assist
                        | Affinity { .. }
                        | Undaunted
                        | Splice { .. }
                        | Compleated { .. }
                        | Escalate { .. }
                        | Spree
                        | Tiered
                )
            {
                return Err(bad());
            }
            alternatives.push(alternative(power).is_some());
        }
        if !kernel::alternative(other_alternative, &alternatives) {
            return Err(illegal("118.9a", "multipleAlternativeCosts"));
        }
        if p.x != 0 && alternatives.contains(&true) {
            return Err(illegal("107.3b", "alternativeWithoutX"));
        }
        if self.assist.is_some() && !powers.iter().any(|s| matches!(s, Assist)) {
            return Err(illegal("702.132a", "noAssist"));
        }
        Ok(())
    }
}
