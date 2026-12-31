use super::*;

pub(super) fn later(tx: &Tx, history: Option<History>, plot: bool) -> Result<()> {
    let turn = match (history, plot) {
        (Some(History::Plotted(t)), true) | (Some(History::Foretold(t)), false) => Some(t),
        _ => None,
    };
    if !kernel::turn_access(turn, tx.game.turn, false) {
        return Err(illegal("601.3", "notPreparedOnEarlierTurn"));
    }
    Ok(())
}

pub(in crate::protocol::game) fn prepare(
    tx: &mut Tx,
    actor: Seat,
    request: (Id, Proposal),
) -> Result<()> {
    let (id, p) = request;
    let card = tx.game.object(id)?.clone();
    if card.token || card.owner != actor || card.status.face_down {
        return Err(illegal("116.1", "originCard"));
    }
    if p.origin23.is_some()
        || p.price23.is_some()
        || p.half.is_some()
        || p.back_face
        || p.airbend
        || p.mutate
        || p.alternative.is_some()
        || p.x != 0
        || p.selection.is_some()
        || p.mode.is_some()
        || !p.additional.is_empty()
        || !p.targets.is_empty()
        || !p.distribution.is_empty()
    {
        return Err(illegal("116.1", "unexpectedCastChoices"));
    }
    let turn = tx.game.turn;
    let mut time = 0;
    let (mut cost, mark, rule) = match card.front.origin23.as_deref() {
        Some(Profile::Unearth { cost }) if card.zone == Zone::Graveyard => {
            casting::priority(&tx.game, actor, true)?;
            status22::can_activate(&card)?;
            tx.game
                .stack
                .insert(0, events::ability(&card, Instruction::Unearth));
            (cost.clone(), None, "702.84a")
        }
        Some(Profile::Suspend { cost, counters }) if card.zone == Zone::Hand => {
            let flash = modes::casting_window(
                tx,
                actor,
                &card,
                &Proposal::default(),
                false,
                casting::Window::Priority,
            )?;
            let slow = !flash
                && !card.front.types.contains(&Kind::Instant)
                && !card.front.keywords.contains(&Keyword::Flash);
            casting::priority(
                &tx.game,
                actor,
                slow || card.front.spell.as_ref().is_some_and(|a| a.sorcery_only),
            )?;
            time = counters.get();
            (cost.clone(), None, "702.62a")
        }
        Some(Profile::Plot { cost }) if card.zone == Zone::Hand => {
            casting::priority(&tx.game, actor, true)?;
            (cost.clone(), Some(History::Plotted(turn)), "702.170a")
        }
        Some(Profile::Foretell { .. }) if card.zone == Zone::Hand && tx.game.active == actor => (
            Cost {
                generic: 2,
                ..Cost::default()
            },
            Some(History::Foretold(turn)),
            "702.143a",
        ),
        _ => return Err(illegal("116.1", "unavailableOriginAction")),
    };
    if card.zone == Zone::Hand
        && cost
            .special
            .iter()
            .any(|c| matches!(c, SpecialCost::RevealHand { .. }))
    {
        return Err(unsupported(rule, "revealWithoutFrame"));
    }
    resource22::include_mana(&mut cost)?;
    casting::pay(
        tx,
        casting::Payer {
            actor,
            source: id,
            face: Some(&card.front),
            turn_up: None,
        },
        &cost,
        &p,
    )?;
    if card.zone == Zone::Graveyard {
        tx.emit(
            &[rule, "602.2b"],
            "activate",
            json!({"actor":actor,"source":id,"ability":"unearth"}),
        );
        return Ok(());
    }
    let fresh = zones::relocate(
        tx,
        Movement {
            id,
            zone: Zone::Exile,
            player: actor,
            bottom: false,
        },
    )?;
    let status = &mut tx.game.object_mut(fresh)?.status;
    status.origin23 = mark;
    status.face_down = matches!(mark, Some(History::Foretold(_)));
    if time != 0 {
        changes::apply(
            tx,
            Adjustment {
                source: None,
                face: None,
                controller: actor,
                target: Target::Object(fresh),
                kind: Change::Time,
                amount: time,
                combat: false,
            },
        )?;
    }
    tx.emit(
        &[rule, "116.1"],
        "prepared",
        json!({"actor":actor,"object":fresh}),
    );
    Ok(())
}

fn schedule(tx: &mut Tx, f: &Frame, pending: (Id, Signal, Effect)) -> Result<()> {
    let (id, event, effect) = pending;
    triggers::schedule(
        tx,
        f,
        &triggers::Instruction::Next {
            trigger: characteristics::trigger(event, effect),
            remember: Some(Subject::Object(id)),
        },
    )
}

pub(super) fn unearth(tx: &mut Tx, frame: &Frame) -> Result<()> {
    let id = zones::relocate_with(
        tx,
        Movement {
            id: frame.source,
            zone: Zone::Battlefield,
            player: frame.controller,
            bottom: false,
        },
        |tx, fresh| {
            tx.game.object_mut(fresh)?.status.origin23 = Some(History::Unearthed);
            Ok(())
        },
    )?;
    if id != frame.source {
        schedule(
            tx,
            frame,
            (
                id,
                Signal::EndStep,
                Effect::Move {
                    subject: Subject::Related,
                    zone: Zone::Exile,
                },
            ),
        )?;
    }
    Ok(())
}

pub(in crate::protocol::game) fn finish(
    tx: &mut Tx,
    f: &Frame,
    resolution: (Zone, Seat, bool),
) -> Result<()> {
    let (mut zone, player, resolves) = resolution;
    let card = tx.game.object(f.source)?;
    let history = card.status.origin23;
    let bury = resolves && zone == Zone::Graveyard;
    let haunting = (bury
        && card
            .stack_face()
            .links23
            .iter()
            .any(|p| matches!(p, links23::Profile::Haunt { .. })))
    .then(|| card.clone());
    let buyback = bury && price23::buyback(card, f);
    let rebound = bury
        && history == Some(History::Rebound)
        && (!buyback
            || tx.choose(
                f.controller,
                "616.1e",
                vec![json!("buyback"), json!("rebound")],
            )? == 1);
    if rebound {
        zone = Zone::Exile;
        tx.emit(&["702.88a"], "rebound", json!({"source":f.source}));
    } else if buyback {
        zone = Zone::Hand;
    }
    let id = zones::relocate(
        tx,
        Movement {
            id: f.source,
            zone,
            player,
            bottom: false,
        },
    )?;
    if let Some(source) = haunting {
        if tx.game.object(id)?.zone == Zone::Graveyard {
            links23::spell_haunt(tx, &source, id)?;
        }
    }
    if rebound {
        return schedule(tx, f, (id, Signal::Upkeep, Instruction::Rebound.effect()));
    }
    if tx.game.object(id)?.zone != Zone::Battlefield {
        return Ok(());
    }
    let effect = match history {
        Some(History::Dash) => Effect::Move {
            subject: Subject::Related,
            zone: Zone::Hand,
        },
        Some(History::Blitz) => Effect::Sacrifice {
            subject: Subject::Related,
            player: None,
        },
        Some(History::Warp) => Instruction::Warp.effect(),
        _ => return Ok(()),
    };
    schedule(tx, f, (id, Signal::EndStep, effect))
}

pub(in crate::protocol::game) fn counters(o: &Object) -> u64 {
    match (o.status.origin23, o.front.origin23.as_deref()) {
        (Some(History::Escaped), Some(Profile::Escape { plus, .. })) => *plus,
        _ => 0,
    }
}
