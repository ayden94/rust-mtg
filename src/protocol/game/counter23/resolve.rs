use super::*;

fn return_card(tx: &mut Tx, f: &Frame, counter: Change) -> Result<()> {
    if !f.related_components.is_empty() {
        return Err(unsupported("731.3c", "multipleKeywordReturns"));
    }
    let Some(card) = tx
        .game
        .objects
        .iter()
        .find(|o| Some(o.id) == f.related && !o.token && o.zone == Zone::Graveyard)
    else {
        return Ok(());
    };
    let movement = Movement {
        id: card.id,
        player: card.owner,
        zone: Zone::Battlefield,
        bottom: false,
    };
    zones::relocate_with(tx, movement, |tx, id| {
        mechanics::change(tx, f, Target::Object(id), counter, 1)
    })?;
    Ok(())
}

fn fabricate(tx: &mut Tx, f: &Frame, n: u16) -> Result<()> {
    if tx
        .game
        .objects
        .iter()
        .any(|o| o.id == f.source && o.zone == Zone::Battlefield)
        && yes(tx, f.controller, "702.123a")?
    {
        return mechanics::change(tx, f, Target::Object(f.source), Change::Plus, n.into());
    }
    zones::create_batch(
        tx,
        f.controller,
        Face {
            name: "Servo Token".into(),
            types: vec![Kind::Artifact, Kind::Creature],
            subtypes: vec!["Servo".into()],
            power: 1,
            toughness: 1,
            ..Face::default()
        },
        n,
    )
}

fn sacrifice(tx: &mut Tx, f: &Frame, o: &Object) -> Result<()> {
    if o.controller == Some(f.controller) {
        tx.emit(&["701.21a"], "sacrificed", json!({"object":o.id}));
        zones::sacrifice(tx, o.id)?;
    }
    Ok(())
}

pub(in crate::protocol::game) fn resolve(tx: &mut Tx, f: &Frame, pending: &Pending) -> Result<()> {
    use Pending::*;
    let field = layers::evaluate(&tx.game)?;
    let source = field.iter().find(|o| o.id == f.source);
    let other = field.iter().find(|o| Some(o.id) == f.related);
    let plus = |tx: &mut Tx, id, n| mechanics::change(tx, f, Target::Object(id), Change::Plus, n);
    match pending {
        Persist => return return_card(tx, f, Change::Minus),
        Undying => return return_card(tx, f, Change::Plus),
        Fabricate(n) => return fabricate(tx, f, *n),
        Ravenous => return mechanics::change(tx, f, Target::Player(f.controller), Change::Draw, 1),
        Chapter(_) | Tribute => return Ok(()),
        Modular(n) | Backup { n, .. } => {
            let Some(Target::Object(id)) = effects::subject(&tx.game, f, &Subject::Target(0))?
            else {
                return Ok(());
            };
            if matches!(pending, Modular(_)) && !yes(tx, f.controller, "702.43a")? {
                return Ok(());
            }
            plus(tx, id, *n)?;
            if let Backup { below, .. } = pending {
                if id != f.source && !below.is_empty() {
                    let changes = below.iter().copied().map(Modification::Grant).collect();
                    effects::modify_many(tx, id, changes)?;
                    tx.game.layers.last_mut().ok_or_else(capacity)?.until_end = true;
                }
            }
        }
        Cumulative(cost) | Echo(cost) => {
            if let Some(o) = source {
                if !upkeep::pay(tx, f, cost, matches!(pending, Cumulative(_)))? {
                    sacrifice(tx, f, o)?;
                }
            }
        }
        Fade => {
            if let Some(o) = source {
                if o.status.counter23.fade == 0 {
                    sacrifice(tx, f, o)?;
                } else {
                    tx.game.object_mut(o.id)?.status.counter23.fade -= 1;
                    tx.emit(&["702.32a"], "fadeRemoved", json!({"object":o.id}));
                }
            }
        }
        RemoveTime => {
            if source.is_some() {
                remove_time(tx, f.source)?;
            }
        }
        Vanish => {
            if let Some(o) = source {
                sacrifice(tx, f, o)?;
            }
        }
        Graft => {
            if let (Some(o), Some(target)) = (source, other) {
                if o.status.plus > 0 && yes(tx, f.controller, "702.58a")? {
                    tx.game.object_mut(o.id)?.status.plus -= 1;
                    plus(tx, target.id, 1)?;
                    tx.emit(
                        &["702.58a", "122.5"],
                        "grafted",
                        json!({"source":o.id,"object":target.id}),
                    );
                }
            }
        }
        Evolve { departed } => {
            if let Some(o) = source {
                if observe::evolves(o, other.and_then(observe::stats).or(*departed)) {
                    plus(tx, o.id, 1)?;
                    if tx.game.object(o.id)?.status.plus > o.status.plus {
                        tx.emit(&["702.100b"], "evolved", json!({"object":o.id}));
                    }
                }
            }
        }
        Increment(spent) => {
            if let Some(o) = source {
                if observe::stats(o).is_some_and(|(p, t)| kernel::increment(*spent, p, t)) {
                    plus(tx, o.id, 1)?;
                }
            }
        }
    }
    Ok(())
}
