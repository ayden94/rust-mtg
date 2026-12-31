use super::*;
use crate::judge_mechanics::{adapt_delta, least_toughness, proliferate_delta};
use serde::{Deserialize, Serialize};

mod cards;

fn ordinary_connive() -> u16 {
    1
}

fn legacy_amass() -> String {
    "Zombie".to_owned()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Proliferate {
        subject: Subject,
    },
    Populate {
        subject: Subject,
    },
    Bolster {
        subject: Subject,
        count: u64,
    },
    Blight {
        subject: Subject,
        count: u64,
    },
    PayBlight {
        subject: Subject,
        count: u64,
        #[serde(default)]
        effects: Vec<Effect>,
    },
    Support {
        count: u8,
    },
    Adapt {
        subject: Subject,
        count: u64,
    },
    Amass {
        subject: Subject,
        #[serde(default = "legacy_amass")]
        subtype: String,
        count: u64,
    },
    Explore {
        subject: Subject,
    },
    ExploreMany {
        subjects: Vec<Subject>,
    },
    Investigate {
        subject: Subject,
    },
    Connive {
        subject: Subject,
        #[serde(default = "ordinary_connive")]
        count: u16,
    },
    ConniveMany {
        subjects: Vec<Subject>,
        #[serde(default = "ordinary_connive")]
        count: u16,
    },
}

pub(super) fn change(
    tx: &mut Tx,
    frame: &Frame,
    target: Target,
    kind: Change,
    amount: u64,
) -> Result<()> {
    changes::apply(
        tx,
        Adjustment {
            source: (frame.source != 0).then_some(frame.source),
            face: frame.last_known.as_deref().cloned(),
            controller: frame.controller,
            target,
            kind,
            amount,
            combat: false,
        },
    )
}

pub(super) fn completed(tx: &mut Tx, event: Signal, actor: Seat, object: Option<Id>) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event,
            actor,
            object,
            related: object,
        },
    )
}

fn proliferate(tx: &mut Tx, frame: &Frame, actor: Seat) -> Result<()> {
    // Freeze all choices and counter kinds before any replacement can
    // redirect a counter onto another proliferated permanent.
    let mut selected = Vec::new();
    let mut additions = Vec::new();
    for o in layers::evaluate(&tx.game)? {
        tx.spend()?;
        let s = &o.status;
        let kinds = [
            (Change::Plus, s.plus),
            (Change::Minus, s.minus),
            (Change::Loyalty, s.loyalty),
            (Change::Defense, s.defense),
            (Change::Time, s.time),
            (Change::Age, s.counter23.age),
            (Change::Fade, s.counter23.fade),
            (Change::Charge, s.counter23.charge),
            (Change::Lore, s.counter23.lore),
        ];
        let target = Target::Object(o.id);
        if kinds.iter().any(|&(_, n)| n > 0)
            && tx.choose(actor, "701.34a", vec![Value::Null, json!(target)])? == 1
        {
            for (kind, n) in kinds {
                if proliferate_delta(n) != 0 {
                    additions.push((target.clone(), kind));
                }
            }
            selected.push(target);
        }
    }
    for seat in tx.game.apnap() {
        tx.spend()?;
        let target = Target::Player(seat);
        if proliferate_delta(tx.game.player(seat)?.poison) != 0
            && tx.choose(actor, "701.34a", vec![Value::Null, json!(target)])? == 1
        {
            additions.push((target.clone(), Change::Poison));
            selected.push(target);
        }
    }
    if tx.game.giant() {
        for leader in tx.game.leaders() {
            let members: Vec<_> = selected
                .iter()
                .filter_map(|target| match target {
                    Target::Player(s) if tx.game.same_side(*s, leader) => Some(*s),
                    _ => None,
                })
                .collect();
            if members.len() > 1 {
                let index =
                    tx.choose(actor, "701.34b", members.iter().map(|p| json!(p)).collect())?;
                additions.retain(|(target, _)| !matches!(target, Target::Player(s) if members.contains(s) && *s != members[index]));
            }
        }
    }
    for (target, kind) in additions {
        tx.spend()?;
        change(tx, frame, target, kind, 1)?;
    }
    tx.emit(
        &["701.34a"],
        "proliferate",
        json!({"player":actor,"selected":selected}),
    );
    completed(tx, Signal::Proliferated, actor, None)
}

fn creatures(tx: &mut Tx, player: Seat) -> Result<Vec<Object>> {
    let mut result = Vec::new();
    for o in layers::evaluate(&tx.game)? {
        tx.spend()?;
        if o.controller == Some(player) && o.front.types.contains(&Kind::Creature) {
            result.push(o);
        }
    }
    Ok(result)
}

fn choose<'a>(
    tx: &mut Tx,
    player: Seat,
    rule: &'static str,
    candidates: &'a [Object],
) -> Result<Option<&'a Object>> {
    if candidates.is_empty() {
        return Ok(None);
    }
    let options = candidates.iter().map(|o| json!(o.id)).collect();
    Ok(Some(&candidates[tx.choose(player, rule, options)?]))
}

