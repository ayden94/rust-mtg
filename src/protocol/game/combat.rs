use super::*;
use crate::judge_defenders::{legal_group, required_attacks};
use defenders::Restriction;
use std::collections::{BTreeMap, BTreeSet};

mod damage;
mod requirements;
pub(super) use damage::assign;

fn has(o: &Object, k: Keyword) -> bool {
    o.front.keywords.contains(&k)
}

fn creature(o: &Object) -> bool {
    o.front.types.contains(&Kind::Creature) && !o.front.types.contains(&Kind::Battle)
}

fn can_attack(o: &Object, actor: Seat) -> bool {
    creature(o)
        && o.controller == Some(actor)
        && !o.status.tapped
        && o.status.detained_by.is_empty()
        && (!o.status.sick || has(o, Keyword::Haste))
        && !has(o, Keyword::CantAttack)
        && !has(o, Keyword::Defender)
}

pub(super) fn defender(field: &[Object], target: &Target) -> Result<Option<Seat>> {
    match *target {
        Target::Player(seat) => Ok(Some(seat)),
        Target::Object(id) => match field.iter().find(|o| o.id == id) {
            Some(o) if o.front.types.contains(&Kind::Battle) => Ok(o.status.protector),
            Some(o) if o.front.types.contains(&Kind::Planeswalker) => Ok(o.controller),
            _ => Ok(None),
        },
    }
}

pub(super) fn attack(tx: &mut Tx, actor: Seat, attacks: Vec<Attack>) -> Result<()> {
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
                .any(|o| o.id == a.attacker && can_attack(o, actor))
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
    for o in &field {
        tx.spend()?;
        if !opponents.is_empty() && can_attack(o, actor) {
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
                    opponents.iter().map(|p| score(Some(*p))).max().unwrap_or(0),
                    o.id,
                ));
                if let Some(a) = attacks.iter().find(|a| a.attacker == o.id) {
                    chosen_score += score(match a.defender {
                        Target::Player(p) => Some(p),
                        Target::Object(_) => None,
                    });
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
    let post = layers::evaluate(&tx.game)?;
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

fn can_block(o: &Object, actor: Seat) -> bool {
    o.controller == Some(actor)
        && creature(o)
        && !o.status.tapped
        && o.status.detained_by.is_empty()
        && !has(o, Keyword::CantBlock)
        && !counter23::forbids_block(o)
        && !o
            .front
            .battle23
            .iter()
            .any(|k| matches!(k, battle23::Trait::Decayed))
}

fn can_intercept(b: &Object, a: &Object) -> bool {
    !has(a, Keyword::Unblockable)
        && (!has(a, Keyword::Flying) || has(b, Keyword::Flying) || has(b, Keyword::Reach))
}

fn allowed_pair(b: &Object, a: &Object, game: &Game) -> bool {
    battle23::intercept(&b.front, &a.front)
        && attachments::can_block(&a.front, &b.front)
        && (variant22::ring(game, a).is_none() || b.front.power <= a.front.power)
        && !game.combat_rules.iter().any(|rule| {
            matches!(*rule, Restriction::CantBlockAttacker { blocker, attacker }
                if b.id == blocker && a.id == attacker)
        })
}

pub(super) fn block(tx: &mut Tx, actor: Seat, blocks: Vec<Block>) -> Result<()> {
    if tx.game.step != Step::DeclareBlockers || tx.game.combat.declared {
        return Err(illegal("509.1", "blockerWindow"));
    }
    let field = layers::evaluate(&tx.game)?;
    let mut seats = BTreeSet::new();
    let mut attackers = BTreeMap::new();
    for a in tx.game.combat.attacks.clone() {
        tx.spend()?;
        let Some(o) = field
            .iter()
            .find(|o| o.id == a.attacker && creature(o) && o.controller == Some(tx.game.active))
        else {
            continue;
        };
        let seat = tx
            .game
            .combat
            .defenders
            .get(&a.attacker)
            .copied()
            .or(defender(&field, &a.defender)?)
            .ok_or_else(|| unsupported("506.4c", "formerDefendingPlayer"))?;
        if tx.game.opponents(tx.game.active, seat) {
            seats.insert(seat);
            if actor == seat && !battle23::walks(tx, o, (seat, &field))? {
                battle23::restrictions(tx, o, true);
                attackers.insert(o.id, o);
            }
        }
    }
    let order: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|s| seats.contains(s) && !tx.game.combat.block_seats.contains(s))
        .collect();
    if order.first().copied().unwrap_or(tx.game.active) != actor {
        return Err(illegal("802.4", "defenderOrder"));
    }
    for o in field
        .iter()
        .filter(|o| o.controller == Some(actor) && creature(o))
    {
        battle23::restrictions(tx, o, false);
    }
    let blockers: BTreeMap<_, _> = field
        .iter()
        .filter(|o| can_block(o, actor))
        .map(|o| (o.id, o))
        .collect();
    let mut used = BTreeSet::new();
    let mut counts = BTreeMap::<Id, usize>::new();
    for b in &blocks {
        tx.spend()?;
        if !used.insert(b.blocker)
            || !blockers
                .get(&b.blocker)
                .zip(attackers.get(&b.attacker))
                .is_some_and(|(blocker, attacker)| {
                    can_intercept(blocker, attacker) && allowed_pair(blocker, attacker, &tx.game)
                })
        {
            return Err(illegal("509.1b", "ineligibleBlock"));
        }
        *counts.entry(b.attacker).or_default() += 1;
    }
    let mut required = BTreeSet::new();
    let mut general = !tx.game.combat.battle23.is_empty()
        || tx
            .game
            .combat_rules
            .iter()
            .any(|r| matches!(r, Restriction::MustBlockAttacker { .. }));
    for a in attackers.values() {
        tx.spend()?;
        let menace = has(a, Keyword::Menace);
        if !legal_group(counts.get(&a.id).copied().unwrap_or(0), usize::MAX, menace) {
            return Err(illegal("702.111b", "menace"));
        }
        let mut possible = Vec::new();
        for b in blockers.values() {
            tx.spend()?;
            if can_intercept(b, a) {
                if allowed_pair(b, a, &tx.game) {
                    possible.push(*b);
                } else {
                    general = true;
                }
            }
        }
        // Ground and flying attackers have nested eligibility sets. Every
        // feasible must-block creature can therefore block together on the
        // feasible attacker with the largest set, including a menace pair.
        if !menace || possible.len() >= 2 {
            required.extend(
                possible
                    .iter()
                    .filter(|b| has(b, Keyword::MustBlock))
                    .map(|b| b.id),
            );
        }
    }
    if general {
        requirements::check(tx, &attackers, &blockers, &blocks)?;
    } else if !required.is_subset(&used) {
        return Err(illegal("509.1c", "blockRequirement"));
    }
    tx.emit(
        &["509.1g", "509.1h", "802.4"],
        "blockersDeclared",
        json!({"actor":actor,"blocks":blocks}),
    );
    let blocks = battle23::expand(tx, blocks)?;
    let blocked: BTreeSet<_> = blocks.iter().map(|b| b.attacker).collect();
    tx.game.combat.blocked.extend(blocked);
    for b in &blocks {
        if let Some(o) = attackers.get(&b.attacker) {
            variant22::blocked(tx, o, b.blocker);
        }
    }
    tx.game.combat.blocks.extend(blocks);
    tx.game.combat.block_seats.push(actor);
    tx.game.combat.declared = order.len() <= 1;
    if tx.game.combat.declared {
        battle23::blocks(tx, &field)?;
    }
    Ok(())
}
