use super::*;

pub(super) fn spell_frame<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> std::result::Result<Frame, D::Error> {
    let f = Frame::deserialize(input)?;
    if !f.spell
        || f.cast23.is_some()
        || f.counter23.is_some()
        || f.battle23
            .as_ref()
            .is_some_and(|pending| !matches!(pending, battle23::Pending::Sneak(_)))
    {
        return Err(serde::de::Error::custom(
            "expected a spell frame without a trigger payload",
        ));
    }
    Ok(f)
}

pub(super) fn snapshot(game: &Game, f: &Frame) -> Result<Spell> {
    let o = game.object(f.source)?;
    if o.back.is_some() || o.split.is_some() || o.status.mutating || o.status.face_down {
        return Err(unsupported("707.10", "keywordCopyFaces"));
    }
    Ok(Spell {
        frame: f.clone(),
        face: o.status.copy.as_deref().unwrap_or(&o.front).clone(),
        offspring: o.status.offspring_paid.clone(),
        price_choices: o
            .status
            .price23
            .as_ref()
            .and_then(price23::Paid::copied_choices),
        impending: o
            .stack_face()
            .counter23
            .iter()
            .any(|p| matches!(p, counter23::Profile::Impending { .. }))
            .then(|| {
                o.status
                    .counter23
                    .impending
                    .map_or(ImpendingChoice::Regular, ImpendingChoice::Alternative)
            }),
    })
}

fn make(tx: &mut Tx, actor: Seat, face: Face, zone: Zone) -> Result<Id> {
    let id = zones::synthetic_id(tx)?;
    tx.game.objects.insert(
        0,
        Object {
            id,
            card: id,
            owner: actor,
            zone,
            controller: (zone == Zone::Stack).then_some(actor),
            front: face,
            status: Permanent {
                spell_copy: true,
                timestamp: zones::timestamp(&tx.game, id)?,
                ..Permanent::default()
            },
            meld: None,
            modal: false,
            split: None,
            back: None,
            token: false,
            commander: false,
        },
    );
    Ok(id)
}

pub(super) fn put(tx: &mut Tx, actor: Seat, s: &Spell) -> Result<()> {
    let original = s.frame.source;
    let mut f = tx
        .game
        .stack
        .iter()
        .find(|f| f.spell && f.source == original)
        .unwrap_or(&s.frame)
        .clone();
    if !f.target_groups.is_empty() && f.target_group_ids.is_empty() {
        return Err(unsupported("115.3", "missingTargetGroupIds"));
    }
    let id = make(tx, actor, s.face.clone(), Zone::Stack)?;
    let status = &mut tx.game.object_mut(id)?.status;
    status.offspring_paid.clone_from(&s.offspring);
    status.price23 = s
        .price_choices
        .as_ref()
        .and_then(price23::Paid::copied_choices);
    for profile in &s.face.counter23 {
        match profile {
            counter23::Profile::Ravenous => status.counter23.x = f.announced_x.unwrap_or(0),
            counter23::Profile::Impending { .. } => {
                status.counter23.impending = match s.impending {
                    Some(ImpendingChoice::Regular) => None,
                    Some(ImpendingChoice::Alternative(i)) => Some(i),
                    None => return Err(unsupported("707.10", "missingImpendingChoice")),
                };
            }
            _ => {}
        }
    }
    f.source = id;
    f.controller = actor;
    f.last_controller = Some(actor);
    f.last_known = Some(Box::new(s.face.clone()));
    f.ward_key = None;
    f.resolved_targets = None;
    for i in 0..f.targets.len() {
        let mut options = vec![f.targets[i].clone()];
        let kind = f.target_groups.get(i).copied().unwrap_or(f.target_kind);
        for cand in tx
            .game
            .apnap()
            .into_iter()
            .map(Target::Player)
            .chain(tx.game.objects.iter().map(|o| Target::Object(o.id)))
        {
            if cand != Target::Object(id)
                && !options.contains(&cand)
                && !f.targets[..i].iter().enumerate().any(|(j, t)| {
                    f.target_group_ids.get(i) == f.target_group_ids.get(j) && *t == cand
                })
                && effects::legal(&tx.game, &f, &cand, kind)?
            {
                options.push(cand);
            }
        }
        let pick = tx.choose(actor, "707.10c", options.iter().map(|t| json!(t)).collect())?;
        f.targets[i] = options.swap_remove(pick);
        if f.targets[..i].iter().enumerate().any(|(j, t)| {
            *t == f.targets[i] && f.target_group_ids.get(i) == f.target_group_ids.get(j)
        }) {
            return Err(illegal("115.3", "duplicateGroupTarget"));
        }
    }
    hidden22::ward_targets(tx, &mut f, &[])?;
    tx.game.stack.insert(0, f);
    tx.emit(
        &["707.10"],
        "spellCopied",
        json!({"original":original,"source":id,"controller":actor}),
    );
    Ok(())
}

