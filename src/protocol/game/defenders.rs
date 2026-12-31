use super::*;
use crate::judge_link21;
use serde::Serialize;

pub(super) fn siege(object: &Object) -> bool {
    object
        .front
        .subtypes
        .iter()
        .any(|s| s.eq_ignore_ascii_case("Siege"))
}

pub(super) fn eligible(game: &Game, battle: &Object, player: Seat) -> bool {
    let controller = battle.controller.unwrap_or(battle.owner);
    judge_link21::eligible(
        siege(battle),
        game.live(player),
        controller == player,
        game.opponents(controller, player),
    )
}

fn choose(tx: &mut Tx, battle: &Object, rule: &'static str) -> Result<bool> {
    let actor = battle.controller.unwrap_or(battle.owner);
    let options: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|&p| eligible(&tx.game, battle, p) && range::in_range(&tx.game, actor, p))
        .collect();
    if options.is_empty() {
        return Ok(false);
    }
    let index = tx.choose(actor, rule, options.iter().map(|p| json!(p)).collect())?;
    let player = options[index];
    tx.game.object_mut(battle.id)?.status.protector = Some(player);
    tx.emit(
        &[rule, "310.9f"],
        "protectorChosen",
        json!({"object":battle.id,"player":player}),
    );
    Ok(true)
}

pub(super) fn enter(tx: &mut Tx, battle: &Object) -> Result<()> {
    if battle.front.types.contains(&Kind::Battle) {
        choose(tx, battle, if siege(battle) { "310.12a" } else { "310.9a" })?;
    }
    Ok(())
}

pub(super) fn needs_protector(game: &Game, o: &Object) -> bool {
    if !o.front.types.contains(&Kind::Battle) {
        return false;
    }
    if let Some(player) = o.status.protector.filter(|&s| game.live(s)) {
        // 704.5y is immediate. Only a missing protector waits for combat.
        return !eligible(game, o, player);
    }
    !game.combat.attacks.iter().any(|a| {
        a.defender == Target::Object(o.id) && !game.combat.attacking_nothing.contains(&a.attacker)
    })
}

pub(super) fn repair(tx: &mut Tx, battle: &Object) -> Result<Option<&'static str>> {
    let rule = if battle.status.protector.is_some_and(|s| tx.game.live(s)) {
        "704.5y"
    } else {
        "704.5x"
    };
    if !choose(tx, battle, rule)? {
        return Ok(Some(rule));
    }
    remove_defender(&mut tx.game.combat, battle)?;
    Ok(None)
}

// The defending player still gets to block after the battle leaves combat.
pub(super) fn remove_defender(combat: &mut Combat, battle: &Object) -> Result<()> {
    for attack in &combat.attacks {
        if attack.defender == Target::Object(battle.id)
            && !combat.attacking_nothing.contains(&attack.attacker)
        {
            let defending = if battle.front.types.contains(&Kind::Battle) {
                battle.status.protector
            } else {
                battle.controller
            };
            if battle.front.types.contains(&Kind::Planeswalker) {
                combat.combat24_former_walkers.insert(battle.id);
            }
            if let Some(seat) = defending {
                combat.defenders.entry(attack.attacker).or_insert(seat);
            }
            if !combat.defenders.contains_key(&attack.attacker) {
                return Err(unsupported("506.4c", "formerDefendingPlayer"));
            }
            combat.attacking_nothing.insert(attack.attacker);
        }
    }
    Ok(())
}

pub(super) fn changed(before: &Object, after: &Object) -> bool {
    before.controller != after.controller
        || (before.front.types.contains(&Kind::Battle)
            && after.front.types.contains(&Kind::Battle)
            && before.status.protector != after.status.protector)
        || lost_defending_type(before, after)
}

pub(super) fn lost_defending_type(before: &Object, after: &Object) -> bool {
    let was_battle = before.front.types.contains(&Kind::Battle);
    let battle = after.front.types.contains(&Kind::Battle);
    let walker = after.front.types.contains(&Kind::Planeswalker);
    (was_battle
        && !battle
        && !(before.front.types.contains(&Kind::Planeswalker)
            && walker
            && after.controller == before.status.protector))
        || (!was_battle && before.front.types.contains(&Kind::Planeswalker) && !walker)
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Restriction {
    AttackerLimit { player: Seat, maximum: u16 },
    CantAttackAlone { attacker: Id },
    CantBlockAttacker { blocker: Id, attacker: Id },
    MustBlockAttacker { blocker: Id, attacker: Id },
}

pub(super) fn validate(game: &Game) -> Result<()> {
    if game.combat_rules.len() > 128
        || game.combat.defenders.len() > 4096
        || game.combat.attacking_nothing.len() > 4096
    {
        return Err(capacity());
    }
    let id = |n: Id| {
        if n == 0 || n >= game.next_id {
            Err(Stop::InvalidState {
                reason: "combatIdentity",
            })
        } else {
            Ok(())
        }
    };
    for (&attacker, &seat) in &game.combat.defenders {
        id(attacker)?;
        game.player(seat)?;
    }
    for &walker in &game.combat.combat24_former_walkers {
        id(walker)?;
        if game.combat.attacks.iter().any(|a| {
            a.defender == Target::Object(walker)
                && !game.combat.attacking_nothing.contains(&a.attacker)
        }) {
            return Err(Stop::InvalidState {
                reason: "combatWalkerHistory",
            });
        }
    }
    for attacker in &game.combat.attacking_nothing {
        if !game.combat.defenders.contains_key(attacker) {
            return Err(Stop::InvalidState {
                reason: "combatDefender",
            });
        }
    }
    if !game.combat.attacks.is_empty() && game.objects.iter().any(|o| o.status.protector.is_some())
    {
        let field = layers::evaluate(game)?;
        for attack in &game.combat.attacks {
            let Target::Object(id) = attack.defender else {
                continue;
            };
            let old = game.combat.defenders.get(&attack.attacker);
            if !game.combat.attacking_nothing.contains(&attack.attacker)
                && field.iter().any(|o| {
                    o.id == id
                        && o.front.types.contains(&Kind::Battle)
                        && o.status.protector.zip(old).is_some_and(|(p, &s)| s != p)
                })
            {
                return Err(Stop::InvalidState {
                    reason: "combatDefender",
                });
            }
        }
    }
    if !game.combat.defenders.is_empty()
        && game.combat.attacks.iter().any(|a| {
            matches!(a.defender, Target::Player(seat)
                if game.combat.defenders.get(&a.attacker).is_some_and(|&old| old != seat))
        })
    {
        return Err(Stop::InvalidState {
            reason: "combatDefender",
        });
    }
    for rule in &game.combat_rules {
        match *rule {
            Restriction::AttackerLimit { player, .. } => {
                game.player(player)?;
            }
            Restriction::CantAttackAlone { attacker } => id(attacker)?,
            Restriction::CantBlockAttacker { blocker, attacker }
            | Restriction::MustBlockAttacker { blocker, attacker } => {
                id(blocker)?;
                id(attacker)?;
            }
        }
    }
    Ok(())
}
