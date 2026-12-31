use super::*;

pub(in crate::protocol::game) fn loyalty(o: &Object) -> u64 {
    let paid = o.status.price23.as_ref().map_or(0, |p| p.life_symbols);
    if o.front.spell.as_ref().is_some_and(|a| {
        a.price23
            .iter()
            .any(|k| matches!(k, Power::Compleated { .. }))
    }) {
        kernel::loyalty(o.front.loyalty, paid)
    } else {
        o.front.loyalty
    }
}

pub(in crate::protocol::game) fn entry_triggers(
    game: &Game,
    source: &Object,
    occurrence: &Occurrence,
) -> Result<Vec<Trigger>> {
    let mut result = Vec::new();
    if occurrence.event != Signal::Enters || occurrence.object != Some(source.id) {
        return Ok(result);
    }
    let (Some(paid), Some(spell)) = (&source.status.price23, &source.front.spell) else {
        return Ok(result);
    };
    for pick in &paid.picks {
        let mut effects = Vec::new();
        let mut target = None;
        let linked = match spell.price23.get(pick.index) {
            Some(Power::Squad { .. }) => {
                effects.push(instruction(Instruction::Squad(zones::TokenCopies::of(
                    game,
                    source.id,
                    pick.times.unwrap_or(1),
                )?)));
                None
            }
            Some(Power::Gift { gift, linked }) => {
                let player = pick
                    .player
                    .ok_or(Stop::InvalidState { reason: "giftSeat" })?;
                effects.push(instruction(Instruction::Give {
                    gift: *gift,
                    player,
                }));
                Some(linked)
            }
            Some(Power::Kicker { linked, .. } | Power::Bargain { linked }) => Some(linked),
            _ => None,
        };
        if let Some(clause) = linked {
            if clause.targets.len() > 1 {
                return Err(unsupported("603.3d", "linkedTriggerTargets"));
            }
            target = clause.targets.first().copied();
            effects.extend_from_slice(&clause.effects);
        }
        if !effects.is_empty() {
            result.push(Trigger {
                teams26: None,
                event: Signal::Enters,
                itself: true,
                controlled: false,
                target,
                into: None,
                condition: None,
                effects,
            });
        }
    }
    Ok(result)
}

fn give(tx: &mut Tx, frame: &Frame, (player, gift): (Seat, Gift)) -> Result<()> {
    let subject = Subject::Player(player);
    let effect = match gift {
        Gift::Card => Effect::Change {
            subject,
            kind: Change::Draw,
            amount: 1,
        },
        Gift::ExtraTurn => Effect::ExtraTurn { subject },
        Gift::Treasure => Effect::Special {
            instruction: Box::new(keywords::Instruction::CreateTreasure { subject }),
        },
        Gift::Food => Effect::Special {
            instruction: Box::new(keywords::Instruction::Create {
                subject,
                token: keywords::Predefined::Food,
            }),
        },
        Gift::Octopus | Gift::TappedFish => {
            let (ty, size) = if matches!(gift, Gift::Octopus) {
                ("Octopus", 8)
            } else {
                ("Fish", 1)
            };
            let face = Face {
                name: format!("{ty} Token"),
                types: vec![Kind::Creature],
                subtypes: vec![ty.to_owned()],
                colors: vec![1],
                power: size,
                toughness: size,
                ..Face::default()
            };
            if matches!(gift, Gift::TappedFish) {
                return zones::create_tapped(tx, player, face);
            }
            return zones::create_batch(tx, player, face, 1);
        }
    };
    effects::continue_branch(tx, frame, &[effect])
}

fn subjects(game: &Game, actor: Seat, group: TargetKind) -> Result<Vec<Subject>> {
    match group {
        TargetKind::Opponent | TargetKind::Player => Ok(game
            .apnap()
            .into_iter()
            .filter(|&s| {
                range::in_range(game, actor, s)
                    && (group == TargetKind::Player || game.opponents(actor, s))
            })
            .map(Subject::Player)
            .collect()),
        TargetKind::Any | TargetKind::Spell | TargetKind::GraveyardCard => {
            Err(unsupported("702.96b", "overloadGroup"))
        }
        _ => Ok(layers::evaluate(game)?
            .iter()
            .filter(|o| {
                range::reaches_object(game, actor, o)
                    && match group {
                        TargetKind::Permanent => true,
                        TargetKind::ControlledLand => {
                            o.controller == Some(actor) && o.front.types.contains(&Kind::Land)
                        }
                        TargetKind::CreaturePowerAtMost(n) => {
                            o.front.types.contains(&Kind::Creature) && o.front.power <= n
                        }
                        _ => o.front.types.contains(&Kind::Creature),
                    }
            })
            .map(|o| Subject::Object(o.id))
            .collect()),
    }
}

pub(in crate::protocol::game) fn resolve(
    tx: &mut Tx,
    frame: &Frame,
    action: &Instruction,
) -> Result<()> {
    match action {
        Instruction::Give { gift, player } => {
            if tx.game.live(*player) {
                give(tx, frame, (*player, *gift))?;
            }
            tx.emit(
                &["702.174b", "702.174c"],
                "gaveGift",
                json!({"player":player,"gift":gift}),
            );
            let field = layers::evaluate(&tx.game)?;
            settle::observe(
                tx,
                &field,
                Occurrence {
                    event: Signal::GaveGift,
                    actor: frame.controller,
                    object: Some(frame.source),
                    related: None,
                },
            )
        }
        Instruction::Squad(snapshot) => {
            let copies = if tx
                .game
                .objects
                .iter()
                .any(|o| o.id == frame.source && o.zone == Zone::Battlefield)
            {
                zones::TokenCopies::of(&tx.game, frame.source, snapshot.count)?
            } else {
                snapshot.clone()
            };
            copies.create(tx, frame.controller).map(|_| ())
        }
        Instruction::Each { group, action } => {
            for subject in subjects(&tx.game, frame.controller, *group)? {
                let effect = match *action {
                    Each::Change { kind, amount } => Effect::Change {
                        subject,
                        kind,
                        amount,
                    },
                    Each::Tap => Effect::Tap { subject },
                    Each::Untap => Effect::Untap { subject },
                    Each::Destroy => Effect::Destroy { subject },
                    Each::Move(zone) => Effect::Move { subject, zone },
                };
                effects::continue_branch(tx, frame, &[effect])?;
            }
            Ok(())
        }
    }
}