fn populate(tx: &mut Tx, player: Seat) -> Result<()> {
    let mut tokens = creatures(tx, player)?;
    tokens.retain(|o| o.token);
    let Some(original) = choose(tx, player, "701.36a", &tokens)? else {
        tx.emit(&["701.36b"], "populate", json!({"player":player}));
        return completed(tx, Signal::Populated, player, None);
    };
    let mut rules = vec!["701.36a", "707.2"];
    if original.back.is_some() && !original.status.face_down {
        rules.push("707.8a");
    }
    let id = zones::TokenCopies::of(&tx.game, original.id, 1)?.create(tx, player)?;
    tx.emit(
        &rules,
        "populate",
        json!({"player":player,"original":original.id,"object":id}),
    );
    completed(tx, Signal::Populated, player, Some(id))
}

fn bolster(tx: &mut Tx, frame: &Frame, player: Seat, count: u64) -> Result<()> {
    let mut candidates = creatures(tx, player)?;
    let stats: Vec<_> = candidates.iter().map(|o| o.front.toughness).collect();
    if let Some(i) = least_toughness(&stats) {
        candidates.retain(|o| o.front.toughness == stats[i]);
    }
    let id = choose(tx, player, "701.39a", &candidates)?.map(|o| o.id);
    if let Some(id) = id {
        change(tx, frame, Target::Object(id), Change::Plus, count)?;
    }
    tx.emit(
        &["701.39a"],
        "bolster",
        json!({"player":player,"object":id,"count":count}),
    );
    completed(tx, Signal::Bolstered, player, id)
}

fn blight<'a>(
    tx: &mut Tx,
    frame: &Frame,
    subject: &Subject,
    count: u64,
    reward: Option<&'a [Effect]>,
) -> Result<Option<&'a [Effect]>> {
    let state = frame.resolved_targets.as_ref().ok_or(Stop::InvalidState {
        reason: "missingResolution",
    })?;
    state.blighted.set(None);
    let Some(Target::Player(player)) = effects::subject(&tx.game, frame, subject)? else {
        return Ok(None);
    };
    let candidates = creatures(tx, player)?;
    let id = if reward.is_some() {
        let eligible: Vec<_> = candidates
            .iter()
            .filter(|o| crate::judge_mechanics::can_pay_blight(count, o.status.cant_receive_minus))
            .map(|o| o.id)
            .collect();
        let mut options = vec![Value::Null];
        options.extend(eligible.iter().map(|id| json!(id)));
        let pick = tx.choose(player, "701.68b", options)?;
        let chosen = crate::judge_mechanics::blight_choice(&eligible, pick);
        tx.emit(
            &["701.68b", "118.12"],
            "blightPayment",
            json!({"player":player,"paid":chosen.is_some(),"count":count}),
        );
        if chosen.is_none() {
            return Ok(None);
        }
        chosen
    } else {
        choose(tx, player, "701.68a", &candidates)?.map(|o| o.id)
    };
    // The choice, not the recipient of a rewritten packet, binds the reference.
    state.blighted.set(id);
    if let Some(id) = id {
        change(tx, frame, Target::Object(id), Change::Minus, count)?;
    }
    tx.emit(
        &["701.68a", "701.68c", "701.68d"],
        "blight",
        json!({"player":player,"object":id,"count":count}),
    );
    hidden22::observe(tx, Signal::Blights, player, id)?;
    Ok(reward)
}

pub(super) fn validate_support(frame: &Frame, count: u8) -> Result<()> {
    if frame.targets.len() > usize::from(count)
        || (!frame.spell && frame.targets.contains(&Target::Object(frame.source)))
    {
        return Err(illegal("701.41a", "supportTargets"));
    }
    if (0..frame.targets.len()).any(|i| {
        frame
            .target_groups
            .get(i)
            .copied()
            .unwrap_or(frame.target_kind)
            != TargetKind::Creature
    }) {
        return Err(unsupported("701.41a", "supportNeedsCreatureTargets"));
    }
    if frame
        .targets
        .iter()
        .enumerate()
        .any(|(i, t)| frame.targets[..i].contains(t))
    {
        return Err(illegal("115.3", "duplicateSupportTarget"));
    }
    Ok(())
}

fn support(tx: &mut Tx, frame: &Frame, count: u8) -> Result<()> {
    validate_support(frame, count)?;
    let mut ids = Vec::new();
    for i in 0..frame.targets.len() {
        tx.spend()?;
        if let Some(Target::Object(id)) = effects::subject(&tx.game, frame, &Subject::Target(i))? {
            ids.push(id);
        }
    }
    for &id in &ids {
        tx.spend()?;
        change(tx, frame, Target::Object(id), Change::Plus, 1)?;
    }
    tx.emit(&["701.41a", "608.2b"], "support", json!({"objects":ids}));
    completed(tx, Signal::Supported, frame.controller, None)
}

