use super::*;

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    CastMorph {
        card: Id,
        payment: Mana,
    },
    TurnUp {
        object: Id,
        payment: Mana,
        #[serde(default)]
        route: Route,
    },
    TurnUpPaid {
        object: Id,
        payment: Mana,
        #[serde(default)]
        route: Route,
        #[serde(default, rename = "manaSources")]
        mana_sources: Vec<Id>,
        #[serde(default)]
        discard: Vec<Id>,
        #[serde(default, rename = "specialObjects")]
        special_objects: Vec<Id>,
        #[serde(rename = "paymentOrder")]
        payment_order: Option<Vec<usize>>,
    },
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Route {
    #[default]
    Morph,
    Printed,
    Disguise,
}

pub(super) fn perform(tx: &mut Tx, actor: Seat, instruction: Instruction) -> Result<()> {
    match instruction {
        Instruction::CastMorph { card, payment } => cast(tx, actor, card, payment),
        Instruction::TurnUp {
            object,
            payment,
            route,
        } => turn_up(tx, actor, object, payment, route, None),
        Instruction::TurnUpPaid {
            object,
            payment,
            route,
            mana_sources,
            discard,
            special_objects,
            payment_order,
        } => turn_up(
            tx,
            actor,
            object,
            payment,
            route,
            Some(Proposal {
                payment,
                mana_sources,
                discard,
                special_objects,
                payment_order,
                ..Proposal::default()
            }),
        ),
    }
}

fn anonymous() -> Face {
    Face {
        types: vec![Kind::Creature],
        power: 2,
        toughness: 2,
        ..Face::default()
    }
}

fn cast(tx: &mut Tx, actor: Seat, id: Id, payment: Mana) -> Result<()> {
    let card = tx.game.object_mut(id)?;
    if card.token || card.front.morph.is_none() {
        return Err(illegal("702.37d", "noMorph"));
    }
    // Use the normal casting path with only the alternative characteristics.
    // The temporary cost is a payment instruction, not a copiable mana cost.
    let mut masked = anonymous();
    masked.spell = Some(Ability {
        cost: Some(Cost {
            generic: 3,
            ..Cost::default()
        }),
        ..Ability::default()
    });
    let printed = std::mem::replace(&mut card.front, masked);
    casting::cast(
        tx,
        actor,
        id,
        Proposal {
            payment,
            ..Proposal::default()
        },
    )?;
    let frame = tx.game.stack.first_mut().ok_or(Stop::InvalidState {
        reason: "missingMorphSpell",
    })?;
    let source = frame.source;
    frame.last_known = Some(Box::new(anonymous()));
    let spell = tx.game.object_mut(source)?;
    spell.front = printed;
    spell.status.face_down = true;
    tx.emit(
        &["702.37c", "708.4"],
        "castMorph",
        json!({"source":source,"actor":actor}),
    );
    Ok(())
}

pub(super) fn resolve(tx: &mut Tx, id: Id, actor: Seat) -> Result<()> {
    // Relocation runs entry checks and observers before returning. Never let
    // those checks see the hidden front, even on the staged snapshot.
    let printed = std::mem::replace(&mut tx.game.object_mut(id)?.front, anonymous());
    let fresh = zones::relocate(
        tx,
        Movement {
            id,
            zone: Zone::Battlefield,
            player: actor,
            bottom: false,
        },
    )?;
    let permanent = tx.game.object_mut(fresh)?;
    permanent.front = printed;
    permanent.status.face_down = true;
    tx.emit(
        &["608.3a", "708.3", "708.4"],
        "enteredFaceDown",
        json!({"source":id,"object":fresh,"actor":actor}),
    );
    Ok(())
}

fn latest_timestamp(game: &Game) -> u64 {
    game.objects
        .iter()
        .map(objects21::latest)
        .chain(game.layers.iter().map(|e| e.timestamp))
        .chain(formats26::latest(game))
        .max()
        .unwrap_or(0)
}

// Even if a copy supplies a payable ability, the physical card can bar the turn.
pub(super) fn reveal_instead(tx: &mut Tx, id: Id) -> Result<bool> {
    let raw = tx.game.object(id)?;
    let Some(origin) = raw.status.concealed else {
        return Ok(false);
    };
    if !raw
        .front
        .types
        .iter()
        .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
    {
        return Ok(false);
    }
    let rule = match origin {
        hidden22::Origin::Manifest => "701.40g",
        hidden22::Origin::Cloak => "701.58g",
    };
    let player = layers::evaluate(&tx.game)?
        .iter()
        .find(|o| o.id == id)
        .and_then(|o| o.controller)
        .unwrap_or(raw.owner);
    tx.emit(&[rule], "revealed", json!({"object":id,"front":raw.front}));
    choices22::observe_reveal(tx, player, id)?;
    Ok(true)
}

