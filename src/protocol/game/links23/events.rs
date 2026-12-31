use super::*;

fn instruction(instruction: Instruction) -> Vec<Effect> {
    vec![Effect::Links23 {
        instruction: Box::new(instruction),
    }]
}

pub(super) fn enqueue(
    tx: &mut Tx,
    source: &Object,
    event: &Occurrence,
    target: Option<TargetKind>,
    effects: Vec<Effect>,
) -> Result<()> {
    let trigger = Trigger {
        teams26: None,
        event: event.event,
        itself: false,
        controlled: false,
        target,
        into: None,
        condition: None,
        effects,
    };
    settle::enqueue(
        tx,
        source,
        source.controller.unwrap_or(source.owner),
        event,
        &trigger,
    )
}

pub(in crate::protocol::game) fn observe(
    tx: &mut Tx,
    field: &[Object],
    event: &Occurrence,
    batch: &[Occurrence],
) -> Result<()> {
    let Some(id) = event.object else {
        return Ok(());
    };
    if !matches!(event.event, Signal::Enters | Signal::Dies | Signal::Leaves) {
        return Ok(());
    }
    let Some(subject) = field.iter().find(|o| o.id == id) else {
        return Ok(());
    };
    for source in field {
        for (slot, profile) in source.front.links23.iter().enumerate() {
            tx.spend()?;
            let own = source.id == id;
            let mut target = None;
            let effects = match (profile, event.event) {
                (Profile::Soulshift { limit }, Signal::Dies) if own => {
                    target = Some(TargetKind::OwnSpiritAtMost(*limit));
                    vec![Effect::Optional {
                        effects: vec![Effect::Move {
                            subject: Subject::Target(0),
                            zone: Zone::Hand,
                        }],
                    }]
                }
                (Profile::Afterlife { count }, Signal::Dies) if own => vec![Effect::Token {
                    subject: Subject::Controller,
                    count: *count,
                    face: Box::new(permanent::spirit()),
                }],
                (Profile::Haunt { .. }, Signal::Dies) if own => {
                    target = Some(TargetKind::Creature);
                    instruction(Instruction::Haunt)
                }
                (Profile::Champion { selector }, Signal::Enters) if own => {
                    instruction(Instruction::Champion {
                        slot,
                        selector: selector.clone(),
                    })
                }
                (Profile::Champion { .. }, Signal::Leaves) if own => {
                    instruction(Instruction::ReturnChampion { slot })
                }
                (Profile::Hideaway { count }, Signal::Enters) if own => {
                    instruction(Instruction::Hideaway { count: *count })
                }
                (Profile::Exploit { .. }, Signal::Enters) if own => {
                    instruction(Instruction::Exploit)
                }
                (Profile::LivingWeapon, Signal::Enters) if own => {
                    instruction(Instruction::Equipment { token: Token::Germ })
                }
                (Profile::ForMirrodin, Signal::Enters) if own => {
                    instruction(Instruction::Equipment {
                        token: Token::Rebel,
                    })
                }
                (Profile::JobSelect, Signal::Enters) if own => {
                    instruction(Instruction::Equipment { token: Token::Hero })
                }
                (Profile::Soulbond, Signal::Enters)
                    if field.iter().any(|other| {
                        (own || other.id == id)
                            && permanent::can_pair(
                                source,
                                other,
                                source.controller.unwrap_or(source.owner),
                            )
                    }) =>
                {
                    instruction(Instruction::Soulbond { entrant: id })
                }
                _ => continue,
            };
            if tx.game.range.is_some() {
                return Err(unsupported("801.7", "links23EventRange"));
            }
            enqueue(tx, source, event, target, effects)?;
            tx.emit(
                &[profile.rule()],
                "keywordTriggered",
                json!({"source":source.id,"slot":slot}),
            );
        }
    }
    if event.event != Signal::Dies {
        return Ok(());
    }
    let mut extra = Vec::new();
    for o in &tx.game.objects {
        if o.token || o.status.face_down {
            continue;
        }
        for profile in &o.front.links23 {
            let effects = match profile {
                Profile::Haunt { effects }
                    if o.zone == Zone::Exile
                        && o.status.links23 == Some(Link::Haunted { host: id })
                        && !effects.is_empty() =>
                {
                    effects.clone()
                }
                Profile::Recover {
                    required,
                    generic,
                    life,
                } if o.zone == Zone::Graveyard
                    && o.owner == subject.owner
                    && subject.front.types.contains(&Kind::Creature)
                    && !batch
                        .iter()
                        .any(|e| e.event == Signal::Dies && e.related == Some(o.id)) =>
                {
                    instruction(Instruction::Recover {
                        required: *required,
                        generic: *generic,
                        life: *life,
                    })
                }
                _ => continue,
            };
            extra.push((o.clone(), effects, profile.rule()));
        }
    }
    for (o, effects, rule) in extra {
        if tx.game.range.is_some() {
            return Err(unsupported("801.7", "links23EventRange"));
        }
        enqueue(tx, &o, event, None, effects)?;
        tx.emit(&[rule], "keywordTriggered", json!({"source":o.id}));
    }
    Ok(())
}

pub(in crate::protocol::game) fn spell_haunt(tx: &mut Tx, source: &Object, next: Id) -> Result<()> {
    if tx.game.range.is_some() {
        return Err(unsupported("801.7", "links23EventRange"));
    }
    for profile in &source.stack_face().links23 {
        if matches!(profile, Profile::Haunt { .. }) {
            let event = Occurrence {
                event: Signal::ResolvedToGraveyard,
                actor: source.controller.unwrap_or(source.owner),
                object: Some(source.id),
                related: Some(next),
            };
            enqueue(
                tx,
                source,
                &event,
                Some(TargetKind::Creature),
                instruction(Instruction::Haunt),
            )?;
            tx.emit(
                &["702.55a"],
                "keywordTriggered",
                json!({"source":source.id}),
            );
        }
    }
    Ok(())
}
