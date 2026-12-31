use super::*;
use crate::judge_resource22 as kernel;
use attachments::{matches_quality, Quality};
use serde::Serialize;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Payment {
    Behold {
        quality: Quality,
        link: u16,
    },
    CollectEvidence {
        count: u64,
        link: u16,
    },
    Forage,
    Exert,
    Harness,
    Waterbend {
        generic: u64,
        #[serde(default)]
        required: Mana,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Behold {
        quality: Quality,
        #[serde(default)]
        effects: Vec<Effect>,
    },
    IfBeheld {
        link: u16,
        quality: Quality,
        effects: Vec<Effect>,
    },
    IfCollected {
        link: u16,
        effects: Vec<Effect>,
    },
    CollectEvidence {
        count: u64,
        #[serde(default)]
        optional: bool,
        #[serde(default)]
        effects: Vec<Effect>,
    },
    Forage {
        #[serde(default)]
        effects: Vec<Effect>,
    },
    Exert {
        subject: Subject,
    },
    Harness {
        subject: Subject,
    },
    IfHarnessed {
        subject: Subject,
        effects: Vec<Effect>,
    },
    Waterbend {
        generic: u64,
        #[serde(default)]
        required: Mana,
        #[serde(default)]
        taps: Vec<Id>,
        #[serde(default)]
        payment: Mana,
        #[serde(default, rename = "manaSources")]
        mana_sources: Vec<Id>,
        #[serde(default)]
        effects: Vec<Effect>,
    },
}

// Snapshot only the characteristics queried by Quality, never the entire
// recursive ability program or an identity that can follow a zone change.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Record {
    Beheld {
        link: u16,
        revealed: Option<Id>,
        types: Vec<Kind>,
        subtypes: Vec<String>,
        colors: Vec<u8>,
    },
    Collected {
        link: u16,
    },
}

pub(super) fn revealed(game: &Game, card: &Object) -> bool {
    game.stack.iter().any(|f| {
        f.controller == card.owner && f.resources.iter().any(|record| {
            matches!(record, Record::Beheld { revealed: Some(id), .. } if *id == card.id)
        })
    })
}

fn behold(tx: &mut Tx, actor: Seat, quality: &Quality, link: u16) -> Result<Option<Record>> {
    let mut candidates = Vec::new();
    for i in 0..tx.game.objects.len() {
        tx.spend()?;
        let card = &tx.game.objects[i];
        if card.zone == Zone::Hand && card.owner == actor && !card.token {
            let face = definitions::inspect(&tx.game, card.id)?;
            if matches_quality(&face, quality) {
                candidates.push((card.id, true, face));
            }
        }
    }
    for o in layers::evaluate(&tx.game)? {
        tx.spend()?;
        if o.controller == Some(actor) && matches_quality(&o.front, quality) {
            candidates.push((o.id, false, o.front));
        }
    }
    if candidates.is_empty() {
        return Ok(None);
    }
    let options = candidates.iter().map(|(id, _, _)| json!(id)).collect();
    let (id, hand, face) = candidates.swap_remove(tx.choose(actor, "701.4a", options)?);
    if hand {
        tx.irreversible = true;
        tx.emit(
            &["701.4a", "701.20a"],
            "reveal",
            json!({"player":actor,"objects":[id]}),
        );
        choices22::observe_reveal(tx, actor, id)?;
    }
    tx.emit(
        &["701.4a"],
        "behold",
        json!({"player":actor,"object":id,"quality":quality}),
    );
    Ok(Some(Record::Beheld {
        link,
        revealed: hand.then_some(id),
        types: face.types,
        subtypes: face.subtypes,
        colors: face.colors,
    }))
}

fn beheld(frame: &Frame, link: u16, quality: &Quality) -> bool {
    frame.resources.iter().any(|record| match record {
        Record::Beheld {
            link: paid,
            types,
            subtypes,
            colors,
            ..
        } if link == *paid => matches_quality(
            &Face {
                types: types.clone(),
                subtypes: subtypes.clone(),
                colors: colors.clone(),
                ..Face::default()
            },
            quality,
        ),
        _ => false,
    })
}

