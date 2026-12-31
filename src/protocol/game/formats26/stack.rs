use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Walk {},
    Motion {},
    Abandon {
        card: Id,
    },
    UntilWalk {
        selector: Selector,
        power: i64,
        toughness: i64,
    },
}

fn take(game: &mut Game) -> Result<Box<State>> {
    game.formats26
        .take()
        .ok_or_else(|| illegal("408.1", "missingFormat"))
}

pub(in crate::protocol::game) fn roll(
    tx: &mut Tx,
    actor: Seat,
    result: Die,
    payment: Option<Mana>,
) -> Result<()> {
    let mut state = take(&mut tx.game)?;
    let State::Supplement(s) = state.as_mut() else {
        return Err(illegal("901.9", "notPlanechase"));
    };
    if !matches!(s.format, Format::Planechase { .. }) {
        return Err(illegal("901.9", "notPlanechase"));
    }
    formats::planar::apply(
        tx,
        &mut s.format,
        actor,
        Procedure::Roll { result, payment },
    )?;
    match result {
        Die::Blank => (),
        Die::Chaos => {
            for card in s.exposed().filter(|c| c.card_type == CardType::Plane) {
                s.trigger(tx, card.id, card.card_type)?;
            }
        }
        Die::Planeswalker => {
            if let Format::Planechase { walk_trigger, .. } = &mut s.format {
                *walk_trigger = None;
            }
            variant22::queue(
                tx,
                actor,
                0,
                vec![Effect::Formats26 {
                    instruction: Box::new(Instruction::Walk {}),
                }],
                "901.8",
            );
        }
    }
    tx.game.formats26 = Some(state);
    Ok(())
}

fn walk(tx: &mut Tx, s: &mut Supplement, actor: Seat) -> Result<()> {
    if !matches!(s.format, Format::Planechase { .. }) {
        return Err(illegal("701.31a", "notPlanechase"));
    }
    if s.controller(&tx.game)? != actor {
        tx.emit(&["701.31a"], "cannotPlaneswalk", json!({"player":actor}));
        return Ok(());
    }
    formats::planar::apply(tx, &mut s.format, actor, Procedure::EffectWalk {})?;
    tx.game.layers.retain(|l| !s.until_walk.contains(&l.id));
    tx.emit(
        &["901.11"],
        "walkDurationsEnded",
        json!({"layers":s.until_walk}),
    );
    s.until_walk.clear();
    s.refresh(tx)?;
    for c in s.exposed().filter(|c| c.card_type == CardType::Phenomenon) {
        s.trigger(tx, c.id, c.card_type)?;
    }
    Ok(())
}

fn motion(tx: &mut Tx, s: &mut Supplement, procedure: Procedure) -> Result<()> {
    let actor = s.controller(&tx.game)?;
    let Format::Archenemy { deck, .. } = &s.format else {
        return Err(illegal("701.32a", "notArchenemy"));
    };
    let top = deck.front().map(|c| (c.id, c.card_type));
    formats::schemes::apply(tx, &mut s.format, actor, procedure)?;
    if let Some((id, ty)) = top {
        s.refresh(tx)?;
        s.trigger(tx, id, ty)?;
    }
    Ok(())
}

pub(in crate::protocol::game) fn begin_main(tx: &mut Tx, actor: Seat) -> Result<()> {
    if let Some(State::Supplement(s)) = tx.game.formats26.as_deref() {
        if matches!(s.format,Format::Archenemy { archenemy,.. } if archenemy == actor) {
            let mut state = take(&mut tx.game)?;
            if let State::Supplement(s) = state.as_mut() {
                motion(tx, s, Procedure::BeginPrecombatMain {})?;
            }
            tx.game.formats26 = Some(state);
        }
    }
    Ok(())
}

