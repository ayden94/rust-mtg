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

fn can_attack(o: &Object, game: &Game, field: &[Object]) -> bool {
    creature(o)
        && o.controller.is_some_and(|s| game.active_player(s))
        && !o.status.tapped
        && o.status.detained_by.is_empty()
        && (!o.status.sick || has(o, Keyword::Haste))
        && !has(o, Keyword::CantAttack)
        && !has(o, Keyword::Defender)
        && combat24::conditions(o)
            .attack_requires_control
            .is_none_or(|kind| {
                field
                    .iter()
                    .any(|p| p.controller == o.controller && p.front.types.contains(&kind))
            })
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

mod attacks;
pub(super) use attacks::attack;

fn can_block(o: &Object, actor: Seat, game: &Game) -> bool {
    o.controller.is_some_and(|s| game.same_side(s, actor))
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

pub(super) fn block(
    tx: &mut Tx,
    actor: Seat,
    mut blocks: Vec<Block>,
    payment: combat24::Payment,
) -> Result<()> {
    if tx.game.step != Step::DeclareBlockers || tx.game.combat.declared {
        return Err(illegal("509.1", "blockerWindow"));
    }
    let field = layers::evaluate(&tx.game)?;
    let mut seats = BTreeSet::new();
    let mut attackers = BTreeMap::new();
    for a in tx.game.combat.attacks.clone() {
        tx.spend()?;
        let Some(o) = field.iter().find(|o| {
            o.id == a.attacker
                && creature(o)
                && o.controller.is_some_and(|s| tx.game.active_player(s))
        }) else {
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
        let defender = seat;
        let seat = tx.game.representative(defender);
        if tx.game.opponents(tx.game.active, seat) {
            seats.insert(seat);
            if actor == seat && !battle23::walks(tx, o, (defender, &field))? {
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
    let expected = match order.first() {
        Some(&seat) => seat,
        None if tx.game.teams26.is_some() => tx.game.next_priority(tx.game.active)?,
        None => tx.game.active,
    };
    if expected != actor {
        return Err(illegal("802.4", "defenderOrder"));
    }
    for o in &field {
        if o.controller.is_some_and(|s| tx.game.same_side(s, actor)) && creature(o) {
            battle23::restrictions(tx, o, false);
        }
    }
    let elected: BTreeSet<_> = blocks.iter().map(|b| b.blocker).collect();
    let blockers: BTreeMap<_, _> = field
        .iter()
        .filter(|o| {
            let c = combat24::conditions(o);
            can_block(o, actor, &tx.game)
                && ((c.block_tax == 0 && c.block_life == 0) || elected.contains(&o.id))
        })
        .map(|o| (o.id, o))
        .collect();
    let mut edges = BTreeSet::new();
    let mut degrees = BTreeMap::<Id, usize>::new();
    let mut counts = BTreeMap::<Id, usize>::new();
    for b in &blocks {
        tx.spend()?;
        let degree = degrees.entry(b.blocker).or_default();
        *degree += 1;
        if !edges.insert((b.blocker, b.attacker))
            || !blockers
                .get(&b.blocker)
                .zip(attackers.get(&b.attacker))
                .is_some_and(|(blocker, attacker)| {
                    crate::judge_combat24::within_capacity(
                        *degree,
                        combat24::conditions(blocker).additional_blocks,
                    ) && can_intercept(blocker, attacker)
                        && allowed_pair(blocker, attacker, &tx.game)
                })
        {
            return Err(illegal("509.1b", "ineligibleBlock"));
        }
        *counts.entry(b.attacker).or_default() += 1;
    }
    let mut feasible = BTreeMap::new();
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
        if combat24::conditions(a)
            .maximum_blockers
            .is_some_and(|limit| counts.get(&a.id).copied().unwrap_or(0) > usize::from(limit))
        {
            return Err(illegal("509.1b", "blockerLimit"));
        }
        if !legal_group(counts.get(&a.id).copied().unwrap_or(0), usize::MAX, menace) {
            return Err(illegal("702.111b", "menace"));
        }
        let minimum = if menace { 2 } else { 1 };
        if combat24::conditions(a)
            .maximum_blockers
            .is_some_and(|cap| usize::from(cap) < minimum)
        {
            continue;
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
        if possible.len() >= minimum {
            feasible.insert(a.id, *a);
            required.extend(
                possible
                    .iter()
                    .filter(|b| has(b, Keyword::MustBlock))
                    .map(|b| b.id),
            );
        }
    }
    if feasible
        .values()
        .any(|a| combat24::conditions(a).maximum_blockers.is_some())
        || blockers
            .values()
            .any(|b| combat24::conditions(b).additional_blocks != 0)
    {
        requirements::multiple(tx, &feasible, &blockers, &edges)?;
    } else if general {
        requirements::check(tx, &feasible, &blockers, &blocks)?;
    } else if !required.is_subset(&elected) {
        return Err(illegal("509.1c", "blockRequirement"));
    }
    let mut taxes = BTreeMap::<Seat, combat24::Price>::new();
    for id in &elected {
        let blocker = blockers[id];
        let tax = taxes
            .entry(blocker.controller.unwrap_or(blocker.owner))
            .or_default();
        let c = combat24::conditions(blocker);
        tax.add(c.block_tax, c.block_life)?;
    }
    payment.pay(tx, actor, taxes)?;
    let post = layers::evaluate(&tx.game)?;
    blocks.retain(|b| {
        post.iter().any(|o| {
            o.id == b.blocker
                && o.controller.is_some_and(|s| tx.game.same_side(s, actor))
                && creature(o)
        }) && tx
            .game
            .combat
            .attacks
            .iter()
            .any(|a| a.attacker == b.attacker)
    });
    if tx.game.teams26.is_some() {
        tx.emit(&["805.10d"], "jointBlock", json!({"primary":actor}));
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
        battle23::blocks(tx, &post)?;
    }
    Ok(())
}
