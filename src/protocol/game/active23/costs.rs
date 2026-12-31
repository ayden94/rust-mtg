use super::*;
use casting::Payer;

pub(in crate::protocol::game) fn pay(
    tx: &mut Tx,
    payer: &Payer<'_>,
    payment: &Payment,
) -> Result<()> {
    let source = payer.source;
    let actor = payer.actor;
    match payment {
        Payment::Discard { cycling } => {
            let (fresh, _) = zones::discard(tx, actor, source, None)?;
            if *cycling {
                let mut field = layers::evaluate(&tx.game)?;
                let mut card = tx.game.object(fresh)?.clone();
                card.controller = Some(actor);
                card.front
                    .triggers
                    .retain(|t| t.itself && t.event == Signal::Cycled);
                field.push(card);
                tx.emit(
                    &["702.29c", "702.29d"],
                    "cycled",
                    json!({"source":source,"object":fresh}),
                );
                settle::observe(
                    tx,
                    &field,
                    Occurrence {
                        event: Signal::Cycled,
                        actor,
                        object: Some(fresh),
                        related: Some(fresh),
                    },
                )?;
            }
        }
        Payment::Exile => {
            let card = tx.game.object(source)?;
            if card.owner != actor || card.zone != Zone::Graveyard || card.token {
                return Err(illegal("118.3", "graveyardCostCard"));
            }
            let fresh = move_to(tx, source, Zone::Exile)?;
            tx.game.stack[0].related = Some(fresh);
        }
        Payment::Beam(id) => {
            let permanent = controlled(&tx.game, actor, *id)?;
            if !permanent.front.types.contains(&Kind::Creature)
                || permanent.front.keywords.contains(&Keyword::CantBeBeamedUp)
            {
                return Err(illegal("702.196b", "beamCreature"));
            }
            move_to(tx, *id, Zone::Hand)?;
            tx.emit(
                &["702.196a", "601.2h"],
                "beamedUp",
                json!({"source":source,"creature":id}),
            );
        }
        Payment::Assist { members, profile } => assist(tx, payer, (members, profile))?,
        Payment::Craft { materials } => craft(tx, payer, materials)?,
    }
    Ok(())
}

fn controlled(game: &Game, actor: Seat, id: Id) -> Result<Object> {
    layers::evaluate(game)?
        .into_iter()
        .find(|o| o.id == id && o.controller == Some(actor))
        .ok_or_else(|| illegal("118.3", "notControlled"))
}

fn move_to(tx: &mut Tx, id: Id, zone: Zone) -> Result<Id> {
    let player = tx.game.object(id)?.owner;
    zones::relocate(
        tx,
        Movement {
            id,
            player,
            zone,
            bottom: false,
        },
    )
}

fn craft(tx: &mut Tx, payer: &Payer<'_>, materials: &[(Id, Quality)]) -> Result<()> {
    let source = controlled(&tx.game, payer.actor, payer.source)?;
    if source.status.merged.is_some() || source.status.melded.is_some() {
        return Err(unsupported("702.167a", "compositeCraftSource"));
    }
    let fresh = move_to(tx, payer.source, Zone::Exile)?;
    let before = layers::evaluate(&tx.game)?;
    let mut selected = std::collections::BTreeSet::from([payer.source]);
    for (id, quality) in materials {
        tx.spend()?;
        let card = tx.game.object(*id)?;
        let eligible = match card.zone {
            Zone::Battlefield => before
                .iter()
                .any(|o| o.id == *id && o.controller == Some(payer.actor)),
            Zone::Graveyard => card.owner == payer.actor && !card.token,
            _ => false,
        };
        if !eligible
            || !selected.insert(*id)
            || !quality.matches(&definitions::inspect(&tx.game, *id)?)
        {
            return Err(illegal("702.167b", "craftMaterial"));
        }
    }
    let mut links = Vec::new();
    let mut departures = Vec::new();
    for &(id, _) in materials {
        let player = tx.game.object(id)?.owner;
        let ids = zones::group_move(
            tx,
            Movement {
                id,
                player,
                zone: Zone::Exile,
                bottom: false,
            },
            &before,
        )?;
        for &next in &ids {
            if !tx.game.object(next)?.token {
                links.push(next)
            }
        }
        if before.iter().any(|o| o.id == id) {
            departures.push((id, ids));
        }
    }
    zones::reconcile_control(tx, &before)?;
    for (id, ids) in departures {
        zones::departure(tx, &before, payer.actor, id, &ids)?;
    }
    links.sort_unstable();
    tx.game.stack[0].related = Some(fresh);
    tx.game.stack[0].related_components = links;
    Ok(())
}

fn assist(tx: &mut Tx, payer: &Payer<'_>, cost: (&[Id], &Profile)) -> Result<()> {
    let (members, profile) = cost;
    let actor = payer.actor;
    let source = payer.source;
    let (minimum, signal, rule) = match profile {
        Profile::Crew(n) => (*n, Some(Signal::Crews), "702.122b"),
        Profile::Saddle(n) => (*n, Some(Signal::Saddles), "702.171c"),
        Profile::Station if members.len() == 1 => (0, None, "702.184a"),
        _ => return Err(illegal("702.184a", "stationCount")),
    };
    let field = layers::evaluate(&tx.game)?;
    let mut seen = std::collections::BTreeSet::from([source]);
    let mut powers = Vec::new();
    let mut contributors = Vec::new();
    for &id in members {
        tx.spend()?;
        let o = field
            .iter()
            .find(|o| {
                o.id == id
                    && o.controller == Some(actor)
                    && o.front.types.contains(&Kind::Creature)
                    && !o.status.tapped
                    && seen.insert(id)
            })
            .ok_or_else(|| illegal(rule, "ineligibleContributor"))?;
        if signal == Some(Signal::Crews) && o.front.keywords.contains(&Keyword::CantCrew) {
            return Err(illegal("702.122d", "cantCrew"));
        }
        powers.push(o.front.power);
        contributors.push(o);
    }
    if signal.is_some() && !kernel::sufficient(&powers, minimum) {
        return Err(illegal(rule, "insufficientPower"));
    }
    for o in contributors {
        effects::permanents::change_orientation(tx, o, true)?;
    }
    let post = layers::evaluate(&tx.game)?;
    let mut occurrences = Vec::new();
    for &id in members {
        occurrences.push(Occurrence {
            event: Signal::BecomesTapped,
            actor,
            object: Some(id),
            related: Some(id),
        });
        if let Some(event) = signal {
            occurrences.push(Occurrence {
                event,
                actor,
                object: Some(id),
                related: Some(source),
            })
        }
    }
    settle::observe_batch(tx, &post, &occurrences)?;
    if signal.is_none() {
        let creature = members[0];
        tx.game.stack[0].effects.push(Effect::Active23 {
            instruction: Box::new(Work::Station {
                creature,
                power: powers[0],
            }),
        });
    }
    tx.emit(
        &[rule, "701.26a"],
        "contributorsTapped",
        json!({"members":members,"source":source,"powers":powers}),
    );
    Ok(())
}
