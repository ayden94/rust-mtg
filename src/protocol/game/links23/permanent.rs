use super::*;

fn creature(types: &[&str], colors: Vec<u8>, size: i64) -> Face {
    Face {
        name: format!("{} Token", types.join(" ")),
        subtypes: types.iter().map(|s| (*s).to_owned()).collect(),
        types: vec![Kind::Creature],
        colors,
        power: size,
        toughness: size,
        ..Face::default()
    }
}
pub(super) fn spirit() -> Face {
    Face {
        keywords: vec![Keyword::Flying],
        ..creature(&["Spirit"], vec![0, 2], 1)
    }
}

pub(super) fn equip(tx: &mut Tx, frame: &Frame, token: Token) -> Result<()> {
    let (rule, face) = match token {
        Token::Germ => ("702.92a", creature(&["Phyrexian", "Germ"], vec![2], 0)),
        Token::Rebel => ("702.163a", creature(&["Rebel"], vec![3], 2)),
        Token::Hero => ("702.182a", creature(&["Hero"], vec![], 1)),
    };
    let start = tx.game.next_id;
    zones::create(tx, frame.controller, face)?;
    if !tx
        .game
        .objects
        .iter()
        .any(|o| o.id == frame.source && o.zone == Zone::Battlefield)
    {
        return Ok(());
    }
    let ids: Vec<_> = tx
        .game
        .objects
        .iter()
        .filter(|o| o.id >= start && o.token && o.zone == Zone::Battlefield)
        .map(|o| o.id)
        .collect();
    if !ids.is_empty() {
        let i = tx.choose(
            frame.controller,
            rule,
            ids.iter().map(|id| json!(id)).collect(),
        )?;
        attachments::attach(tx, frame.source, attachments::Host::Object(ids[i]))?;
    }
    Ok(())
}

fn optional(tx: &mut Tx, seat: Seat, rule: &'static str, ids: &[Id]) -> Result<Option<Id>> {
    let pick = tx.choose(
        seat,
        rule,
        std::iter::once(Value::Null)
            .chain(ids.iter().map(|id| json!(id)))
            .collect(),
    )?;
    Ok(pick.checked_sub(1).and_then(|i| ids.get(i).copied()))
}

pub(super) fn exploit(tx: &mut Tx, frame: &Frame) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let ids: Vec<_> = field
        .iter()
        .filter(|o| {
            o.controller == Some(frame.controller) && o.front.types.contains(&Kind::Creature)
        })
        .map(|o| o.id)
        .collect();
    if let Some(id) = optional(tx, frame.controller, "702.110a", &ids)? {
        let source = field.iter().find(|o| o.id == frame.source);
        let new = zones::sacrifice(tx, id)?;
        if new != id {
            tx.emit(
                &["702.110b"],
                "exploited",
                json!({"source":frame.source,"creature":id}),
            );
            let event = Occurrence {
                event: Signal::Exploited,
                actor: frame.controller,
                object: Some(frame.source),
                related: Some(new),
            };
            if let Some(source) = source {
                for p in &source.front.links23 {
                    if let Profile::Exploit { effects } = p {
                        if !effects.is_empty() {
                            enqueue(tx, source, &event, None, effects.clone())?;
                        }
                    }
                }
            }
            settle::observe(tx, &field, event)?;
        }
    }
    Ok(())
}

pub(super) fn champion(tx: &mut Tx, frame: &Frame, slot: usize, selector: &Selector) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let ids: Vec<_> = field
        .iter()
        .filter(|o| {
            o.id != frame.source
                && o.controller == Some(frame.controller)
                && layers::selects(selector, o)
        })
        .map(|o| o.id)
        .collect();
    if let Some(id) = optional(tx, frame.controller, "702.72a", &ids)? {
        let o = tx.game.object(id)?;
        if o.status.merged.is_some() || o.status.melded.is_some() {
            return Err(unsupported("607.3", "multipleChampionSuccessors"));
        }
        let new = move_to(tx, id, Zone::Exile)?;
        if new != id && tx.game.object(new)?.zone == Zone::Exile {
            tx.game.object_mut(new)?.status.links23 = Some(Link::Championed {
                source: frame.source,
                slot,
            });
        }
    } else if field
        .iter()
        .any(|o| o.id == frame.source && o.controller == Some(frame.controller))
    {
        zones::sacrifice(tx, frame.source)?;
    }
    Ok(())
}

pub(super) fn can_pair(a: &Object, b: &Object, seat: Seat) -> bool {
    crate::judge_links23::eligible_pair(
        a.id,
        b.id,
        seat,
        a.controller,
        b.controller,
        a.front.types.contains(&Kind::Creature) && b.front.types.contains(&Kind::Creature),
        a.status.links23.is_none() && b.status.links23.is_none(),
    )
}
pub(super) fn pair(tx: &mut Tx, frame: &Frame, entrant: Id) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    let Some(a) = field.iter().find(|o| o.id == frame.source) else {
        return Ok(());
    };
    let ids: Vec<_> = field
        .iter()
        .filter(|b| (entrant == a.id || entrant == b.id) && can_pair(a, b, frame.controller))
        .map(|o| o.id)
        .collect();
    if let Some(id) = optional(tx, frame.controller, "702.95a", &ids)? {
        for (one, partner) in [(a.id, id), (id, a.id)] {
            tx.game.object_mut(one)?.status.links23 = Some(Link::Paired {
                partner,
                controller: frame.controller,
            });
        }
        tx.emit(&["702.95a"], "paired", json!({"source":a.id,"partner":id}));
    }
    Ok(())
}
pub(in crate::protocol::game) fn pair_cleanup(tx: &mut Tx, field: &[Object]) -> Result<()> {
    super::library::retain_viewers(&mut tx.game, field);
    for a in field {
        if let Some(Link::Paired {
            partner,
            controller,
        }) = a.status.links23
        {
            if !field.iter().any(|b| {
                b.id == partner
                    && b.status.links23
                        == Some(Link::Paired {
                            partner: a.id,
                            controller,
                        })
                    && crate::judge_links23::eligible_pair(
                        a.id,
                        b.id,
                        controller,
                        a.controller,
                        b.controller,
                        a.front.types.contains(&Kind::Creature)
                            && b.front.types.contains(&Kind::Creature),
                        true,
                    )
            }) {
                tx.game.object_mut(a.id)?.status.links23 = None;
                tx.emit(
                    &["702.95e"],
                    "unpaired",
                    json!({"object":a.id,"partner":partner}),
                );
            }
        }
    }
    Ok(())
}

pub(in crate::protocol::game) fn bestow_face(face: &mut Face) {
    face.types = vec![Kind::Enchantment];
    face.subtypes = vec!["Aura".to_owned()];
    face.enchant = Some(attachments::Enchant::Creature);
}
