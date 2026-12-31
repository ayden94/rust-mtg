use super::*;

pub(super) fn delay(tx: &mut Tx, f: &Frame, (ids, exile): (&[Id], bool)) -> Result<()> {
    let event = if !exile && matches!(f.battle23, Some(Pending::Mobilize(_))) {
        Signal::EndStep
    } else {
        Signal::EndCombat
    };
    let effects = ids
        .iter()
        .map(|&id| {
            let subject = Subject::Object(id);
            if exile {
                Effect::Move {
                    subject,
                    zone: Zone::Exile,
                }
            } else {
                Effect::Sacrifice {
                    subject,
                    player: None,
                }
            }
        })
        .collect();
    triggers::schedule(
        tx,
        f,
        &triggers::Instruction::Next {
            trigger: Trigger {
                teams26: None,
                event,
                effects,
                condition: None,
                controlled: false,
                itself: false,
                into: None,
                target: None,
            },
            remember: None,
        },
    )
}

fn targets(game: &Game, only: Option<Seat>) -> Result<Vec<Target>> {
    let field = layers::evaluate(game)?;
    let mut options = Vec::new();
    for p in game.apnap().into_iter().filter(|&p| {
        game.opponents(game.active, p)
            && only.is_none_or(|s| p == s)
            && range::in_range(game, game.active, p)
            && seats26::adjacent(game, game.active, p)
    }) {
        options.push(Target::Player(p));
        for o in &field {
            if o.controller == Some(p) && o.front.types.contains(&Kind::Planeswalker)
                || only.is_none()
                    && o.status.protector == Some(p)
                    && o.front.types.contains(&Kind::Battle)
            {
                options.push(Target::Object(o.id));
            }
        }
    }
    Ok(options)
}

fn attacking(tx: &mut Tx, id: Id, defender: &Target) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    if !field.iter().any(|o| {
        o.id == id
            && o.controller.is_some_and(|s| tx.game.active_player(s))
            && o.front.types.contains(&Kind::Creature)
            && !o.front.types.contains(&Kind::Battle)
    }) {
        return Ok(());
    }
    let Some(seat) =
        combat::defender(&field, defender)?.filter(|&p| tx.game.opponents(tx.game.active, p))
    else {
        return Ok(());
    };
    if matches!(defender, Target::Object(_)) {
        tx.game.combat.defenders.insert(id, seat);
    }
    tx.game.combat.attacks.push(Attack {
        attacker: id,
        defender: defender.clone(),
        exert: false,
        battle23: None,
    });
    tx.emit(
        &["508.4", "508.4d"],
        "enteredAttacking",
        json!({"object":id,"defender":defender}),
    );
    Ok(())
}

pub(in crate::protocol::game) fn enter(tx: &mut Tx, f: &Frame, defender: &Target) -> Result<()> {
    let id = zones::relocate_with(
        tx,
        Movement {
            id: f.source,
            zone: Zone::Battlefield,
            player: f.controller,
            bottom: false,
        },
        |tx, id| {
            tx.game.object_mut(id)?.status.tapped = true;
            Ok(())
        },
    )?;
    if id != f.source {
        attacking(tx, id, defender)?;
    }
    Ok(())
}

fn tokens(
    tx: &mut Tx,
    f: &Frame,
    (face, defenders, exile): (&Face, Vec<Target>, bool),
) -> Result<()> {
    if defenders.is_empty() {
        return Ok(());
    }
    let mut ids = vec![];
    for _ in &defenders {
        if tx.game.objects.len() >= 4096 {
            return Err(capacity());
        }
        let id = zones::insert_token(tx, f.controller, face.clone())?;
        tx.game.object_mut(id)?.status.tapped = true;
        ids.push(id);
    }
    zones::prepare_batch(tx, &ids, 0)?;
    for (&id, target) in ids.iter().zip(&defenders) {
        attacking(tx, id, target)?;
    }
    zones::observe_entry(tx, &ids)?;
    delay(tx, f, (&ids, exile))
}

pub(super) fn myriad(tx: &mut Tx, f: &Frame, (defender, snapshot): (Seat, &Face)) -> Result<()> {
    let mut selected = vec![];
    for seat in tx.game.apnap() {
        if seat == defender || !tx.game.opponents(f.controller, seat) {
            continue;
        }
        let options = targets(&tx.game, Some(seat))?;
        let choices = std::iter::once(Value::Null)
            .chain(options.iter().map(|t| json!(t)))
            .collect();
        let index = tx.choose(f.controller, "702.116a", choices)?;
        if index != 0 {
            selected.push(options[index - 1].clone());
        }
    }
    if selected.is_empty() {
        return Ok(());
    }
    let face = if tx.game.objects.iter().any(|o| o.id == f.source) {
        layers::copiable(&tx.game, f.source)?
    } else {
        snapshot.clone()
    };
    let count = zones::creation_count(tx, f.controller, &face, 1)?;
    let defenders = selected
        .into_iter()
        .flat_map(|t| (0..count).map(move |_| t.clone()))
        .collect();
    tokens(tx, f, (&face, defenders, true))
}

pub(super) fn mobilize(tx: &mut Tx, f: &Frame, n: u16) -> Result<()> {
    let face = Face {
        name: "Warrior Token".into(),
        types: vec![Kind::Creature],
        subtypes: vec!["Warrior".into()],
        colors: vec![3],
        power: 1,
        toughness: 1,
        ..Face::default()
    };
    let count = zones::creation_count(tx, f.controller, &face, n)?;
    let options = targets(&tx.game, None)?;
    let mut defenders = vec![];
    for _ in 0..count {
        tx.spend()?;
        let index = tx.choose(
            f.controller,
            "508.4",
            options.iter().map(|t| json!(t)).collect(),
        )?;
        defenders.push(options[index].clone());
    }
    tokens(tx, f, (&face, defenders, false))
}
