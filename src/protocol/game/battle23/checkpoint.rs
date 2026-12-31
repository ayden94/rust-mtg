use super::*;

pub(in crate::protocol::game) fn validate(game: &Game) -> Result<()> {
    let invalid = || Stop::InvalidState {
        reason: "combatHistory",
    };
    let identity = |id: Id| id > 0 && id < game.next_id;
    for player in &game.players {
        if player.battle23 > player.mana[3]
            || player.battle23 != 0
                && !matches!(
                    game.step,
                    Step::DeclareAttackers
                        | Step::DeclareBlockers
                        | Step::FirstDamage
                        | Step::CombatDamage
                        | Step::EndCombat
                )
        {
            return Err(invalid());
        }
    }
    for o in &game.objects {
        let h = &o.status.battle23;
        if !h.empty()
            && (o.zone != Zone::Battlefield
                || h.attacked
                    .iter()
                    .chain(h.boasts.values())
                    .any(|&n| n == 0 || n > game.turn))
        {
            return Err(invalid());
        }
    }
    for pair in &game.combat.battle23 {
        if !identity(pair.attacker) || !identity(pair.blocker) || pair.attacker == pair.blocker {
            return Err(invalid());
        }
    }
    for frame in seats26::all_stacks(game).chain(&game.waiting) {
        let Some(pending) = &frame.battle23 else {
            continue;
        };
        if !identity(frame.source)
            || frame.spell != matches!(pending, Pending::Sneak(_))
            || !frame.spell && !frame.effects.is_empty()
        {
            return Err(invalid());
        }
        match pending {
            Pending::Provoke(p)
            | Pending::Annihilator(p, _)
            | Pending::Afflict(p, _)
            | Pending::Poisonous(p, _)
            | Pending::Ingest(p)
            | Pending::Myriad(p, _)
            | Pending::Sneak(Target::Player(p))
            | Pending::Ninjutsu(Target::Player(p)) => {
                game.player(*p)?;
            }
            Pending::Enlist(id, _)
            | Pending::Exalted(id)
            | Pending::Flanking(id)
            | Pending::Sneak(Target::Object(id))
            | Pending::Ninjutsu(Target::Object(id))
                if !identity(*id) =>
            {
                return Err(invalid())
            }
            _ => {}
        }
    }
    Ok(())
}
