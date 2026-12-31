use super::*;
use serde::Serialize;
use std::collections::{BTreeSet, VecDeque};

mod copies;
mod library;
mod permanent;
pub(super) use copies::{resolved, step};
pub(super) use permanent::{enter, hit};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum KeywordAbility {
    Storm,
    Epic,
    Replicate(Cost),
    Ripple(u16),
    SplitSecond,
    Gravestorm,
    Conspire,
    Cascade,
    Cipher,
    Extort,
    Prowess,
    Demonstrate,
    Casualty(i64),
    Offspring(Cost),
    Paradigm,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct History {
    pub casts: u64,
    pub graves: u64,
    resolved: BTreeSet<(Seat, String)>,
    recurring: Vec<(Id, Seat, Triggered)>,
    permutations: VecDeque<Vec<usize>>,
}
impl History {
    pub(super) fn empty(&self) -> bool {
        self.casts == 0
            && self.graves == 0
            && self.resolved.is_empty()
            && self.recurring.is_empty()
            && self.permutations.is_empty()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spell {
    #[serde(deserialize_with = "copies::spell_frame")]
    frame: Frame,
    face: Face,
    offspring: Vec<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    price_choices: Option<price23::Paid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    impending: Option<ImpendingChoice>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum ImpendingChoice {
    Regular,
    Alternative(usize),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Triggered {
    Storm(Spell, u64),
    Gravestorm(Spell),
    Paid(Spell, u64),
    Demonstrate(Spell),
    Epic(Spell),
    Paradigm(Face),
    Cipher(Id),
    Ripple(String, u16),
    Cascade(u64),
    Extort,
    Prowess,
    Offspring(Face),
}

fn enqueue(tx: &mut Tx, source: Id, controller: Seat, trigger: Triggered) {
    tx.game.waiting.push(Frame {
        source,
        controller,
        spell: false,
        effects: vec![],
        cast23: Some(Box::new(trigger)),
        battle23: None,
        counter23: None,
        targets: vec![],
        target_kind: TargetKind::Any,
        distribution: vec![],
        target_groups: vec![],
        target_group_ids: vec![],
        condition: None,
        resolved_targets: None,
        pending_target: None,
        battle_trigger: false,
        resources: vec![],
        announced_x: None,
        ward_key: None,
        revealed: vec![],
        transform_epoch: None,
        last_known: None,
        last_controller: Some(controller),
        last_monstrous_x: None,
        related: None,
        related_components: vec![],
    });
}

pub(super) fn split_second(game: &Game) -> Result<bool> {
    for f in game.stack.iter().filter(|f| f.spell) {
        if definitions::inspect(game, f.source)?
            .cast23
            .iter()
            .any(|k| matches!(k, KeywordAbility::SplitSecond))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn costs(tx: &mut Tx, f: &Frame, p: &Proposal, costs: &mut Vec<Cost>) -> Result<()> {
    let Some(face) = f.last_known.as_deref() else {
        return Err(Stop::InvalidState {
            reason: "spellFace",
        });
    };
    let mut selected = BTreeSet::new();
    for &index in &p.cast23 {
        tx.spend()?;
        let ability = face
            .cast23
            .get(index)
            .ok_or_else(|| illegal("601.2b", "keywordCost"))?;
        if !selected.insert(index) && !matches!(ability, KeywordAbility::Replicate(_)) {
            return Err(illegal("601.2b", "repeatedKeywordCost"));
        }
        let cost = match ability {
            KeywordAbility::Offspring(c) => {
                tx.game
                    .object_mut(f.source)?
                    .status
                    .offspring_paid
                    .push(index);
                c.clone()
            }
            KeywordAbility::Replicate(c) => c.clone(),
            KeywordAbility::Conspire => Cost {
                special: vec![SpecialCost::Conspire; 2],
                ..Cost::default()
            },
            KeywordAbility::Casualty(power) => Cost {
                special: vec![SpecialCost::Casualty { power: *power }],
                ..Cost::default()
            },
            _ => return Err(illegal("601.2b", "keywordCost")),
        };
        costs.push(cost);
    }
    Ok(())
}

pub(super) fn cast(tx: &mut Tx, f: &Frame, p: &Proposal, field: &[Object]) -> Result<()> {
    let face = definitions::inspect(&tx.game, f.source)?;
    let old = tx.game.cast23.casts;
    tx.game.cast23.casts = old.checked_add(1).ok_or_else(capacity)?;
    if face
        .cast23
        .iter()
        .any(|k| matches!(k, KeywordAbility::SplitSecond))
    {
        tx.emit(
            &["702.61a", "702.61b"],
            "splitSecond",
            json!({"source":f.source}),
        );
    }
    for (index, k) in face.cast23.iter().enumerate() {
        tx.spend()?;
        let spell = || copies::snapshot(&tx.game, f);
        let trigger = match k {
            KeywordAbility::Storm => Triggered::Storm(spell()?, old),
            KeywordAbility::Gravestorm => Triggered::Gravestorm(spell()?),
            KeywordAbility::Demonstrate => Triggered::Demonstrate(spell()?),
            KeywordAbility::Replicate(_)
            | KeywordAbility::Casualty(_)
            | KeywordAbility::Conspire => {
                let n = crate::judge_cast23::payments(&p.cast23, index);
                if n == 0 {
                    continue;
                }
                Triggered::Paid(spell()?, u64::try_from(n).map_err(|_| capacity())?)
            }
            KeywordAbility::Ripple(n) => Triggered::Ripple(face.name.clone(), *n),
            KeywordAbility::Cascade => Triggered::Cascade(face.mana_value),
            _ => continue,
        };
        tx.emit(
            &[
                match k {
                    KeywordAbility::Storm => "702.40a",
                    KeywordAbility::Gravestorm => "702.69a",
                    KeywordAbility::Replicate(_) => "702.56a",
                    KeywordAbility::Casualty(_) => "702.153a",
                    KeywordAbility::Conspire => "702.78a",
                    KeywordAbility::Demonstrate => "702.144a",
                    KeywordAbility::Ripple(_) => "702.60a",
                    KeywordAbility::Cascade => "702.85a",
                    _ => {
                        return Err(Stop::InvalidState {
                            reason: "castTrigger",
                        })
                    }
                },
                "603.2",
            ],
            "triggered",
            json!({"source":f.source,"controller":f.controller}),
        );
        enqueue(tx, f.source, f.controller, trigger);
    }
    for obj in field.iter().filter(|o| o.controller == Some(f.controller)) {
        for k in &obj.front.cast23 {
            let trigger = match k {
                KeywordAbility::Extort => Triggered::Extort,
                KeywordAbility::Prowess if !face.types.contains(&Kind::Creature) => {
                    Triggered::Prowess
                }
                _ => continue,
            };
            enqueue(tx, obj.id, f.controller, trigger);
        }
    }
    Ok(())
}

pub(super) fn resolve(tx: &mut Tx, f: &Frame, t: &Triggered) -> Result<()> {
    if f.spell || f.source == 0 {
        return Err(illegal("603.3", "keywordTriggerFrame"));
    }
    match t {
        Triggered::Ripple(name, n) => library::ripple(tx, f.controller, name, *n),
        Triggered::Cascade(limit) => library::cascade(tx, f.controller, *limit),
        Triggered::Extort => permanent::extort(tx, f),
        Triggered::Prowess => permanent::prowess(tx, f),
        Triggered::Offspring(face) => permanent::offspring(tx, f, face),
        Triggered::Cipher(id) => permanent::cipher(tx, f, *id),
        Triggered::Paradigm(face) => copies::cast_card_copy(tx, f.controller, face, "702.192a"),
        Triggered::Epic(s) => copies::put(tx, f.controller, s),
        Triggered::Demonstrate(s) => copies::demonstrate(tx, f.controller, s),
        Triggered::Paid(s, _) | Triggered::Storm(s, _) | Triggered::Gravestorm(s) => {
            let n = match t {
                Triggered::Paid(_, n) | Triggered::Storm(_, n) => *n,
                _ => 0,
            };
            let n = crate::judge_cast23::count(
                matches!(t, Triggered::Gravestorm(_)),
                n,
                tx.game.cast23.graves,
            );
            for _ in 0..n {
                tx.spend()?;
                copies::put(tx, f.controller, s)?;
            }
            Ok(())
        }
    }
}