fn turn_up(
    tx: &mut Tx,
    actor: Seat,
    id: Id,
    payment: Mana,
    route: Route,
    proposal: Option<Proposal>,
) -> Result<()> {
    tx.spend()?;
    let before = layers::evaluate(&tx.game)?
        .into_iter()
        .find(|o| o.id == id && o.status.face_down && o.controller == Some(actor))
        .ok_or_else(|| illegal("702.37e", "notControlledFaceDown"))?;
    let latest = latest_timestamp(&tx.game);
    let mut preview = tx.game.clone();
    let status = &mut preview.object_mut(id)?.status;
    status.face_down = false;
    status.concealed = None;
    status.transformed = false;
    status.timestamp = latest.checked_add(1).ok_or_else(capacity)?;
    let after = layers::evaluate(&preview)?
        .into_iter()
        .find(|o| o.id == id)
        .ok_or(Stop::InvalidState { reason: "field" })?;
    let (rule, selected, missing) = match route {
        Route::Morph => ("702.37e", after.front.morph.clone(), "noMorph"),
        Route::Disguise => ("702.168d", after.front.disguise.clone(), "noDisguise"),
        Route::Printed => {
            let raw = tx.game.object(id)?;
            let rule = if raw.status.concealed == Some(hidden22::Origin::Cloak) {
                "701.58b"
            } else {
                "701.40b"
            };
            let eligible = crate::judge_hidden22::printed_route(
                raw.status.concealed.is_some(),
                raw.front.types.contains(&Kind::Creature),
                raw.front.mana_cost.is_some(),
            );
            (
                rule,
                raw.front
                    .mana_cost
                    .as_ref()
                    .filter(|_| eligible)
                    .map(|cost| Cost {
                        required: cost.required,
                        generic: cost.generic,
                        ..Cost::default()
                    }),
                "notCreatureWithManaCost",
            )
        }
    };
    let cost = selected.as_ref().ok_or_else(|| illegal(rule, missing))?;
    if proposal.is_none()
        && (cost.life != 0
            || cost.tap
            || cost.sacrifice
            || cost.discard != 0
            || !cost.special.is_empty())
    {
        return Err(unsupported(
            rule,
            match route {
                Route::Disguise => "nonManaDisguise",
                _ => "nonManaMorph",
            },
        ));
    }
    if after
        .front
        .types
        .iter()
        .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
    {
        return Err(illegal("110.4", "notPermanent"));
    }
    let mut shown = json!({"actor":actor,"object":id,"cost":cost});
    let event = match route {
        Route::Printed => {
            shown["types"] = json!(tx.game.object(id)?.front.types);
            "printedCostShown"
        }
        Route::Morph => "morphCostShown",
        Route::Disguise => "disguiseCostShown",
    };
    tx.emit(&[rule], event, shown);
    let paid = if let Some(p) = proposal {
        let payer = casting::Payer {
            actor,
            source: id,
            face: Some(&before.front),
            turn_up: Some(route),
        };
        let mut total = cost.clone();
        resource22::include_mana(&mut total)?;
        casting::pay(tx, payer, &total, &p)?;
        true
    } else if let Some(remaining) = crate::progression::pay_exact(
        &cost.required,
        &tx.game.player(actor)?.mana,
        &payment,
        cost.generic,
    ) {
        tx.game.player_mut(actor)?.mana = remaining;
        tx.spent_red(actor)?;
        true
    } else {
        false
    };
    if paid && reveal_instead(tx, id)? {
        return Ok(());
    }
    // Zone costs allocate timestamps. The price is locked, but control and
    // types for combat must reflect the board after those payments.
    let latest = latest.max(latest_timestamp(&tx.game));
    let priority = if tx.game.same_side(actor, tx.game.priority) {
        actor
    } else {
        tx.game.priority
    };
    let status = &mut tx.game.object_mut(id)?.status;
    if !crate::judge_faces::turn_up(
        crate::judge_faces::Permission {
            actor,
            controller: before.controller,
            priority,
            has_turn_up_cost: selected.is_some(),
            paid,
        },
        &mut status.face_down,
        &mut status.timestamp,
        latest,
    ) {
        return Err(illegal(rule, "cannotTurnUp"));
    }
    status.transformed = false;
    status.concealed = None;
    let after = layers::evaluate(&tx.game)?
        .into_iter()
        .find(|o| o.id == id)
        .ok_or_else(|| illegal("702.37e", "missingPermanent"))?;
    effects::permanents::update_combat(tx, &before)?;
    let mut rules = vec!["116.2b", rule, "708.8", "613.7f"];
    match (before.status.concealed, route) {
        (Some(hidden22::Origin::Manifest), Route::Morph) => rules.push("701.40c"),
        (Some(hidden22::Origin::Manifest), Route::Disguise) => rules.push("701.40d"),
        (Some(hidden22::Origin::Cloak), Route::Morph) => rules.push("701.58c"),
        (Some(hidden22::Origin::Cloak), Route::Disguise) => rules.push("701.58d"),
        _ => {}
    }
    tx.emit(
        &rules,
        "turnedUp",
        json!({"actor":actor,"object":id,"cost":cost,"payment":payment}),
    );
    hidden22::observe(
        tx,
        Signal::TurnedFaceUp,
        after.controller.unwrap_or(actor),
        Some(id),
    )
}