pub(super) fn exert(tx: &mut Tx, actor: Seat, id: Id) -> Result<()> {
    let o = tx.game.object_mut(id)?;
    if o.zone != Zone::Battlefield {
        return Err(illegal("701.43c", "exertNonpermanent"));
    }
    // The actions remain distinct events, but all restrictions imposed by
    // this player end together, even after a change of control.
    if !o.status.exerted_by.contains(&actor) {
        o.status.exerted_by.push(actor);
    }
    tx.emit(
        &["701.43a", "701.43b", "701.43c"],
        "exert",
        json!({"object":id,"player":actor}),
    );
    Ok(())
}

fn harness(tx: &mut Tx, id: Id, as_cost: bool) -> Result<()> {
    let o = tx.game.object_mut(id)?;
    if o.zone != Zone::Battlefield {
        return Err(illegal("701.64b", "harnessNonpermanent"));
    }
    if o.status.harnessed {
        if as_cost {
            return Err(illegal("118.3", "alreadyHarnessed"));
        }
        return Ok(());
    }
    o.status.harnessed = true;
    tx.emit(&["701.64a", "701.64b"], "harness", json!({"object":id}));
    Ok(())
}

fn graveyard(tx: &mut Tx, actor: Seat) -> Result<Vec<Id>> {
    let mut cards = Vec::new();
    for i in 0..tx.game.objects.len() {
        tx.spend()?;
        let o = &tx.game.objects[i];
        if o.zone == Zone::Graveyard && o.owner == actor && !o.token {
            cards.push(o.id);
        }
    }
    Ok(cards)
}

fn move_card(tx: &mut Tx, id: Id, zone: Zone) -> Result<()> {
    let player = tx.game.object(id)?.owner;
    zones::relocate(
        tx,
        Movement {
            id,
            zone,
            player,
            bottom: false,
        },
    )?;
    Ok(())
}

fn collect(tx: &mut Tx, actor: Seat, count: u64, optional: bool) -> Result<bool> {
    let mut cards = Vec::new();
    let mut shortfall = count;
    for id in graveyard(tx, actor)? {
        let value = definitions::inspect(&tx.game, id)?.mana_value;
        shortfall = kernel::shortfall(shortfall, value);
        cards.push((id, value));
    }
    if shortfall != 0 {
        tx.emit(
            &["701.59b"],
            "evidenceUnavailable",
            json!({"player":actor,"count":count}),
        );
        return Ok(false);
    }
    if optional && tx.choose(actor, "701.59b", vec![json!(false), json!(true)])? == 0 {
        return Ok(false);
    }
    let mut needed = count;
    let mut chosen = Vec::new();
    while !cards.is_empty() {
        tx.spend()?;
        let mut choices: Vec<_> = cards.iter().map(|(id, _)| json!(id)).collect();
        if needed == 0 {
            choices.insert(0, Value::Null);
        }
        let i = tx.choose(actor, "701.59a", choices)?;
        if needed == 0 && i == 0 {
            break;
        }
        let (id, value) = cards.remove(i - usize::from(needed == 0));
        chosen.push(id);
        needed = kernel::shortfall(needed, value);
    }
    if needed != 0 {
        return Err(illegal("701.59b", "insufficientEvidence"));
    }
    for &id in &chosen {
        move_card(tx, id, Zone::Exile)?;
    }
    tx.emit(
        &["701.59a"],
        "collectEvidence",
        json!({"player":actor,"count":count,"objects":chosen}),
    );
    Ok(true)
}

fn forage(tx: &mut Tx, actor: Seat) -> Result<bool> {
    let mut cards = graveyard(tx, actor)?;
    let mut choices = Vec::new();
    let exile = cards.len() >= 3;
    if exile {
        choices.push(json!("exileThree"));
    }
    let mut food = Vec::new();
    for o in layers::evaluate(&tx.game)? {
        tx.spend()?;
        if o.controller == Some(actor)
            && o.front
                .subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case("Food"))
        {
            choices.push(json!({"sacrifice":o.id}));
            food.push(o.id);
        }
    }
    if choices.is_empty() {
        return Ok(false);
    }
    let i = tx.choose(actor, "701.61a", choices)?;
    if exile && i == 0 {
        let mut chosen = Vec::new();
        while chosen.len() < 3 {
            tx.spend()?;
            if cards.len() == 3 - chosen.len() {
                chosen.append(&mut cards);
                break;
            }
            let options = cards.iter().map(|id| json!(id)).collect();
            chosen.push(cards.remove(tx.choose(actor, "701.61a", options)?));
        }
        for &id in &chosen {
            move_card(tx, id, Zone::Exile)?;
        }
        tx.emit(
            &["701.61a"],
            "forage",
            json!({"player":actor,"exiled":chosen}),
        );
    } else {
        let id = food[i - usize::from(exile)];
        zones::sacrifice(tx, id)?;
        tx.emit(
            &["701.61a", "701.21a"],
            "forage",
            json!({"player":actor,"sacrificed":id}),
        );
    }
    Ok(true)
}

