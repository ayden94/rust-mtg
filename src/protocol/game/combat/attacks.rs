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
                .any(|o| o.id == a.attacker && can_attack(o, &tx.game, &field))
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
        if !seats26::adjacent(&tx.game, actor, seat) {
            return Err(illegal(
                if seats26::emperor(&tx.game) {
                    "809.3c"
                } else {
                    "803.1a"
                },
                "attackDirection",
            ));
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
        .filter(|&s| seats26::adjacent(&tx.game, actor, s))
        .collect();
    let mut permanent_target = false;
    for permanent in &field {
        if permanent.front.types.contains(&Kind::Battle) {
            permanent_target |= permanent.status.protector.is_some_and(|s| {
                opponents.contains(&s) && defenders::eligible(&tx.game, permanent, s)
            });
        } else if permanent.front.types.contains(&Kind::Planeswalker) {
            permanent_target |= permanent.controller.is_some_and(|s| opponents.contains(&s));
        }
    }
    let mut limits = vec![usize::MAX; tx.game.players.len()];
    let mut alone = BTreeSet::new();
    for &rule in &tx.game.combat_rules {
        match rule {
            Restriction::AttackerLimit { player, maximum } => {
                let limit = &mut limits[usize::from(player)];
                *limit = (*limit).min(usize::from(maximum));
            }
            Restriction::CantAttackAlone { attacker } => {
                alone.insert(attacker);
            }
            _ => {}
        }
    }
    for player in tx.game.active_members() {
        let selected = field
            .iter()
            .filter(|o| o.controller == Some(player) && seen.contains(&o.id))
            .count();
        if selected > limits[usize::from(player)] {
            return Err(illegal("508.1c", "attackGroup"));
        }
    }
    if !legal_group(seen.len(), usize::MAX, !seen.is_disjoint(&alone)) {
        return Err(illegal("508.1c", "attackGroup"));
    }
    let (mut eligible, mut required, mut solo_required, mut satisfied) = (0usize, 0, 0, 0);
    let mut weights = BTreeMap::<Seat, Vec<(u128, Id)>>::new();
    let mut chosen_score = 0;
    let weighted_requirement = field
        .iter()
        .any(|o| !o.status.goaded_by.is_empty() || o.status.active23.encore.is_some());
    let weighted = weighted_requirement || tx.game.teams26.is_some();
    for o in &field {
        tx.spend()?;
        if !can_attack(o, &tx.game, &field) {
            continue;
        }
        let costs = combat24::candidate_costs(&tx.game, o, &field)?;
        let chosen = attacks.iter().find(|a| a.attacker == o.id);
        let chosen_player = chosen.and_then(|a| match a.defender {
            Target::Player(s) => Some(s),
            Target::Object(_) => None,
        });
        let mut targets = opponents
            .iter()
            .copied()
            .filter(|s| Some(*s) == chosen_player || !costs.taxed_players.contains(s));
        if (permanent_target || targets.clone().next().is_some())
            && (!costs.requires_payment || chosen.is_some())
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
                let controller = o.controller.ok_or(Stop::InvalidState {
                    reason: "attackerController",
                })?;
                weights.entry(controller).or_default().push((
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
        let slots: usize = weights
            .iter()
            .map(|(&s, row)| row.len().min(limits[usize::from(s)]))
            .sum();
        let mut maximum = 0u128;
        for (player, mut row) in weights {
            if slots == 1 {
                row.retain(|(_, id)| !alone.contains(id));
            }
            row.sort_unstable_by(|a, b| b.cmp(a));
            maximum += row
                .iter()
                .take(limits[usize::from(player)])
                .map(|(w, _)| *w)
                .sum::<u128>();
        }
        if chosen_score < maximum {
            return Err(illegal(
                "508.1d",
                if weighted_requirement {
                    "goadRequirement"
                } else {
                    "attackRequirement"
                },
            ));
        }
    } else if satisfied
        < required_attacks(
            eligible.min(limits[usize::from(actor)]),
            required,
            solo_required,
        )
    {
        return Err(illegal("508.1d", "attackRequirement"));
    }
    battle23::form_bands(tx, &attacks, &field)?;
    let mut tapped = Vec::new();
    for o in &field {
        if seen.contains(&o.id) && !has(o, Keyword::Vigilance) {
            effects::permanents::change_orientation(tx, o, true)?;
            tapped.push(Occurrence {
                event: Signal::BecomesTapped,
                actor: o.controller.unwrap_or(o.owner),
                object: Some(o.id),
                related: Some(o.id),
            });
        }
    }
    // 508.1g–h use the battlefield after the declaration taps, before
    // paying any optional cost or activating a mana ability.
    let cost_field = layers::evaluate(&tx.game)?;
    if !tapped.is_empty() {
        settle::observe_batch(tx, &cost_field, &tapped)?;
    }
    let mut taxes = BTreeMap::<Seat, combat24::Price>::new();
    for attack in &attacks {
        let payer = field
            .iter()
            .find(|o| o.id == attack.attacker)
            .and_then(|o| o.controller)
            .ok_or(Stop::InvalidState {
                reason: "attackerController",
            })?;
        taxes
            .entry(payer)
            .or_default()
            .add_attack(&cost_field, attack)?;
    }
    battle23::enlist(tx, &attacks, &cost_field)?;
    for attack in attacks.iter().filter(|a| a.exert) {
        if !cost_field
            .iter()
            .any(|o| o.id == attack.attacker && has(o, Keyword::ExertOnAttack))
        {
            return Err(illegal("508.1g", "noExertOption"));
        }
        let actor = field
            .iter()
            .find(|o| o.id == attack.attacker)
            .and_then(|o| o.controller)
            .ok_or(Stop::InvalidState {
                reason: "attackerController",
            })?;
        resource22::exert(tx, actor, attack.attacker)?;
        tx.emit(
            &["508.1g", "508.1j", "701.43d"],
            "attackExertCost",
            json!({"attacker":attack.attacker}),
        );
        settle::observe(
            tx,
            &cost_field,
            Occurrence {
                event: Signal::ExertedAttacker,
                actor,
                object: Some(attack.attacker),
                related: Some(attack.attacker),
            },
        )?;
    }
    payment.pay(tx, actor, taxes)?;
    let post = layers::evaluate(&tx.game)?;
    attacks.retain(|a| {
        post.iter().any(|o| {
            o.id == a.attacker
                && o.controller.is_some_and(|s| tx.game.active_player(s))
                && creature(o)
        })
    });
    seen.retain(|id| attacks.iter().any(|a| a.attacker == *id));
    defenders.retain(|id, _| seen.contains(id));
    if tx.game.teams26.is_some() {
        tx.emit(
            &["805.10a", "805.10b"],
            "jointAttack",
            json!({"primary":actor,"members":tx.game.active_members()}),
        );
    }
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
        let Some(o) = post.iter().find(|o| {
            o.id == id && o.controller.is_some_and(|s| tx.game.active_player(s)) && creature(o)
        }) else {
            return Err(unsupported("508.1k", "attackerChangedDuringDeclaration"));
        };
        let actor = o.controller.unwrap_or(o.owner);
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
