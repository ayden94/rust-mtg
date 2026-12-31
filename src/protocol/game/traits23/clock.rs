use super::*;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct Cycle {
    pub night: Option<bool>,
    pub active_spells: u64,
    pub previous_spells: u64,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub member_spells: std::collections::BTreeMap<Seat, u64>,
}

pub(in crate::protocol::game) fn day_check(tx: &mut Tx, field: &[Object]) -> Result<bool> {
    let bound = |o: &Object, night: bool| {
        o.front
            .traits23
            .as_ref()
            .is_some_and(|p| if night { p.nightbound } else { p.daybound })
    };
    let daybound = field.iter().any(|o| bound(o, false));
    let nightbound = field.iter().any(|o| bound(o, true));
    if !daybound && !nightbound {
        return Ok(false);
    }
    let cycle = tx.game.traits23.get_or_insert_with(Cycle::default);
    let night = *cycle.night.get_or_insert(!daybound);
    let mut changed = false;
    for o in field {
        if o.back.is_some()
            && !o.status.cant_transform
            && o.status.transformed != night
            && bound(o, !night)
        {
            effects::permanents::bound_face(tx, o.id)?;
            changed |= tx.game.object(o.id)?.status.transformed != o.status.transformed;
        }
    }
    Ok(changed)
}

pub(in crate::protocol::game) fn solve(tx: &mut Tx, id: Id) -> Result<()> {
    let Some(o) = layers::evaluate(&tx.game)?
        .into_iter()
        .find(|o| o.id == id && o.front.subtypes.iter().any(|s| s == "Case"))
    else {
        return Ok(());
    };
    let state = tx
        .game
        .object_mut(o.id)?
        .status
        .traits23
        .get_or_insert_with(Status::default);
    if !state.solved {
        state.solved = true;
        tx.emit(&["720.3a", "702.169"], "caseSolved", json!({"object":id}));
    }
    Ok(())
}

pub(in crate::protocol::game) fn advance_speed(tx: &mut Tx, actor: Seat) -> Result<()> {
    if let Some(p) = &mut tx.game.player_mut(actor)?.traits23 {
        if (1..4).contains(&p.speed) {
            p.speed += 1;
            let speed = p.speed;
            tx.emit(
                &["702.179d"],
                "speedIncreased",
                json!({"player":actor,"speed":speed}),
            );
        }
    }
    Ok(())
}

pub(in crate::protocol::game) fn lost_life(tx: &mut Tx, loser: Seat) -> Result<()> {
    let turn = tx.game.turn;
    for seat in tx.game.active_members() {
        if !tx.game.opponents(seat, loser) || !range::in_range(&tx.game, seat, loser) {
            continue;
        }
        if let Some(p) = &mut tx.game.player_mut(seat)?.traits23 {
            if (1..4).contains(&p.speed) && p.speed_trigger_turn != Some(turn) {
                p.speed_trigger_turn = Some(turn);
                tx.game.waiting.push(Frame {
                    controller: seat,
                    effects: vec![Effect::AdvanceSpeed {}],
                    ..Frame::default()
                });
                tx.emit(&["702.179d"], "speedTriggered", json!({"player":seat}));
            }
        }
    }
    Ok(())
}
