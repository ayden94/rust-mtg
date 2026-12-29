use super::*;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Restriction {
    AttackerLimit { player: Seat, maximum: u16 },
    CantAttackAlone { attacker: Id },
    CantBlockAttacker { blocker: Id, attacker: Id },
    MustBlockAttacker { blocker: Id, attacker: Id },
}

pub(super) fn validate(game: &Game) -> Result<()> {
    if game.combat_rules.len() > 128 || game.combat.defenders.len() > 4096 {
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
