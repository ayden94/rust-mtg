use super::*;
use crate::judge_mechanics::{adapt_delta, least_toughness, proliferate_delta};
use serde::{Deserialize, Serialize};

mod cards;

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
    Support {
        count: u8,
    },
    Adapt {
        subject: Subject,
        count: u64,
    },
    Amass {
        subject: Subject,
        subtype: String,
        count: u64,
    },
    Explore {
        subject: Subject,
    },
    Investigate {
        subject: Subject,
    },
    Connive {
        subject: Subject,
        count: u16,
    },
}

fn change(tx: &mut Tx, frame: &Frame, target: Target, kind: Change, amount: u64) -> Result<()> {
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
    for (target, kind) in additions {
        tx.spend()?;
        change(tx, frame, target, kind, 1)?;
    }
    tx.emit(
        &["701.34a"],
        "proliferate",
        json!({"player":actor,"selected":selected}),
    );
    Ok(())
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
        return Ok(());
    };
    if original.back.is_some() {
        return Err(unsupported("707.8a", "doubleFacedTokenCopy"));
    }
    let face = layers::copiable(&tx.game, original.id)?;
    let id = zones::create(tx, player, face)?;
    tx.emit(
        &["701.36a", "707.2"],
        "populate",
        json!({"player":player,"original":original.id,"object":id}),
    );
    Ok(())
}

fn bolster_or_blight(
    tx: &mut Tx,
    frame: &Frame,
    player: Seat,
    count: u64,
    bolster: bool,
) -> Result<()> {
    let mut candidates = creatures(tx, player)?;
    let (rule, name, kind) = if bolster {
        let stats: Vec<_> = candidates.iter().map(|o| o.front.toughness).collect();
        if let Some(i) = least_toughness(&stats) {
            candidates.retain(|o| o.front.toughness == stats[i]);
        }
        ("701.39a", "bolster", Change::Plus)
    } else {
        ("701.68a", "blight", Change::Minus)
    };
    let id = choose(tx, player, rule, &candidates)?.map(|o| o.id);
    if let Some(id) = id {
        change(tx, frame, Target::Object(id), kind, count)?;
    }
    tx.emit(
        &[rule],
        name,
        json!({"player":player,"object":id,"count":count}),
    );
    Ok(())
}

pub(super) fn validate_support(frame: &Frame, count: u8) -> Result<()> {
    if frame.targets.len() > usize::from(count)
        || (!frame.spell && frame.targets.contains(&Target::Object(frame.source)))
    {
        return Err(illegal("701.41a", "supportTargets"));
    }
    if !frame.targets.is_empty() && frame.target_kind != TargetKind::Creature {
        return Err(unsupported("701.41a", "supportNeedsCreatureTargets"));
    }
    Ok(())
}

fn support(tx: &mut Tx, frame: &Frame, count: u8) -> Result<()> {
    validate_support(frame, count)?;
    let mut ids = Vec::new();
    for i in 0..frame.targets.len() {
        tx.spend()?;
        if let Some(Target::Object(id)) = effects::subject(&tx.game, frame, &Subject::Target(i))? {
            if ids.contains(&id) {
                return Err(illegal("115.3", "duplicateSupportTarget"));
            }
            ids.push(id);
        }
    }
    for &id in &ids {
        tx.spend()?;
        change(tx, frame, Target::Object(id), Change::Plus, 1)?;
    }
    tx.emit(&["701.41a", "608.2b"], "support", json!({"objects":ids}));
    Ok(())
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
    if !matches!(subtype, "Zombie" | "Orc") {
        return Err(unsupported("701.47a", "amassSubtype"));
    }
    let mut choices = armies(tx, player)?;
    if choices.is_empty() {
        zones::create(
            tx,
            player,
            Face {
                name: format!("{subtype} Army Token"),
                types: vec![Kind::Creature],
                subtypes: vec![subtype.to_owned(), "Army".to_owned()],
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
            let modification = Frame {
                targets: Vec::new(),
                effects: vec![Effect::Modify {
                    subject: Subject::Object(o.id),
                    change: Modification::AddSubtype(subtype.to_owned()),
                }],
                ..frame.clone()
            };
            effects::resolve(tx, &modification)?;
        }
    }
    tx.emit(
        &["701.47a", "701.47b", "701.47c"],
        "amass",
        json!({"player":player,"object":chosen.map(|o| o.id),"subtype":subtype,"count":count}),
    );
    Ok(())
}

pub(super) fn apply(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    use Instruction::*;
    let subject = match instruction {
        Support { count } => return support(tx, frame, *count),
        Investigate { subject } => {
            let clue = keywords::Instruction::Investigate {
                subject: subject.clone(),
            };
            return keywords::apply(tx, frame, &clue);
        }
        Explore { subject } => return cards::perform(tx, frame, subject, None),
        Connive { subject, count } => return cards::perform(tx, frame, subject, Some(*count)),
        Adapt { subject, count } => {
            let Some(Target::Object(id)) = effects::subject(&tx.game, frame, subject)? else {
                return Ok(());
            };
            let o = tx.game.object(id)?;
            if o.zone == Zone::Battlefield {
                let amount = adapt_delta(o.status.plus, *count);
                change(tx, frame, Target::Object(id), Change::Plus, amount)?;
                tx.emit(&["701.46a"], "adapt", json!({"object":id,"amount":amount}));
            }
            return Ok(());
        }
        Proliferate { subject }
        | Populate { subject }
        | Bolster { subject, .. }
        | Blight { subject, .. }
        | Amass { subject, .. } => subject,
    };
    let Some(Target::Player(player)) = effects::subject(&tx.game, frame, subject)? else {
        return Ok(());
    };
    match instruction {
        Proliferate { .. } => proliferate(tx, frame, player),
        Populate { .. } => populate(tx, player),
        Bolster { count, .. } => bolster_or_blight(tx, frame, player, *count, true),
        Blight { count, .. } => bolster_or_blight(tx, frame, player, *count, false),
        Amass { subtype, count, .. } => amass(tx, frame, player, subtype, *count),
        _ => Err(unsupported("701.1", "playerInstruction")),
    }
}
