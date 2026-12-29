use super::*;

pub(super) fn apply(
    tx: &mut Tx,
    format: &mut Format,
    actor: Seat,
    action: Instruction,
) -> Result<bool> {
    let Format::Archenemy {
        archenemy,
        deck,
        exposed,
        last_entry,
    } = format
    else {
        return Err(invalid("schemeDispatch"));
    };
    if actor != *archenemy {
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
            if let Some(card) = deck.pop_front() {
                tx.emit(
                    &["505.3", "701.32b", "904.9"],
                    "schemeSetInMotion",
                    json!({"card":card.id,"controller":actor}),
                );
                exposed.push(card);
                Ok(true)
            } else {
                tx.emit(&["609.3", "904.9"], "emptySchemeDeck", json!({}));
                Ok(false)
            }
        }
        Instruction::CheckSchemes { pending, stacked } => {
            let order: Vec<_> = exposed
                .iter()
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
                let index = exposed
                    .iter()
                    .position(|c| c.id == *id)
                    .ok_or_else(|| invalid("schemeOrder"))?;
                deck.push_back(exposed.remove(index));
            }
            tx.emit(
                &["314.6", "704.6e", "904.10"],
                "schemeCheck",
                json!({"bottomed":order,"pending":pending,"stacked":stacked}),
            );
            Ok(false)
        }
        Instruction::Abandon { card } => {
            let index = exposed
                .iter()
                .position(|c| c.id == card && c.card_type == CardType::OngoingScheme)
                .ok_or_else(|| illegal("701.33a", "notFaceUpOngoingScheme"))?;
            deck.push_back(exposed.remove(index));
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