fn bends(cost: &Cost) -> impl Iterator<Item = (u64, Mana)> + '_ {
    cost.special.iter().filter_map(|special| match special {
        SpecialCost::Resource22 { instruction } => match instruction.as_ref() {
            Payment::Waterbend { generic, required } => Some((*generic, *required)),
            _ => None,
        },
        _ => None,
    })
}

pub(super) fn include_mana(cost: &mut Cost) -> Result<()> {
    let mut generic = cost.generic;
    let mut required = cost.required;
    for (amount, lanes) in bends(cost) {
        generic = generic.checked_add(amount).ok_or_else(capacity)?;
        for (lane, additional) in required.iter_mut().zip(lanes) {
            *lane = lane.checked_add(additional).ok_or_else(capacity)?;
        }
    }
    cost.generic = generic;
    cost.required = required;
    Ok(())
}

pub(super) fn balance(cost: &Cost, p: &Proposal) -> Result<u64> {
    let mut remaining = cost.generic;
    for ((ceiling, _), taps) in bends(cost).zip(&p.waterbend) {
        remaining = kernel::substitute(remaining, ceiling, taps.len())
            .ok_or_else(|| illegal("701.67b", "waterbendLimit"))?;
    }
    Ok(remaining)
}

fn waterbend(tx: &mut Tx, actor: Seat, generic: u64, taps: &[Id]) -> Result<()> {
    if kernel::substitute(generic, generic, taps.len()).is_none() {
        return Err(illegal("701.67b", "waterbendLimit"));
    }
    for &id in taps {
        tx.spend()?;
        let field = layers::evaluate(&tx.game)?;
        let Some(permanent) = field.iter().find(|o| {
            o.id == id
                && kernel::eligible(
                    o.controller == Some(actor),
                    o.status.tapped,
                    o.front.types.contains(&Kind::Artifact),
                    o.front.types.contains(&Kind::Creature),
                )
        }) else {
            return Err(illegal("701.67a", "waterbendPermanent"));
        };
        effects::set_tapped(tx, permanent, true)?;
    }
    tx.emit(
        &["701.67a", "701.67b"],
        "waterbendPayment",
        json!({"player":actor,"generic":generic,"taps":taps}),
    );
    Ok(())
}

pub(super) fn signal(tx: &mut Tx, actor: Seat) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    tx.emit(&["701.67c"], "waterbend", json!({"player":actor}));
    settle::observe(
        tx,
        &field,
        Occurrence {
            event: Signal::Waterbend,
            actor,
            object: None,
            related: None,
        },
    )
}

fn resolve_waterbend(
    tx: &mut Tx,
    actor: Seat,
    generic: u64,
    required: Mana,
    taps: &[Id],
    paid: Mana,
    sources: &[Id],
) -> Result<()> {
    use crate::judge_casting::{debit, Debit, Settlement};
    if generic == 0 && required == [0; 6] && !sources.is_empty() {
        return Err(illegal("605.3a", "noManaPayment"));
    }
    for &source in sources {
        tx.spend()?;
        casting::payment_mana(tx, actor, source)?;
    }
    waterbend(tx, actor, generic, taps)?;
    let generic = kernel::substitute(generic, generic, taps.len())
        .ok_or_else(|| illegal("701.67a", "waterbendLimit"))?;
    let player = tx.game.player_mut(actor)?;
    player.mana = match debit(Settlement {
        required,
        generic,
        pool: player.mana,
        paid,
        life: player.life,
        life_cost: 0,
    }) {
        Debit::Paid(remaining) => remaining,
        _ => return Err(illegal("701.67a", "waterbendMana")),
    };
    tx.spent_red(actor)?;
    signal(tx, actor)
}

