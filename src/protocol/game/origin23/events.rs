use super::*;

pub(super) fn ability(card: &Object, instruction: Instruction) -> Frame {
    Frame {
        battle23: None,
        cast23: None,
        counter23: None,
        source: card.id,
        controller: card.owner,
        spell: false,
        effects: vec![instruction.effect()],
        last_known: Some(Box::new(card.front.clone())),
        last_controller: Some(card.owner),
        related: Some(card.id),
        related_components: Vec::new(),
        revealed: if instruction == Instruction::Miracle {
            vec![card.id]
        } else {
            vec![]
        },
        pending_target: None,
        battle_trigger: false,
        resources: Vec::new(),
        announced_x: None,
        ward_key: None,
        transform_epoch: None,
        condition: None,
        resolved_targets: None,
        target_groups: Vec::new(),
        target_group_ids: Vec::new(),
        targets: Vec::new(),
        target_kind: TargetKind::Any,
        distribution: Vec::new(),
        last_monstrous_x: None,
    }
}

fn enqueue(tx: &mut Tx, id: Id, instruction: Instruction) -> Result<()> {
    let frame = ability(tx.game.object(id)?, instruction);
    let rule = match instruction {
        Instruction::Madness => "702.35a",
        Instruction::Miracle => "702.94a",
        Instruction::Suspend | Instruction::Countdown => "702.62a",
        _ => {
            return Err(Stop::InvalidState {
                reason: "originTrigger",
            })
        }
    };
    tx.game.waiting.push(frame);
    tx.emit(
        &[rule, "603.2"],
        "triggered",
        json!({"source":id,"signal":instruction}),
    );
    Ok(())
}

pub(in crate::protocol::game) fn discarded(tx: &mut Tx, id: Id, actor: Seat) -> Result<()> {
    let turn = tx.game.turn;
    let o = tx.game.object_mut(id)?;
    match (o.zone, o.front.origin23.as_deref()) {
        (Zone::Exile, Some(Profile::Madness { .. })) => {
            o.status.origin23 = Some(History::Madness);
            enqueue(tx, id, Instruction::Madness)?;
        }
        (Zone::Graveyard, Some(Profile::Mayhem { .. })) => {
            o.status.origin23 = Some(History::Discarded(turn));
            tx.emit(
                &["702.187a", "701.9a"],
                "discarded",
                json!({"object":id,"actor":actor,"turn":turn}),
            );
        }
        _ => {}
    }
    Ok(())
}

pub(in crate::protocol::game) fn drawn(tx: &mut Tx, id: Id, actor: Seat) -> Result<()> {
    if tx.game.player(actor)?.draws == 1
        && matches!(
            tx.game.object(id)?.front.origin23.as_deref(),
            Some(Profile::Miracle { .. })
        )
        && tx.choose(
            actor,
            "702.94a",
            vec![json!("keepHidden"), json!({"reveal":id})],
        )? == 1
    {
        choices22::disclose(tx, actor, id, None)?;
        enqueue(tx, id, Instruction::Miracle)?;
    }
    Ok(())
}

pub(in crate::protocol::game) fn upkeep(tx: &mut Tx) -> Result<()> {
    for i in 0..tx.game.objects.len() {
        let card = &tx.game.objects[i];
        if tx.game.active_player(card.owner) && suspended(card) {
            let id = card.id;
            tx.spend()?;
            enqueue(tx, id, Instruction::Countdown)?;
        }
    }
    Ok(())
}

pub(in crate::protocol::game) fn tick(tx: &mut Tx, id: Id) -> Result<()> {
    let o = tx.game.object_mut(id)?;
    let Some((remaining, last)) = kernel::tick(o.status.time) else {
        return Ok(());
    };
    let triggers = last && suspended(o);
    o.status.time = remaining;
    if triggers {
        enqueue(tx, id, Instruction::Suspend)?;
    }
    Ok(())
}

pub(in crate::protocol::game) fn resolve(
    tx: &mut Tx,
    f: &Frame,
    instruction: Instruction,
) -> Result<()> {
    use Instruction::*;
    if f.spell || f.source == 0 {
        return Err(Stop::InvalidState {
            reason: "originAbilityFrame",
        });
    }
    let Some(id) = f.related else {
        return Err(Stop::InvalidState {
            reason: "originRelated",
        });
    };
    let Some(o) = tx.game.objects.iter().find(|o| o.id == id) else {
        return Ok(());
    };
    let actor = f.controller;
    let profile = o.front.origin23.as_deref();
    if !matches!(instruction, Warp | Rebound) && (id != f.source || actor != o.owner) {
        return Err(Stop::InvalidState {
            reason: "originTriggerOwner",
        });
    }
    let rule = match instruction {
        Countdown => {
            return if suspended(o) && actor == o.owner {
                tick(tx, id)
            } else {
                Ok(())
            }
        }
        Unearth
            if o.zone == Zone::Graveyard
                && o.id == f.source
                && o.owner == actor
                && matches!(profile, Some(Profile::Unearth { .. })) =>
        {
            return special::unearth(tx, f)
        }
        Warp if o.status.origin23 == Some(History::Warp) && o.zone == Zone::Battlefield => {
            let fresh = zones::relocate(
                tx,
                Movement {
                    id,
                    zone: Zone::Exile,
                    player: actor,
                    bottom: false,
                },
            )?;
            let turn = tx.game.turn;
            tx.game.object_mut(fresh)?.status.origin23 = Some(History::Warped(turn));
            tx.emit(
                &["702.185a", "702.185b"],
                "warped",
                json!({"object":fresh,"turn":turn}),
            );
            return Ok(());
        }
        Suspend if o.zone == Zone::Exile && matches!(profile, Some(Profile::Suspend { .. })) => {
            "702.62a"
        }
        Madness if o.status.origin23 == Some(History::Madness) => "702.35a",
        Miracle if o.zone == Zone::Hand && f.revealed.contains(&id) => "702.94a",
        Rebound if o.zone == Zone::Exile && matches!(profile, Some(Profile::Rebound)) => "702.88a",
        _ => {
            return Err(Stop::InvalidState {
                reason: "originTriggerIdentity",
            })
        }
    };
    let allowed = !tx.game.player(actor)?.cant_cast
        && !o.front.spell.as_ref().is_some_and(|a| a.sorcery_only);
    let land = o.front.types.contains(&Kind::Land);
    if (allowed || land && instruction == Suspend)
        && tx.choose(actor, rule, vec![json!("decline"), json!({"play":id})])? == 1
    {
        if land && instruction == Suspend {
            return priority::play(
                tx,
                actor,
                id,
                None,
                Some(priority::Instruction {
                    mode: priority::PlayMode::Play,
                    optional: false,
                    free: true,
                }),
            );
        }
        let proposal = tx.origin23.take().map(|p| *p).unwrap_or_default();
        return casting::cast_in_window(
            tx,
            actor,
            id,
            proposal,
            casting::Window::Origin23(instruction),
        );
    }
    if instruction == Madness {
        zones::relocate(
            tx,
            Movement {
                id,
                zone: Zone::Graveyard,
                player: actor,
                bottom: false,
            },
        )?;
    }
    Ok(())
}
