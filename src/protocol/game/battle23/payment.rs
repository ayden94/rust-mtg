use super::*;

pub(in crate::protocol::game) fn sneak(game: &Game, card: &Object, actor: Seat) -> Result<Cost> {
    if !game.active_player(actor) || game.step != Step::DeclareBlockers || !game.combat.declared {
        return Err(illegal("702.190a", "sneakWindow"));
    }
    let mut costs = card.front.battle23.iter().filter_map(|k| match k {
        Trait::Sneak(cost) => Some(cost),
        _ => None,
    });
    let cost = costs
        .next()
        .ok_or_else(|| illegal("702.190a", "missingSneak"))?;
    if costs.next().is_some() {
        return Err(unsupported("702.190a", "multipleSneakCosts"));
    }
    Ok(*cost.clone())
}

pub(in crate::protocol::game) fn activate(
    tx: &mut Tx,
    o: &Object,
    (index, a, p): (usize, &Ability, &Proposal),
) -> Result<()> {
    match a.battle23 {
        Some(Activation::Ninjutsu | Activation::CommanderNinjutsu) => {
            if p.battle23.is_none()
                || o.token
                || o.status.face_down
                || !(o.zone == Zone::Hand
                    || o.zone == Zone::Command
                        && matches!(a.battle23, Some(Activation::CommanderNinjutsu)))
            {
                return Err(illegal("702.49a", "ninjutsuZoneOrCost"));
            }
            if !a.effects.is_empty()
                || a.selection.is_some()
                || !a.modes.is_empty()
                || a.max_targets != 0
                || a.loyalty_debit.is_some()
            {
                return Err(unsupported("702.49a", "ninjutsuProgram"));
            }
            // Reject an impossible cost before the irreversible hand reveal.
            if let Some(id) = p.battle23 {
                unblocked(&tx.game, id, "702.49a")?;
            }
            tx.emit(
                &["702.49a", "702.49b", "702.49d"],
                "revealedAbilitySource",
                json!({"object":o.id,"face":o.front}),
            );
        }
        tag => {
            if p.battle23.is_some() {
                return Err(illegal("702.49a", "missingNinjutsu"));
            }
            modes::activation_zone(tx, o, a)?;
            if matches!(tag, Some(Activation::Boast)) {
                let turn = tx.game.turn;
                let history = &mut tx.game.object_mut(o.id)?.status.battle23;
                if o.zone != Zone::Battlefield
                    || history.attacked != Some(turn)
                    || history.boasts.get(&index) == Some(&turn)
                {
                    return Err(illegal("702.142a", "boastWindow"));
                }
                history.boasts.insert(index, turn);
            }
        }
    }
    Ok(())
}

fn unblocked(game: &Game, attacker: Id, rule: &'static str) -> Result<Target> {
    let combat = &game.combat;
    combat
        .attacks
        .iter()
        .find(|a| a.attacker == attacker)
        .filter(|_| {
            !combat.blocked.contains(&attacker)
                && !combat.blocks.iter().any(|b| b.attacker == attacker)
                && matches!(
                    game.step,
                    Step::DeclareBlockers
                        | Step::FirstDamage
                        | Step::CombatDamage
                        | Step::EndCombat
                )
        })
        .map(|a| a.defender.clone())
        .ok_or_else(|| illegal(rule, "notUnblocked"))
}

pub(in crate::protocol::game) fn return_cost(tx: &mut Tx, f: &Frame, attacker: Id) -> Result<()> {
    let rule = if f.spell { "702.190a" } else { "702.49a" };
    let defender = unblocked(&tx.game, attacker, rule)?;
    let field = layers::evaluate(&tx.game)?;
    let o = field
        .iter()
        .find(|o| {
            o.id == attacker
                && o.controller == Some(f.controller)
                && o.front.types.contains(&Kind::Creature)
        })
        .ok_or_else(|| illegal(rule, "returnAttacker"))?;
    let new = zones::relocate(
        tx,
        Movement {
            id: attacker,
            player: o.owner,
            zone: Zone::Hand,
            bottom: false,
        },
    )?;
    if new == attacker {
        return Err(illegal(rule, "returnCost"));
    }
    let frame = tx
        .game
        .stack
        .first_mut()
        .filter(|frame| frame.source == f.source)
        .ok_or(Stop::InvalidState {
            reason: "paymentFrame",
        })?;
    frame.battle23 = Some(if f.spell {
        Pending::Sneak(defender)
    } else {
        Pending::Ninjutsu(defender)
    });
    tx.emit(
        &[rule],
        "returnedAttacker",
        json!({"attacker":attacker,"source":f.source}),
    );
    Ok(())
}