pub(super) fn pay(
    tx: &mut Tx,
    f: &casting::Payer<'_>,
    payment: &Payment,
    taps: &[Id],
) -> Result<()> {
    let actor = f.actor;
    if f.turn_up.is_some()
        && matches!(
            payment,
            Payment::Behold { .. } | Payment::CollectEvidence { .. }
        )
    {
        return Err(unsupported("607.1", "turnUpWithoutResourceFrame"));
    }
    let record = match payment {
        Payment::Behold { quality, link } => {
            behold(tx, actor, quality, *link)?.ok_or_else(|| illegal("701.4a", "noBeholdChoice"))?
        }
        Payment::CollectEvidence { count, link } => {
            if !collect(tx, actor, *count, false)? {
                return Err(illegal("701.59b", "insufficientEvidence"));
            }
            Record::Collected { link: *link }
        }
        Payment::Forage => {
            return if forage(tx, actor)? {
                Ok(())
            } else {
                Err(illegal("701.61a", "cannotForage"))
            };
        }
        Payment::Exert => return exert(tx, actor, f.source),
        Payment::Harness => return harness(tx, f.source, true),
        Payment::Waterbend { generic, .. } => return waterbend(tx, actor, *generic, taps),
    };
    // Payment triggers wait for the next priority window; the newly
    // announced frame is still on top throughout 601.2h.
    let frame = tx.game.stack.first_mut().ok_or(Stop::InvalidState {
        reason: "costFrame",
    })?;
    if frame
        .resources
        .iter()
        .any(|previous| match (&record, previous) {
            (Record::Beheld { link: a, .. }, Record::Beheld { link: b, .. })
            | (Record::Collected { link: a }, Record::Collected { link: b }) => a == b,
            _ => false,
        })
    {
        return Err(illegal("607.1", "duplicateResourceLink"));
    }
    if let Record::Beheld {
        revealed: Some(id), ..
    } = &record
    {
        if !frame.revealed.contains(id) {
            frame.revealed.push(*id);
        }
    }
    frame.resources.push(record);
    Ok(())
}

pub(super) fn apply<'a>(
    tx: &mut Tx,
    frame: &Frame,
    instruction: &'a Instruction,
) -> Result<Option<&'a [Effect]>> {
    use Instruction::*;
    let actor = frame.controller;
    let branch = match instruction {
        Behold { quality, effects } => {
            let record = behold(tx, actor, quality, 0)?;
            if let Some(Record::Beheld {
                revealed: Some(id), ..
            }) = &record
            {
                tx.disclosures.push((*id, None));
            }
            record.is_some().then_some(effects)
        }
        IfBeheld {
            link,
            quality,
            effects,
        } => {
            let matched = beheld(frame, *link, quality);
            tx.emit(
                &["701.4b"],
                "beholdChecked",
                json!({"link":link,"matched":matched}),
            );
            matched.then_some(effects)
        }
        IfCollected { link, effects } => {
            let matched = frame
                .resources
                .iter()
                .any(|r| matches!(r, Record::Collected {link: id} if id == link));
            tx.emit(
                &["701.59c"],
                "evidenceChecked",
                json!({"link":link,"matched":matched}),
            );
            matched.then_some(effects)
        }
        CollectEvidence {
            count,
            optional,
            effects,
        } => collect(tx, actor, *count, *optional)?.then_some(effects),
        Forage { effects } => forage(tx, actor)?.then_some(effects),
        Exert { subject } | Harness { subject } | IfHarnessed { subject, .. } => {
            let Some(Target::Object(id)) = effects::subject(&tx.game, frame, subject)? else {
                return Ok(None);
            };
            if tx.game.object(id)?.zone != Zone::Battlefield {
                return Ok(None);
            }
            match instruction {
                IfHarnessed { effects, .. } => {
                    tx.game.object(id)?.status.harnessed.then_some(effects)
                }
                Exert { .. } => {
                    exert(tx, actor, id)?;
                    None
                }
                _ => {
                    harness(tx, id, false)?;
                    None
                }
            }
        }
        Waterbend {
            generic,
            required,
            taps,
            payment,
            mana_sources,
            effects,
        } => {
            resolve_waterbend(tx, actor, *generic, *required, taps, *payment, mana_sources)?;
            Some(effects)
        }
    };
    Ok(branch.map(Vec::as_slice))
}
