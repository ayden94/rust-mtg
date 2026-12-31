use super::*;

fn set_in_motion(
    tx: &mut Tx,
    actor: Seat,
    target: Option<Option<Id>>,
    deck: &mut VecDeque<Card>,
    exposed: &mut Vec<Card>,
    detached: &mut Vec<Card>,
    face_up_in_deck: &mut Vec<Id>,
) -> Result<bool> {
    let top = deck.front().map(|c| c.id);
    let rules: &[_] = if target.is_some() {
        &["701.32b", "701.32c"]
    } else {
        &["505.3", "701.32b", "904.9"]
    };
    let Some(id) = target.flatten().or(top) else {
        tx.emit(rules, "emptySchemeDeck", json!({}));
        return Ok(false);
    };
    let face_up = exposed.iter().any(|c| c.id == id) || face_up_in_deck.contains(&id);
    let (remove, turn) = crate::judge_formats::motion_steps(top == Some(id), face_up);
    if remove {
        exposed.push(deck.pop_front().ok_or_else(|| invalid("emptySchemeDeck"))?);
        face_up_in_deck.retain(|&other| other != id);
    } else if turn {
        if let Some(i) = detached.iter().position(|c| c.id == id) {
            exposed.push(detached.remove(i));
        } else if deck.iter().any(|c| c.id == id) {
            face_up_in_deck.push(id);
        } else {
            return Err(illegal("701.32a", "notScheme"));
        }
    }
    tx.emit(
        rules,
        "schemeSetInMotion",
        json!({"card":id,"controller":actor,"movedOffTop":remove,"turnedFaceUp":turn}),
    );
    Ok(true)
}

pub(in crate::protocol::game) fn apply(
    tx: &mut Tx,
    format: &mut Format,
    actor: Seat,
    action: Instruction,
) -> Result<bool> {
    let Format::Archenemy {
        archenemy,
        deck,
        exposed,
        detached,
        face_up_in_deck,
        last_entry,
    } = format
    else {
        return Err(invalid("schemeDispatch"));
    };
    if matches!(action, Instruction::EffectWalk {}) {
        return Err(illegal("701.31a", "notPlanechaseGame"));
    }
    if actor != *archenemy && matches!(action, Instruction::SetInMotion { .. }) {
        return Err(illegal("701.32a", "notArchenemy"));
    }
    if actor != *archenemy && !matches!(action, Instruction::Abandon { .. }) {
        return Err(illegal("904.7", "notSchemeController"));
    }
    match action {
        Instruction::BeginPrecombatMain {} => {
            if actor != tx.game.active
                || tx.game.step != Step::PrecombatMain
                || *last_entry == tx.game.turn
                || !tx.game.stack.is_empty()
                || !tx.game.passed.is_empty()
            {
                return Err(illegal("904.9", "schemeEntryWindow"));
            }
            *last_entry = tx.game.turn;
            set_in_motion(tx, actor, None, deck, exposed, detached, face_up_in_deck)
        }
        Instruction::SetInMotion { cards } => {
            let mut changed = false;
            for target in cards {
                tx.spend()?;
                changed |= set_in_motion(
                    tx,
                    actor,
                    Some(target),
                    deck,
                    exposed,
                    detached,
                    face_up_in_deck,
                )?;
            }
            Ok(changed)
        }
        Instruction::CheckSchemes { pending, stacked } => {
            let order: Vec<_> = exposed
                .iter()
                .chain(deck.iter().filter(|c| face_up_in_deck.contains(&c.id)))
                .filter(|c| {
                    crate::judge_formats::scheme_returns(
                        c.card_type == CardType::OngoingScheme,
                        pending,
                        stacked,
                    )
                })
                .map(|c| c.id)
                .collect();
            if order.len() > 1 {
                return Err(unsupported("904.10", "simultaneousSchemeBottomOrder"));
            }
            for id in &order {
                bottom(*id, deck, exposed, face_up_in_deck)?;
            }
            tx.emit(
                &["314.6", "704.6e", "904.10"],
                "schemeCheck",
                json!({"bottomed":order,"pending":pending,"stacked":stacked}),
            );
            Ok(false)
        }
        Instruction::Abandon { card } => {
            if !exposed
                .iter()
                .chain(deck.iter().filter(|c| face_up_in_deck.contains(&c.id)))
                .any(|c| c.id == card && c.card_type == CardType::OngoingScheme)
            {
                return Err(illegal("701.33a", "notFaceUpOngoingScheme"));
            }
            bottom(card, deck, exposed, face_up_in_deck)?;
            tx.emit(
                &["701.33b", "904.11"],
                "schemeAbandoned",
                json!({"card":card}),
            );
            Ok(true)
        }
        _ => Err(unsupported("904", "notSchemeProcedure")),
    }
}

pub(in crate::protocol::game) fn bottom(
    id: Id,
    deck: &mut VecDeque<Card>,
    exposed: &mut Vec<Card>,
    face_up_in_deck: &mut Vec<Id>,
) -> Result<()> {
    let card = if let Some(i) = exposed.iter().position(|c| c.id == id) {
        exposed.remove(i)
    } else {
        let i = deck
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| invalid("schemeOrder"))?;
        face_up_in_deck.retain(|&other| other != id);
        deck.remove(i).ok_or_else(|| invalid("schemeOrder"))?
    };
    deck.push_back(card);
    Ok(())
}
