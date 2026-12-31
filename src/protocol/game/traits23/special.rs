use super::*;

pub(in crate::protocol::game) fn agendas(game: &Game, field: &mut [Object]) {
    for a in game
        .objects
        .iter()
        .filter(|o| o.zone == Zone::Command && !o.status.face_down)
    {
        let Some(p) = a
            .front
            .traits23
            .as_ref()
            .filter(|p| p.hidden_agenda && !p.agenda_grants.is_empty())
        else {
            continue;
        };
        let Some(name) = a
            .status
            .traits23
            .as_ref()
            .and_then(|s| s.chosen_name.as_ref())
        else {
            continue;
        };
        for o in field.iter_mut().filter(|o| {
            o.zone == Zone::Battlefield && o.controller == Some(a.owner) && &o.front.name == name
        }) {
            for &k in &p.agenda_grants {
                if !o.front.keywords.contains(&k) {
                    o.front.keywords.push(k);
                }
            }
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Special {
    SetAgenda { card: Id, name: String },
    RevealAgenda { object: Id },
    RevealCompanion { card: Id },
    TakeCompanion { payment: Mana },
}

pub(in crate::protocol::game) fn reveal_departing(tx: &mut Tx, seats: Option<&[Seat]>) {
    let mut names = Vec::new();
    for o in &mut tx.game.objects {
        if o.zone == Zone::Command
            && o.status.face_down
            && seats.is_none_or(|ss| ss.contains(&o.owner))
        {
            if let Some(name) = o
                .status
                .traits23
                .as_ref()
                .and_then(|s| s.chosen_name.clone())
            {
                o.status.face_down = false;
                names.push((o.id, name));
            }
        }
    }
    for (id, name) in names {
        tx.emit(
            &["702.106e"],
            "agendaRevealed",
            json!({"object":id,"name":name}),
        );
    }
}

pub(in crate::protocol::game) fn perform(tx: &mut Tx, actor: Seat, action: Special) -> Result<()> {
    let pregame = tx.game.turn == 1
        && tx.game.step == Step::Untap
        && tx.game.stack.is_empty()
        && tx
            .game
            .objects
            .iter()
            .all(|o| matches!(o.zone, Zone::Library | Zone::Command));
    let priority = tx.game.same_side(actor, tx.game.priority) && !tx.game.waiting_for_turn_action();
    match action {
        Special::SetAgenda { card, name } => {
            if !pregame || name.trim().is_empty() {
                return Err(illegal("702.106a", "agendaSetup"));
            }
            let cards = tx
                .game
                .outside_cards
                .as_mut()
                .ok_or_else(|| unsupported("905.4", "draftedConspiracyPool"))?;
            let idx = cards
                .iter()
                .position(|o| {
                    o.card == card
                        && o.owner == actor
                        && o.front.types.contains(&Kind::Conspiracy)
                        && o.front.traits23.as_ref().is_some_and(|p| p.hidden_agenda)
                })
                .ok_or_else(|| illegal("702.106a", "agendaCard"))?;
            let card = cards.remove(idx);
            let id = tx.game.allocate()?;
            let mut o = card.into_hand(id);
            o.zone = Zone::Command;
            o.controller = Some(actor);
            let s = &mut o.status;
            s.face_down = true;
            s.traits23.get_or_insert_with(Status::default).chosen_name = Some(name);
            tx.game.objects.insert(0, o);
            tx.emit(
                &["702.106a"],
                "agendaSet",
                json!({"player":actor,"object":id}),
            );
        }
        Special::RevealAgenda { object } => {
            if !priority {
                return Err(illegal("116.2j", "priority"));
            }
            let o = tx.game.object_mut(object)?;
            if o.zone != Zone::Command
                || o.owner != actor
                || !o.status.face_down
                || !o.front.traits23.as_ref().is_some_and(|p| p.hidden_agenda)
            {
                return Err(illegal("702.106c", "notHiddenAgenda"));
            }
            let name = o
                .status
                .traits23
                .as_ref()
                .and_then(|s| s.chosen_name.clone())
                .ok_or(Stop::InvalidState {
                    reason: "missingAgendaName",
                })?;
            o.status.face_down = false;
            tx.emit(
                &["702.106c"],
                "agendaRevealed",
                json!({"object":object,"name":name}),
            );
        }
        Special::RevealCompanion { card } => {
            if !pregame
                || tx
                    .game
                    .player(actor)?
                    .traits23
                    .as_ref()
                    .is_some_and(|s| s.companion.is_some())
            {
                return Err(illegal("702.139a", "companionSetup"));
            }
            let max = tx
                .game
                .outside_cards
                .iter()
                .flatten()
                .find(|c| c.card == card && c.owner == actor)
                .and_then(|c| c.front.traits23.as_ref()?.companion_max_mana)
                .ok_or_else(|| illegal("702.139a", "companionCard"))?;
            for o in tx
                .game
                .objects
                .iter()
                .filter(|o| o.owner == actor && (o.zone == Zone::Library || o.commander))
            {
                if definitions::inspect(&tx.game, o.id)?.mana_value > max {
                    return Err(illegal("702.139a", "startingDeckCondition"));
                }
            }
            tx.game
                .player_mut(actor)?
                .traits23
                .get_or_insert_with(PlayerTraits::default)
                .companion = Some(card);
            tx.emit(
                &["702.139a"],
                "companionRevealed",
                json!({"player":actor,"card":card}),
            );
        }
        Special::TakeCompanion { payment } => {
            if !priority
                || !tx.game.active_player(actor)
                || !matches!(tx.game.step, Step::PrecombatMain | Step::PostcombatMain)
                || !tx.game.stack.is_empty()
            {
                return Err(illegal("702.139a", "companionTiming"));
            }
            let id = tx
                .game
                .player(actor)?
                .traits23
                .as_ref()
                .and_then(|s| s.companion)
                .ok_or_else(|| illegal("702.139a", "noCompanion"))?;
            let idx = tx
                .game
                .outside_cards
                .iter()
                .flatten()
                .position(|c| c.card == id && c.owner == actor)
                .ok_or_else(|| illegal("702.139a", "companionNotOutside"))?;
            casting::pay(
                tx,
                casting::Payer {
                    actor,
                    source: id,
                    face: None,
                    turn_up: None,
                },
                &Cost {
                    generic: 3,
                    ..Cost::default()
                },
                &Proposal {
                    payment,
                    ..Proposal::default()
                },
            )?;
            let card = tx
                .game
                .outside_cards
                .as_mut()
                .ok_or(Stop::InvalidState {
                    reason: "missingOutsidePool",
                })?
                .remove(idx);
            let object = tx.game.allocate()?;
            tx.game.objects.insert(0, card.into_hand(object));
            tx.emit(
                &["702.139a", "702.139c"],
                "companionToHand",
                json!({"player":actor,"object":object}),
            );
        }
    }
    Ok(())
}