pub(super) fn demonstrate(tx: &mut Tx, actor: Seat, s: &Spell) -> Result<()> {
    if tx.choose(actor, "702.144a", vec![json!("decline"), json!("copy")])? == 0 {
        return Ok(());
    }
    put(tx, actor, s)?;
    let others: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|&p| tx.game.opponents(actor, p) && range::in_range(&tx.game, actor, p))
        .collect();
    if !others.is_empty() {
        let i = tx.choose(actor, "702.144a", others.iter().map(|p| json!(p)).collect())?;
        put(tx, others[i], s)?;
    }
    Ok(())
}

pub(super) fn cast_card_copy(
    tx: &mut Tx,
    actor: Seat,
    face: &Face,
    rule: &'static str,
) -> Result<()> {
    if tx.game.player(actor)?.cant_cast || split_second(&tx.game)? {
        return Ok(());
    }
    if tx.choose(actor, rule, vec![json!("decline"), json!("copyAndCast")])? == 1 {
        let id = make(tx, actor, face.clone(), Zone::Exile)?;
        library::free_cast(tx, actor, id)?;
    }
    Ok(())
}

pub(in crate::protocol::game) fn resolved(tx: &mut Tx, f: &Frame) -> Result<()> {
    let face = f.last_known.as_deref().ok_or(Stop::InvalidState {
        reason: "spellFace",
    })?;
    let first = !face.name.is_empty()
        && tx
            .game
            .cast23
            .resolved
            .insert((f.controller, face.name.clone()));
    for k in &face.cast23 {
        match k {
            KeywordAbility::Epic => {
                let mut s = snapshot(&tx.game, f)?;
                s.face.cast23.retain(|k| !matches!(k, KeywordAbility::Epic));
                tx.game.player_mut(f.controller)?.cant_cast = true;
                tx.game
                    .cast23
                    .recurring
                    .push((f.source, f.controller, Triggered::Epic(s)));
                tx.emit(&["702.50a"], "epic", json!({"player":f.controller}));
            }
            KeywordAbility::Paradigm => {
                if first {
                    tx.game.cast23.recurring.push((
                        f.source,
                        f.controller,
                        Triggered::Paradigm(face.clone()),
                    ));
                }
                if tx
                    .game
                    .objects
                    .iter()
                    .any(|o| o.id == f.source && o.zone == Zone::Stack)
                {
                    exile(tx, f.source, f.controller)?;
                }
                tx.emit(&["702.192a"], "paradigm", json!({"first":first}));
            }
            KeywordAbility::Cipher => permanent::encode(tx, f)?,
            _ => {}
        }
    }
    Ok(())
}

pub(super) fn exile(tx: &mut Tx, id: Id, actor: Seat) -> Result<Id> {
    zones::relocate(
        tx,
        Movement {
            id,
            zone: Zone::Exile,
            player: actor,
            bottom: false,
        },
    )
}

pub(in crate::protocol::game) fn step(tx: &mut Tx, step: Step) -> Result<()> {
    if !matches!(step, Step::Upkeep | Step::PrecombatMain) {
        return Ok(());
    }
    let actor = tx.game.active;
    for (source, p, t) in tx.game.cast23.recurring.clone() {
        if p == actor
            && matches!(
                (&t, step),
                (Triggered::Epic(_), Step::Upkeep) | (Triggered::Paradigm(_), Step::PrecombatMain)
            )
        {
            tx.spend()?;
            enqueue(tx, source, actor, t);
        }
    }
    Ok(())
}
