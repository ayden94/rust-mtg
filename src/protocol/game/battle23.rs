use super::*;
use crate::judge_battle23 as kernel;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

mod arrival;
mod checkpoint;
mod declarations;
mod payment;
mod resolution;
pub(super) use arrival::enter;
pub(super) use checkpoint::validate;
pub(super) use declarations::{attack, blocks, chooser, enlist, expand, form_bands};
pub(super) use payment::{activate, return_cost, sneak};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Trait {
    Landwalk {
        subtype: Option<String>,
        kind: Option<Kind>,
        legendary: Option<bool>,
    },
    Banding,
    BandsWithOther(String),
    Rampage(u16),
    Flanking,
    Horsemanship,
    Fear,
    Provoke,
    Bushido(u16),
    Frenzy(u16),
    Poisonous(u16),
    Exalted,
    Annihilator(u16),
    BattleCry,
    Dethrone,
    Renown(u16),
    Ingest,
    Myriad,
    Melee,
    Afflict(u16),
    Mentor,
    Decayed,
    Training,
    Enlist,
    Toxic(u16),
    Mobilize(u16),
    Firebending(u16),
    Sneak(Box<Cost>),
    Intimidate,
    Shadow,
    Skulk,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Activation {
    Boast,
    Ninjutsu,
    CommanderNinjutsu,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct History {
    attacked: Option<u64>,
    boasts: BTreeMap<usize, u64>,
    renowned: bool,
}
impl History {
    pub fn empty(&self) -> bool {
        self == &Self::default()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Declaration {
    band: Option<u16>,
    enlist: Vec<Id>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Pending {
    Rampage(u16),
    Flanking(Id),
    Provoke(Seat),
    Bushido(u16),
    Frenzy(u16),
    Poisonous(Seat, u16),
    Exalted(Id),
    Annihilator(Seat, u16),
    BattleCry,
    Dethrone,
    Renown(u16),
    Ingest(Seat),
    Myriad(Seat, Box<Face>),
    Melee(u8),
    Afflict(Seat, u16),
    Mentor,
    Decayed,
    Training,
    Enlist(Id, i64),
    Mobilize(u16),
    Firebending(u16),
    Sneak(Target),
    Ninjutsu(Target),
}

impl Pending {
    fn rule(&self) -> &'static str {
        match self {
            Self::Rampage(_) => "702.23a",
            Self::Flanking(_) => "702.25a",
            Self::Provoke(_) => "702.39a",
            Self::Bushido(_) => "702.45a",
            Self::Frenzy(_) => "702.68a",
            Self::Poisonous(..) => "702.70a",
            Self::Exalted(_) => "702.83a",
            Self::Annihilator(..) => "702.86a",
            Self::BattleCry => "702.91a",
            Self::Dethrone => "702.105a",
            Self::Renown(_) => "702.112a",
            Self::Ingest(_) => "702.115a",
            Self::Myriad(..) => "702.116a",
            Self::Melee(_) => "702.121a",
            Self::Afflict(..) => "702.130a",
            Self::Mentor => "702.134a",
            Self::Decayed => "702.147a",
            Self::Training => "702.149a",
            Self::Enlist(..) => "702.154a",
            Self::Mobilize(_) => "702.181a",
            Self::Firebending(_) => "702.189a",
            Self::Sneak(_) => "702.190b",
            Self::Ninjutsu(_) => "702.49c",
        }
    }
}

fn queue(tx: &mut Tx, o: &Object, pending: Pending) -> Result<()> {
    tx.spend()?;
    let controller = o.controller.ok_or(Stop::InvalidState {
        reason: "combatController",
    })?;
    let targeted = matches!(pending, Pending::Provoke(_) | Pending::Mentor);
    if targeted && tx.game.range.is_some() {
        return Err(unsupported("801.7", "triggerEventParticipants"));
    }
    if tx.game.waiting.len() >= 1024 {
        return Err(capacity());
    }
    tx.emit(
        &[pending.rule(), "603.2"],
        "triggered",
        json!({"source":o.id,"controller":controller,"battle23":pending}),
    );
    tx.game.waiting.push(Frame {
        battle23: Some(pending),
        cast23: None,
        counter23: None,
        source: o.id,
        controller,
        spell: false,
        pending_target: targeted.then_some(TargetKind::Creature),
        battle_trigger: false,
        resources: vec![],
        announced_x: None,
        ward_key: None,
        revealed: vec![],
        transform_epoch: None,
        condition: None,
        resolved_targets: None,
        effects: vec![],
        target_groups: vec![],
        target_group_ids: vec![],
        targets: vec![],
        target_kind: TargetKind::Any,
        distribution: vec![],
        related: None,
        related_components: vec![],
        last_known: Some(Box::new(o.front.clone())),
        last_controller: Some(controller),
        last_monstrous_x: o.status.monstrous_count,
    });
    Ok(())
}

pub(super) fn hit(tx: &mut Tx, o: &Object, seat: Seat) -> Result<()> {
    for keyword in &o.front.battle23 {
        let pending = match *keyword {
            Trait::Poisonous(n) => Pending::Poisonous(seat, n),
            Trait::Renown(n) if !o.status.battle23.renowned => Pending::Renown(n),
            Trait::Ingest => Pending::Ingest(seat),
            _ => continue,
        };
        queue(tx, o, pending)?;
    }
    Ok(())
}

pub(super) fn toxic(face: &Face) -> Result<u64> {
    face.battle23.iter().try_fold(0u64, |sum, k| match k {
        Trait::Toxic(n) => sum.checked_add(u64::from(*n)).ok_or_else(capacity),
        _ => Ok(sum),
    })
}

pub(super) fn walks(tx: &mut Tx, a: &Object, defense: (Seat, &[Object])) -> Result<bool> {
    let (seat, field) = defense;
    for k in &a.front.battle23 {
        if let Trait::Landwalk {
            subtype,
            kind,
            legendary,
        } = k
        {
            for land in field {
                tx.spend()?;
                let f = &land.front;
                if land.controller == Some(seat)
                    && f.types.contains(&Kind::Land)
                    && subtype.as_ref().is_none_or(|s| f.subtypes.contains(s))
                    && kind.is_none_or(|t| f.types.contains(&t))
                    && legendary.is_none_or(|v| f.legendary == v)
                {
                    tx.emit(
                        &["702.14c"],
                        "landwalk",
                        json!({"attacker":a.id,"land":land.id}),
                    );
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

pub(super) fn intercept(b: &Face, a: &Face) -> bool {
    let artifact = b.types.contains(&Kind::Artifact);
    let shadow = |f: &Face| f.battle23.iter().any(|k| matches!(k, Trait::Shadow));
    shadow(a) == shadow(b)
        && a.battle23.iter().all(|k| match k {
            Trait::Fear => artifact || b.colors.contains(&2),
            Trait::Intimidate => artifact || a.colors.iter().any(|c| b.colors.contains(c)),
            Trait::Horsemanship => b.battle23.iter().any(|t| matches!(t, Trait::Horsemanship)),
            Trait::Skulk => b.power <= a.power,
            _ => true,
        })
}

pub(super) fn restrictions(tx: &mut Tx, o: &Object, attacking: bool) {
    for k in &o.front.battle23 {
        let rule = match k {
            Trait::Fear if attacking => "702.36b",
            Trait::Intimidate if attacking => "702.13b",
            Trait::Horsemanship if attacking => "702.31b",
            Trait::Skulk if attacking => "702.118a",
            Trait::Shadow => "702.28b",
            Trait::Decayed if !attacking => "702.147a",
            _ => continue,
        };
        tx.emit(
            &[rule],
            "blockRestriction",
            json!({"object":o.id,"ability":k}),
        );
    }
}