fn armies(tx: &mut Tx, player: Seat) -> Result<Vec<Object>> {
    let mut controlled = creatures(tx, player)?;
    controlled.retain(|o| {
        o.front
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case("Army"))
    });
    Ok(controlled)
}

fn amass(tx: &mut Tx, frame: &Frame, player: Seat, subtype: &str, count: u64) -> Result<()> {
    let subtype =
        layers::creature_subtype(subtype).ok_or_else(|| unsupported("701.47a", "amassSubtype"))?;
    let mut choices = armies(tx, player)?;
    if choices.is_empty() {
        let mut subtypes = vec![subtype.to_owned()];
        if subtype != "Army" {
            subtypes.push("Army".to_owned());
        }
        zones::create(
            tx,
            player,
            Face {
                name: format!("{} Token", subtypes.join(" ")),
                types: vec![Kind::Creature],
                subtypes,
                colors: vec![2],
                ..Face::default()
            },
        )?;
        choices = armies(tx, player)?;
    }
    let chosen = choose(tx, player, "701.47a", &choices)?;
    if let Some(o) = chosen {
        change(tx, frame, Target::Object(o.id), Change::Plus, count)?;
        if !o
            .front
            .subtypes
            .iter()
            .any(|s| s.eq_ignore_ascii_case(subtype))
        {
            // Use the normal permanent modifier so a gained subtype is not
            // copiable, and the effect expires with this battlefield identity.
            effects::modify(tx, o.id, Modification::AddSubtype(subtype.to_owned()))?;
        }
    }
    let army = chosen.map(|o| o.id);
    if let Some(state) = &frame.resolved_targets {
        state.amassed_army.set(army);
    }
    tx.emit(
        &["701.47a", "701.47b", "701.47c", "701.47d"],
        "amass",
        json!({"player":player,"object":army,"subtype":subtype,"count":count}),
    );
    completed(tx, Signal::Amassed, player, army)
}

pub(super) fn perform<'a>(
    tx: &mut Tx,
    frame: &Frame,
    instruction: &'a Instruction,
) -> Result<Option<&'a [Effect]>> {
    use Instruction::*;
    if matches!(instruction, Amass { .. }) {
        if let Some(state) = &frame.resolved_targets {
            state.amassed_army.set(None);
        }
    }
    let subject = match instruction {
        Blight { subject, count } => return blight(tx, frame, subject, *count, None),
        PayBlight {
            subject,
            count,
            effects,
        } => return blight(tx, frame, subject, *count, Some(effects)),
        Support { count } => return support(tx, frame, *count).map(|()| None),
        Investigate { subject } => {
            let clue = keywords::Instruction::Investigate {
                subject: subject.clone(),
            };
            return keywords::apply(tx, frame, &clue).map(|()| None);
        }
        Explore { subject } => {
            return cards::perform(tx, frame, std::slice::from_ref(subject), None).map(|()| None)
        }
        ExploreMany { subjects } => {
            return cards::perform(tx, frame, subjects, None).map(|()| None)
        }
        Connive { subject, count } => {
            return cards::perform(tx, frame, std::slice::from_ref(subject), Some(*count))
                .map(|()| None)
        }
        ConniveMany { subjects, count } => {
            return cards::perform(tx, frame, subjects, Some(*count)).map(|()| None)
        }
        Adapt { subject, count } => {
            let Some(Target::Object(id)) = effects::subject(&tx.game, frame, subject)? else {
                return Ok(None);
            };
            let o = tx.game.object(id)?;
            if o.zone == Zone::Battlefield {
                let amount = adapt_delta(o.status.plus, *count);
                let actor = layers::evaluate(&tx.game)?
                    .iter()
                    .find(|o| o.id == id)
                    .and_then(|o| o.controller)
                    .ok_or(Stop::InvalidState {
                        reason: "adaptController",
                    })?;
                change(tx, frame, Target::Object(id), Change::Plus, amount)?;
                tx.emit(&["701.46a"], "adapt", json!({"object":id,"amount":amount}));
                if amount > 0 {
                    completed(tx, Signal::Adapted, actor, Some(id))?;
                }
            }
            return Ok(None);
        }
        Proliferate { subject }
        | Populate { subject }
        | Bolster { subject, .. }
        | Amass { subject, .. } => subject,
    };
    let Some(Target::Player(player)) = effects::subject(&tx.game, frame, subject)? else {
        return Ok(None);
    };
    match instruction {
        Proliferate { .. } => proliferate(tx, frame, player),
        Populate { .. } => populate(tx, player),
        Bolster { count, .. } => bolster(tx, frame, player, *count),
        Amass { subtype, count, .. } => amass(tx, frame, player, subtype, *count),
        _ => Err(unsupported("701.1", "playerInstruction")),
    }?;
    Ok(None)
}
