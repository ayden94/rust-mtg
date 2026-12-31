use super::*;

fn amplify(tx: &mut Tx, o: &Object, actor: Seat) -> Result<Vec<Id>> {
    let mut cards = Vec::new();
    for i in 0..tx.game.objects.len() {
        tx.spend()?;
        let card = &tx.game.objects[i];
        if card.owner != actor || card.zone != Zone::Hand || card.token {
            continue;
        }
        let face = definitions::inspect(&tx.game, card.id)?;
        if face.subtypes.iter().any(|name| {
            layers::creature_subtype(name).is_some()
                && o.front
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(name))
        }) {
            cards.push(card.id);
        }
    }
    Ok(cards)
}

pub(super) fn select(tx: &mut Tx, o: &Object, profile: &Profile) -> Result<u64> {
    let actor = o.controller.unwrap_or(o.owner);
    let mut options = match profile {
        Profile::Amplify { .. } => amplify(tx, o, actor)?,
        Profile::Devour { quality, .. } => layers::evaluate(&tx.game)?
            .into_iter()
            .filter(|p| {
                p.id != o.id
                    && p.controller == Some(actor)
                    && p.front.types.contains(&quality.unwrap_or(Kind::Creature))
            })
            .map(|p| p.id)
            .collect(),
        _ => {
            return Err(Stop::InvalidState {
                reason: "entrySelection",
            })
        }
    };
    let mut chosen = Vec::new();
    while !options.is_empty() {
        tx.spend()?;
        let choices = std::iter::once(Value::Null)
            .chain(options.iter().map(|id| json!(id)))
            .collect();
        let i = tx.choose(actor, profile.rule(), choices)?;
        if i == 0 {
            break;
        }
        chosen.push(options.remove(i - 1));
    }
    let mut count = 0;
    // The entrant is still prospective. Its own listeners cannot see
    // sacrifices or reveals performed as part of this replacement.
    let index = tx
        .game
        .objects
        .iter()
        .position(|p| p.id == o.id)
        .ok_or(Stop::InvalidState { reason: "entrant" })?;
    let entrant = tx.game.objects.remove(index);
    let before = layers::evaluate(&tx.game)?;
    let mut moved = Vec::new();
    for id in chosen {
        if matches!(profile, Profile::Amplify { .. }) {
            choices22::disclose(tx, actor, id, None)?;
        } else {
            let player = tx.game.object(id)?.owner;
            let ids = zones::group_move(
                tx,
                Movement {
                    id,
                    zone: Zone::Graveyard,
                    player,
                    bottom: false,
                },
                &before,
            )?;
            if ids.first() == Some(&id) {
                continue;
            }
            moved.push((id, ids));
            tx.emit(
                &["702.82b", "701.21a"],
                "sacrificed",
                json!({"object":id,"devour":o.id}),
            );
        }
        count += 1;
    }
    if !moved.is_empty() {
        zones::reconcile_control(tx, &before)?;
        for (id, ids) in moved {
            zones::departure(tx, &before, actor, id, &ids)?;
            if before
                .iter()
                .any(|p| p.id == id && p.front.subtypes.iter().any(|s| s == "Clue"))
            {
                settle::observe(
                    tx,
                    &before,
                    Occurrence {
                        event: Signal::SacrificedClue,
                        actor,
                        object: Some(id),
                        related: ids.first().copied(),
                    },
                )?;
            }
        }
    }
    tx.game.objects.insert(index, entrant);
    Ok(count)
}
