use super::*;

pub(in crate::protocol::game) fn apply(
    tx: &mut Tx,
    format: &mut Format,
    actor: Seat,
    action: Instruction,
) -> Result<bool> {
    let Format::Planechase {
        communal,
        decks,
        exposed,
        additional_exposed,
        roll_turn,
        rolls,
        walk_trigger,
    } = format
    else {
        return Err(invalid("planarDispatch"));
    };
    let controller = if tx.game.live(tx.game.active) {
        tx.game.active
    } else {
        tx.game.next(tx.game.active)?
    };
    let deck = if *communal {
        0
    } else {
        usize::from(controller)
    };
    match action {
        Instruction::SetInMotion { .. } => return Err(illegal("701.32a", "notArchenemyGame")),
        Instruction::Abandon { .. } => return Err(illegal("701.33a", "notArchenemyGame")),
        _ => {}
    }
    let departure = !*communal
        && decks.iter().enumerate().any(|(i, cards)| {
            tx.game.players[i].lost
                && (!cards.is_empty()
                    || exposed
                        .iter()
                        .chain(additional_exposed.iter())
                        .any(|e| e.deck == i))
        });
    if departure != matches!(action, Instruction::OwnerLeft {}) {
        return Err(illegal("901.10", "ownerDepartureBoundary"));
    }
    if departure {
        if actor != controller {
            return Err(illegal("701.31a", "notPlanarController"));
        }
        let mut away = Vec::new();
        let mut survivors = Vec::new();
        for e in exposed
            .take()
            .into_iter()
            .chain(additional_exposed.drain(..))
        {
            if tx.game.players[e.deck].lost {
                away.push(e);
            } else {
                survivors.push(e);
            }
        }
        for (i, cards) in decks.iter_mut().enumerate() {
            if tx.game.players[i].lost {
                cards.clear();
            }
        }
        if walk_trigger.is_some_and(|seat| !tx.game.live(seat))
            || away.iter().any(|e| e.card.card_type == CardType::Plane)
        {
            *walk_trigger = None;
        }
        let mut survivors = survivors.into_iter();
        *exposed = survivors.next();
        additional_exposed.extend(survivors);
        if !away.is_empty() {
            let new = reveal(tx, &mut decks[deck], deck, controller, &away, "901.10")?;
            if let Some(old) = exposed.replace(new) {
                additional_exposed.push(old);
            }
        }
        return Ok(true);
    }
    if matches!(action, Instruction::StartingPlane {}) {
        if exposed.is_some()
            || actor != controller
            || tx.game.turn != 1
            || tx.game.step != Step::Untap
            || !tx.game.stack.is_empty()
            || !tx.game.waiting.is_empty()
            || !tx.game.passed.is_empty()
        {
            return Err(illegal("901.5", "startingPlaneWindow"));
        }
        loop {
            tx.spend()?;
            let card = decks[deck]
                .pop_front()
                .ok_or_else(|| invalid("emptyPlanarDeck"))?;
            if card.card_type == CardType::Plane {
                tx.emit(
                    &["901.5"],
                    "startingPlane",
                    json!({"card":card.id,"controller":controller}),
                );
                *exposed = Some(Exposed { deck, card });
                return Ok(true);
            }
            tx.emit(
                &["901.5"],
                "openingPhenomenonBottomed",
                json!({"card":card.id}),
            );
            decks[deck].push_back(card);
        }
    }
    let old = exposed
        .as_ref()
        .ok_or_else(|| illegal("901.5", "noStartingPlane"))?;
    match action {
        Instruction::Roll { .. } | Instruction::EffectRoll { .. } => {
            let result = match action {
                Instruction::Roll { payment, result } => {
                    let price = crate::judge_formats::roll_price(
                        actor,
                        controller,
                        tx.game.priority,
                        matches!(tx.game.step, Step::PrecombatMain | Step::PostcombatMain),
                        tx.game.stack.is_empty()
                            && tx.game.waiting.is_empty()
                            && walk_trigger.is_none(),
                        tx.game.turn,
                        (*roll_turn, *rolls),
                    )
                    .ok_or_else(|| illegal("901.9", "rollWindow"))?;
                    if exposed
                        .iter()
                        .chain(additional_exposed.iter())
                        .any(|e| e.card.card_type == CardType::Phenomenon)
                    {
                        return Err(unsupported("704.6f", "phenomenonPriorityWindow"));
                    }
                    let payment = match payment {
                        Some(paid) => paid,
                        None if price == 0 => [0; 6],
                        None if price == 1 => {
                            let lanes: Vec<_> = tx
                                .game
                                .player(actor)?
                                .mana
                                .iter()
                                .enumerate()
                                .filter_map(|(i, n)| (*n != 0).then_some(i))
                                .collect();
                            let index = tx.choose(
                                actor,
                                "901.9",
                                lanes.iter().map(|i| json!(i)).collect(),
                            )?;
                            let mut paid = [0; 6];
                            paid[lanes[index]] = 1;
                            paid
                        }
                        None => return Err(unsupported("901.9", "supplyExactPayment")),
                    };
                    let mut due = price;
                    for (lane, paid) in tx.game.player_mut(actor)?.mana.iter_mut().zip(payment) {
                        (*lane, due) = crate::judge_formats::pay_lane(*lane, due, paid)
                            .ok_or_else(|| illegal("901.9", "rollPayment"))?;
                    }
                    if due != 0 {
                        return Err(illegal("901.9", "rollPrice"));
                    }
                    *roll_turn = tx.game.turn;
                    *rolls = price.checked_add(1).ok_or_else(capacity)?;
                    tx.game.passed.clear();
                    tx.emit(
                        &["116.2i", "901.9"],
                        "rollSpecialAction",
                        json!({"price":price,"payment":payment}),
                    );
                    result
                }
                Instruction::EffectRoll { result } => result,
                _ => return Err(invalid("rollDispatch")),
            };
            tx.emit(
                &["901.3a", "901.9d"],
                "planarDieRolled",
                json!({"player":actor,"result":result}),
            );
            match result {
                Die::Blank => tx.emit(&["901.9a"], "blank", json!({})),
                Die::Chaos => tx.emit(
                    &["901.9b", "311.7"],
                    "chaosEnsues",
                    json!({"faceUp":old.card.id,"allFaceUp":exposed.iter().chain(additional_exposed.iter()).map(|e| e.card.id).collect::<Vec<_>>(),"planarController":controller}),
                ),
                Die::Planeswalker => {
                    if walk_trigger.is_some() {
                        return Err(unsupported("901.8", "multipleWalkTriggers"));
                    }
                    *walk_trigger = Some(actor);
                    tx.emit(
                        &["901.8", "901.9c"],
                        "planeswalkingAbilityTriggered",
                        json!({"source":null,"controller":actor}),
                    );
                }
            }
            return Ok(true);
        }
        Instruction::ResolveWalk {} | Instruction::CounterWalk {} => {
            if *walk_trigger != Some(actor) {
                return Err(illegal("901.8", "walkTriggerController"));
            }
            *walk_trigger = None;
            if matches!(action, Instruction::CounterWalk {}) {
                tx.emit(
                    &["701.6a", "901.8"],
                    "walkTriggerCountered",
                    json!({"controller":actor}),
                );
                return Ok(false);
            }
            tx.game.priority = controller;
            tx.game.passed.clear();
            if actor != controller {
                tx.emit(&["701.31a"], "cannotPlaneswalk", json!({"player":actor}));
                return Ok(false);
            }
        }
        Instruction::CheckPhenomenon {
            source_trigger_live,
            card,
        } => {
            let source = card.unwrap_or(old.card.id);
            if actor != controller
                || !exposed
                    .iter()
                    .chain(additional_exposed.iter())
                    .any(|e| e.card.id == source && e.card.card_type == CardType::Phenomenon)
            {
                return Err(illegal("704.6f", "phenomenonCheck"));
            }
            if source_trigger_live {
                tx.emit(
                    &["312.7", "704.6f"],
                    "phenomenonRemains",
                    json!({"card":source}),
                );
                return Ok(false);
            }
        }
        Instruction::EffectWalk {} if actor == controller => {}
        Instruction::EffectWalk {} => return Err(illegal("701.31a", "notPlanarController")),
        _ => return Err(unsupported("901", "notPlanarProcedure")),
    }
    let old = exposed.take().ok_or_else(|| invalid("missingExposed"))?;
    let away: Vec<_> = std::iter::once(old)
        .chain(additional_exposed.drain(..))
        .collect();
    for e in &away {
        decks[e.deck].push_back(e.card.clone());
    }
    *exposed = Some(reveal(
        tx,
        &mut decks[deck],
        deck,
        controller,
        &away,
        "701.31b",
    )?);
    Ok(true)
}

fn reveal(
    tx: &mut Tx,
    cards: &mut VecDeque<Card>,
    deck: usize,
    controller: Seat,
    away: &[Exposed],
    cause: &'static str,
) -> Result<Exposed> {
    let card = cards
        .pop_front()
        .ok_or_else(|| invalid("emptyPlanarDeck"))?;
    let ids: Vec<_> = away.iter().map(|e| e.card.id).collect();
    tx.emit(
        &[cause, "701.31c", "701.31d", "901.11b"],
        "planeswalked",
        json!({"from":if ids.len()==1 { json!(ids[0]) } else { json!(ids) },
            "away":away,"to":card.id,"toType":card.card_type,"controller":controller}),
    );
    if card.card_type == CardType::Phenomenon {
        tx.emit(
            &["312.5"],
            "encounter",
            json!({"card":card.id,"controller":controller}),
        );
    }
    Ok(Exposed { deck, card })
}