pub(in crate::protocol::game) fn apply(
    tx: &mut Tx,
    frame: &Frame,
    instruction: &Instruction,
) -> Result<()> {
    if let Instruction::UntilWalk {
        selector,
        power,
        toughness,
    } = instruction
    {
        if !matches!(
            tx.game.formats26.as_deref(),
            Some(State::Supplement(Supplement {
                format: Format::Planechase { .. },
                ..
            }))
        ) {
            return Err(illegal("901.11", "notPlanechase"));
        }
        let field = layers::evaluate(&tx.game)?;
        let first = tx.game.layers.len();
        for o in field.iter().filter(|o| layers::selects(selector, o)) {
            effects::modify(
                tx,
                o.id,
                Modification::Adjust {
                    power: *power,
                    toughness: *toughness,
                },
            )?;
        }
        if let Some(State::Supplement(s)) = tx.game.formats26.as_deref_mut() {
            s.until_walk
                .extend(tx.game.layers[first..].iter().map(|l| l.id));
        }
        return Ok(());
    }
    let mut state = take(&mut tx.game)?;
    let State::Supplement(s) = state.as_mut() else {
        return Err(illegal("408.1", "missingSupplement"));
    };
    match instruction {
        Instruction::Walk {} => walk(tx, s, frame.controller)?,
        Instruction::Motion {} => {
            if frame.controller != s.controller(&tx.game)? {
                return Err(illegal("701.32a", "notArchenemy"));
            }
            motion(tx, s, Procedure::SetInMotion { cards: vec![None] })?;
        }
        Instruction::Abandon { card } => {
            if !matches!(s.format, Format::Archenemy { .. }) {
                return Err(illegal("701.33a", "notArchenemy"));
            }
            formats::schemes::apply(
                tx,
                &mut s.format,
                frame.controller,
                Procedure::Abandon { card: *card },
            )?;
            s.refresh(tx)?;
        }
        Instruction::UntilWalk { .. } => return Err(invalid("durationDispatch")),
    }
    tx.game.formats26 = Some(state);
    Ok(())
}

pub(in crate::protocol::game) fn pending(game: &Game) -> Result<bool> {
    let Some(State::Supplement(s)) = game.formats26.as_deref() else {
        return Ok(false);
    };
    let sources: Vec<_> = game
        .stack
        .iter()
        .chain(&game.waiting)
        .filter(|f| {
            !f.spell
                && (s.active.iter().any(|a| a.source == f.source) || s.retired.contains(&f.source))
        })
        .map(|f| f.source)
        .collect();
    for card in s.exposed() {
        let scope = match card.card_type {
            CardType::OngoingScheme | CardType::Plane => continue,
            CardType::Scheme => None,
            CardType::Phenomenon => Some(s.exposure(card.id)?.source),
        };
        if !kernel::held(&sources, scope) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(in crate::protocol::game) fn cleanup(tx: &mut Tx) -> Result<()> {
    let mut state = take(&mut tx.game)?;
    let State::Supplement(s) = state.as_mut() else {
        return Err(invalid("supplementSba"));
    };
    let actor = s.controller(&tx.game)?;
    match &s.format {
        Format::Planechase { .. } => walk(tx, s, actor)?,
        Format::Archenemy { .. } => {
            let mut cards: Vec<_> = s
                .exposed()
                .filter(|c| c.card_type == CardType::Scheme)
                .map(|c| c.id)
                .collect();
            let Format::Archenemy {
                deck,
                exposed,
                face_up_in_deck,
                ..
            } = &mut s.format
            else {
                return Err(invalid("schemeSba"));
            };
            let mut bottomed = Vec::new();
            while !cards.is_empty() {
                tx.spend()?;
                let i = tx.choose(actor, "101.4c", cards.iter().map(|c| json!(c)).collect())?;
                let id = cards.remove(i);
                formats::schemes::bottom(id, deck, exposed, face_up_in_deck)?;
                bottomed.push(id);
            }
            s.refresh(tx)?;
            tx.emit(
                &["314.6", "704.6e", "904.10"],
                "schemeCheck",
                json!({"bottomed":bottomed}),
            );
        }
    }
    tx.game.formats26 = Some(state);
    Ok(())
}
