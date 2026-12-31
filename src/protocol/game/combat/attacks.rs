use super::*;

pub(in crate::protocol::game) fn attack(
    tx: &mut Tx,
    actor: Seat,
    mut attacks: Vec<Attack>,
    payment: combat24::Payment,
) -> Result<()> {
    if tx.game.step != Step::DeclareAttackers || actor != tx.game.active || tx.game.combat.declared
    {
        return Err(illegal("508.1", "attackerWindow"));
    }
    let field = layers::evaluate(&tx.game)?;
    let mut seen = BTreeSet::new();
    let mut defenders = BTreeMap::new();
    for a in &attacks {
        tx.spend()?;
        if !seen.insert(a.attacker)
            || !field
                .iter()
                .any(|o| o.id == a.attacker && can_attack(o, actor, &field))
        {
            return Err(illegal("508.1a", "ineligibleAttacker"));
        }
        let Some(seat) = defender(&field, &a.defender)?.filter(|&s| tx.game.opponents(actor, s))
        else {
            return Err(illegal("508.1b", "illegalDefender"));
        };
        if !range::in_range(&tx.game, actor, seat) {
            return Err(illegal("801.3", "defenderOutOfRange"));
        }
        if matches!(a.defender, Target::Object(_)) {
            if let Some(battle) = field.iter().find(|o| {
                a.defender == Target::Object(o.id) && o.front.types.contains(&Kind::Battle)
            }) {
                if !defenders::eligible(&tx.game, battle, seat) {
                    return Err(illegal("310.9b", "illegalProtector"));
                }
            }
            defenders.insert(a.attacker, seat);
        }
    }
    let opponents: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|&s| tx.game.opponents(actor, s) && range::in_range(&tx.game, actor, s))
        .collect();
    let mut player_tax = BTreeMap::<Seat, u64>::new();
    let mut permanent_target = false;
    for permanent in &field {
        if let Some(seat) = permanent.controller {
            let amount = player_tax.entry(seat).or_default();
            *amount = amount
                .checked_add(u64::from(
                    combat24::conditions(permanent).tax_attacking_controller,
                ))
                .ok_or_else(capacity)?;
        }
        if permanent.front.types.contains(&Kind::Battle) {
            permanent_target |= permanent.status.protector.is_some_and(|s| {
                opponents.contains(&s) && defenders::eligible(&tx.game, permanent, s)
            });
        } else if permanent.front.types.contains(&Kind::Planeswalker) {
            permanent_target |= permanent.controller.is_some_and(|s| opponents.contains(&s));
        }
    }
    let mut limit = usize::MAX;
    let mut alone = BTreeSet::new();
    for &rule in &tx.game.combat_rules {
        match rule {
            Restriction::AttackerLimit { player, maximum } if actor == player => {
                limit = limit.min(usize::from(maximum));
            }
            Restriction::CantAttackAlone { attacker } => {
                alone.insert(attacker);
            }
            _ => {}
        }
    }
    if !legal_group(seen.len(), limit, !seen.is_disjoint(&alone)) {
        return Err(illegal("508.1c", "attackGroup"));
    }
    let (mut eligible, mut required, mut solo_required, mut satisfied) = (0usize, 0, 0, 0);
    let mut weights = Vec::new();
    let mut chosen_score = 0;
    let weighted = field
        .iter()
        .any(|o| !o.status.goaded_by.is_empty() || o.status.active23.encore.is_some());
    let mut tax = combat24::Price::default();
    for o in &field {
        tx.spend()?;
        let price = combat24::conditions(o);
        let chosen = attacks.iter().find(|a| a.attacker == o.id);
        let chosen_player = chosen.and_then(|a| match a.defender {
            Target::Player(s) => Some(s),
            Target::Object(_) => None,
        });
        if chosen.is_some() {
            tax.add(price.attack_tax, price.attack_life)?;
            if let Some(amount) = chosen_player.and_then(|s| player_tax.get(&s)) {
                tax.mana = tax.mana.checked_add(*amount).ok_or_else(capacity)?;
            }
        }
        let mut targets = opponents
            .iter()
            .copied()
            .filter(|s| Some(*s) == chosen_player || player_tax.get(s).copied().unwrap_or(0) == 0);
        if (permanent_target || targets.clone().next().is_some())
            && ((price.attack_tax == 0 && price.attack_life == 0) || seen.contains(&o.id))
            && can_attack(o, actor, &field)
        {
            eligible += 1;
            if weighted {
                let score = |player: Option<Seat>| {
                    u128::from(has(o, Keyword::MustAttack))
                        + u128::from(player.is_some() && player == o.status.active23.encore)
                        + crate::judge_status22::goad_score(
                            o.status.goaded_by.len(),
                            player.is_some(),
                            player.is_some_and(|p| o.status.goaded_by.contains(&p)),
                        )
                };
                weights.push((
                    targets
                        .by_ref()
                        .map(|p| score(Some(p)))
                        .chain(permanent_target.then(|| score(None)))
                        .max()
                        .unwrap_or(0),
                    o.id,
                ));
                if chosen.is_some() {
                    chosen_score += score(chosen_player);
                }
            }
            if has(o, Keyword::MustAttack) {
                required += 1;
                solo_required += usize::from(!alone.contains(&o.id));
                satisfied += usize::from(seen.contains(&o.id));
            }
        }
    }
    if weighted {
        let slots = eligible.min(limit);
        if slots == 1 {
            weights.retain(|(_, id)| !alone.contains(id));
        }
        weights.sort_unstable_by(|a, b| b.cmp(a));
        if chosen_score < weights.iter().take(slots).map(|(w, _)| *w).sum() {
            return Err(illegal("508.1d", "goadRequirement"));
        }
    } else if satisfied < required_attacks(eligible.min(limit), required, solo_required) {
        return Err(illegal("508.1d", "attackRequirement"));
    }
    let mut tapped = Vec::new();
    for o in &field {
        if seen.contains(&o.id) && !has(o, Keyword::Vigilance) {
            effects::permanents::change_orientation(tx, o, true)?;
            tapped.push(Occurrence {
                event: Signal::BecomesTapped,
                actor,
                object: Some(o.id),
                related: Some(o.id),
            });
        }
    }
    if !tapped.is_empty() {
        settle::observe_batch(tx, &layers::evaluate(&tx.game)?, &tapped)?;
    }
    battle23::prepare(tx, &attacks, &field)?;
    for attack in attacks.iter().filter(|a| a.exert) {
        if !field
            .iter()
            .any(|o| o.id == attack.attacker && has(o, Keyword::ExertOnAttack))
        {
            return Err(illegal("508.1g", "noExertOption"));
        }
        resource22::exert(tx, actor, attack.attacker)?;
        tx.emit(
            &["508.1g", "508.1j", "701.43d"],
            "attackExertCost",
            json!({"attacker":attack.attacker}),
        );
        settle::observe(
            tx,
            &field,
            Occurrence {
                event: Signal::ExertedAttacker,
                actor,
                object: Some(attack.attacker),
                related: Some(attack.attacker),
            },
        )?;
    }
    payment.pay(tx, actor, tax)?;
    let post = layers::evaluate(&tx.game)?;
    attacks.retain(|a| {
        post.iter()
            .any(|o| o.id == a.attacker && o.controller == Some(actor) && creature(o))
    });
    seen.retain(|id| attacks.iter().any(|a| a.attacker == *id));
    defenders.retain(|id, _| seen.contains(id));
    tx.emit(
        &["508.1f", "508.1k"],
        "attackersDeclared",
        json!({"attacks":attacks}),
    );
    tx.game.combat = Combat {
        declared: true,
        had_attackers: !attacks.is_empty(),
        attacks,
        defenders,
        ..Combat::default()
    };
    for before in &field {
        if (before.front.types.contains(&Kind::Battle)
            || before.front.types.contains(&Kind::Planeswalker))
            && post
                .iter()
                .find(|o| o.id == before.id)
                .is_none_or(|after| defenders::changed(before, after))
        {
            defenders::remove_defender(&mut tx.game.combat, before)?;
        }
    }
    battle23::attack(tx, &post)?;
    let mut declared = Vec::with_capacity(seen.len());
    for index in 0..tx.game.combat.attacks.len() {
        let id = tx.game.combat.attacks[index].attacker;
        tx.spend()?;
        let Some(o) = post
            .iter()
            .find(|o| o.id == id && o.controller == Some(actor) && creature(o))
        else {
            return Err(unsupported("508.1k", "attackerChangedDuringDeclaration"));
        };
        variant22::attack(tx, actor, o);
        declared.push(Occurrence {
            event: Signal::Attacks,
            actor,
            object: Some(id),
            related: Some(id),
        });
    }
    settle::observe_batch(tx, &post, &declared)
}
