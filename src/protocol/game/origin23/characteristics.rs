use super::*;

pub(in crate::protocol::game) fn masked(disguise: bool) -> Face {
    Face {
        types: vec![Kind::Creature],
        power: 2,
        toughness: 2,
        keywords: if disguise {
            vec![Keyword::WardTwo]
        } else {
            Vec::new()
        },
        ..Face::default()
    }
}

pub(in crate::protocol::game) fn prototype(face: &mut Face) -> Result<()> {
    let Some(Profile::Prototype {
        cost,
        power,
        toughness,
    }) = face.origin23.as_deref()
    else {
        return Err(Stop::InvalidState {
            reason: "prototypeFace",
        });
    };
    face.power = *power;
    face.toughness = *toughness;
    face.mana_cost = Some(cost.clone());
    face.mana_value = cost
        .required
        .iter()
        .try_fold(cost.generic, |v, n| v.checked_add(*n))
        .ok_or_else(capacity)?;
    for lane in 0..5u8 {
        if cost.required[usize::from(lane)] > 0 && !face.colors.contains(&lane) {
            face.colors.push(lane);
        }
    }
    face.spell.get_or_insert_default().cost = Some(Cost {
        required: cost.required,
        generic: cost.generic,
        ..Cost::default()
    });
    Ok(())
}

pub(super) fn harmonize(tx: &Tx, payment: (Seat, &Proposal), reduction: u64) -> Result<u64> {
    let (actor, p) = payment;
    let id = p
        .special_objects
        .first()
        .ok_or_else(|| illegal("702.180b", "missingCreature"))?;
    let creature = layers::evaluate(&tx.game)?
        .into_iter()
        .find(|o| {
            o.id == *id
                && o.controller == Some(actor)
                && !o.status.tapped
                && o.front.types.contains(&Kind::Creature)
        })
        .ok_or_else(|| illegal("702.180b", "harmonizeCreature"))?;
    kernel::harmonize(reduction, creature.front.power).ok_or_else(capacity)
}

fn fixed(face: &Face) -> Result<Ability> {
    let mut spell = face.spell.clone().unwrap_or_default();
    if spell.min_targets != 0
        || spell.max_targets != 0
        || spell.selection.is_some()
        || spell.variable
        || !spell.modes.is_empty()
        || spell.divide.is_some()
        || !spell.additional.is_empty()
        || !spell.alternatives.is_empty()
        || spell.increase != 0
        || spell.reduction != 0
        || spell.minimum != 0
    {
        return Err(unsupported("702.102d", "complexFusedHalf"));
    }
    if spell.cost.is_none() {
        spell.cost = face.mana_cost.as_ref().map(|c| Cost {
            generic: c.generic,
            required: c.required,
            ..Cost::default()
        });
    }
    Ok(spell)
}

pub(in crate::protocol::game) fn fuse(card: &Object) -> Result<Face> {
    let right = card
        .split
        .as_deref()
        .ok_or_else(|| illegal("702.102a", "notSplit"))?;
    if matches!(right.origin23.as_deref(), Some(Profile::Aftermath)) {
        return Err(illegal("702.127a", "aftermathZone"));
    }
    let mut a = fixed(&card.front)?;
    let b = fixed(right)?;
    let cost = a.cost.as_mut().ok_or_else(|| illegal("118.6", "noCost"))?;
    casting::add_cost(cost, &b.cost.ok_or_else(|| illegal("118.6", "noCost"))?)?;
    a.effects.extend(b.effects);
    a.mandatory.extend(b.mandatory);
    a.price23.extend(b.price23);
    a.sorcery_only |= b.sorcery_only;
    let mut face = objects21::combined(card, right)?;
    face.mana_cost = Some(hidden22::ManaCost {
        required: cost.required,
        generic: cost.generic,
    });
    face.spell = Some(a);
    Ok(face)
}

pub(super) fn trigger(event: Signal, effect: Effect) -> Trigger {
    Trigger {
        teams26: None,
        target: None,
        into: None,
        condition: None,
        event,
        itself: matches!(event, Signal::Dies | Signal::Enters),
        controlled: event == Signal::Upkeep,
        effects: vec![effect],
    }
}

// These grants belong to the evaluated permanent, not its copiable values.
pub(in crate::protocol::game) fn grant(o: &mut Object) {
    use History::*;
    let Some(history) = o.status.origin23 else {
        return;
    };
    let face = &mut o.front;
    let keyword = match (history, face.origin23.as_deref()) {
        (Unearthed, _) | (Dash, Some(Profile::Dash { .. })) => Some(Keyword::Haste),
        (SuspendedCast(actor), _)
            if o.controller == Some(actor) && face.types.contains(&Kind::Creature) =>
        {
            Some(Keyword::Haste)
        }
        (Escaped, Some(Profile::Escape { grant, .. })) => *grant,
        (Blitz, Some(Profile::Blitz { .. })) => {
            face.triggers.push(trigger(
                Signal::Dies,
                Effect::Change {
                    subject: Subject::Controller,
                    kind: Change::Draw,
                    amount: 1,
                },
            ));
            Some(Keyword::Haste)
        }
        (Evoke, Some(Profile::Evoke { .. })) => {
            face.triggers.push(trigger(
                Signal::Enters,
                Effect::Sacrifice {
                    subject: Subject::Source,
                    player: None,
                },
            ));
            None
        }
        _ => None,
    };
    if let Some(k) = keyword {
        if !face.keywords.contains(&k) {
            face.keywords.push(k);
        }
    }
}
