use super::*;

pub(super) fn free_cast(tx: &mut Tx, actor: Seat, id: Id) -> Result<()> {
    let proposal = tx.cast23.pop_front().unwrap_or_default();
    casting::cast_in_window(
        tx,
        actor,
        id,
        proposal,
        casting::Window::Instruction(priority::Instruction {
            mode: priority::PlayMode::Cast,
            optional: false,
            free: true,
        }),
    )
}

fn library(game: &Game, actor: Seat) -> impl Iterator<Item = Id> + '_ {
    game.objects
        .iter()
        .filter(move |o| o.owner == actor && o.zone == Zone::Library)
        .map(|o| o.id)
}

pub(super) fn ripple(tx: &mut Tx, actor: Seat, name: &str, n: u16) -> Result<()> {
    if tx.choose(actor, "702.60a", vec![json!("decline"), json!("reveal")])? == 0 {
        return Ok(());
    }
    let mut shown: Vec<_> = library(&tx.game, actor).take(usize::from(n)).collect();
    for &id in &shown {
        choices22::disclose(tx, actor, id, None)?;
    }
    while !tx.game.player(actor)?.cant_cast && !split_second(&tx.game)? {
        let mut options = vec![None];
        for &id in &shown {
            let face = definitions::inspect(&tx.game, id)?;
            if !name.is_empty() && face.name == name && !face.types.contains(&Kind::Land) {
                options.push(Some(id));
            }
        }
        let i = tx.choose(
            actor,
            "702.60a",
            options.iter().map(|id| json!(id)).collect(),
        )?;
        let Some(id) = options[i] else {
            break;
        };
        free_cast(tx, actor, id)?;
        if tx.game.objects.iter().any(|o| o.id == id) {
            return Err(unsupported("702.60a", "restrictedRippleCast"));
        }
        shown.retain(|&x| x != id);
    }
    let n = shown.len();
    for id in effects::order(tx, actor, "702.60a", shown, n)? {
        effects::position(tx, id, true)?;
    }
    tx.emit(&["702.60a"], "ripple", json!({"bottomed":n}));
    Ok(())
}

pub(super) fn cascade(tx: &mut Tx, actor: Seat, limit: u64) -> Result<()> {
    let mut bottom = Vec::new();
    loop {
        let top = library(&tx.game, actor).next();
        let Some(id) = top else {
            break;
        };
        let exile = copies::exile(tx, id, actor)?;
        let face = definitions::inspect(&tx.game, exile)?;
        if !face.types.contains(&Kind::Land) && face.mana_value < limit {
            if !tx.game.player(actor)?.cant_cast
                && !split_second(&tx.game)?
                && tx.choose(
                    actor,
                    "702.85a",
                    vec![json!("decline"), json!({"cast":exile})],
                )? == 1
            {
                free_cast(tx, actor, exile)?;
                if !tx.game.objects.iter().any(|o| o.id == exile) {
                    let spell = tx.game.stack.first().ok_or(Stop::InvalidState {
                        reason: "cascadeSpell",
                    })?;
                    if definitions::inspect(&tx.game, spell.source)?.mana_value >= limit {
                        return Err(illegal("702.85a", "cascadeResultingValue"));
                    }
                }
            }
            if tx.game.objects.iter().any(|o| o.id == exile) {
                bottom.push(exile);
            }
            break;
        }
        bottom.push(exile);
    }
    let n = bottom.len();
    let order = if n < 2 {
        (0..n).collect()
    } else {
        tx.game
            .cast23
            .permutations
            .pop_front()
            .ok_or_else(|| unsupported("702.85a", "missingRandomPermutation"))?
    };
    if order.len() != n
        || order.iter().any(|&i| i >= n)
        || order.iter().collect::<BTreeSet<_>>().len() != n
    {
        return Err(Stop::InvalidRequest {
            reason: "cascadePermutation",
        });
    }
    for i in order {
        zones::relocate(
            tx,
            Movement {
                id: bottom[i],
                zone: Zone::Library,
                player: actor,
                bottom: true,
            },
        )?;
    }
    tx.emit(&["702.85a"], "cascade", json!({"bottomed":n}));
    Ok(())
}
