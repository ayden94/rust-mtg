use super::*;
use crate::judge_turnup21::copy_stat;
use definitions::{Characteristic, Definition};
use serde::Serialize;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct CopyExceptions {
    name: Option<String>,
    retain_name: bool,
    colors: Option<Vec<u8>>,
    retain_colors: bool,
    power: Option<i64>,
    retain_power: bool,
    toughness: Option<i64>,
    retain_toughness: bool,
    legendary: Option<bool>,
    types: Option<Vec<Kind>>,
    add_types: Vec<Kind>,
    subtypes: Option<Vec<String>>,
    add_subtypes: Vec<String>,
    without_abilities: bool,
    grant: Vec<Keyword>,
    add_abilities: Vec<Ability>,
    add_triggers: Vec<Trigger>,
}

pub(super) fn clear_abilities(face: &mut Face) {
    face.traits23 = None;
    face.cast23.clear();
    face.cipher_links.clear();
    face.combat24 = None;
    face.active23 = None;
    face.keywords.clear();
    face.hexproof_from.clear();
    face.battle23.clear();
    face.definitions.clear();
    face.protection.clear();
    face.enchant = None;
    face.abilities.clear();
    face.triggers.clear();
    face.links23.clear();
    face.counter23.clear();
    face.spell = None;
    face.mana_lane = None;
    face.morph = None;
    face.disguise = None;
    face.origin23 = None;
    face.as_transforms = None;
    face.grants_protection = None;
    face.mutate = None;
    face.additional_mutate.clear();
}

impl CopyExceptions {
    pub(in crate::protocol::game) fn apply(
        &self,
        tx: &mut Tx,
        recipient: Id,
        face: &mut Face,
    ) -> Result<()> {
        let conflict = || illegal("707.9c", "conflictingCopyException");
        if (self.retain_name && self.name.is_some())
            || (self.retain_colors && self.colors.is_some())
        {
            return Err(conflict());
        }
        let prior = copiable(&tx.game, recipient)?;
        if self.without_abilities {
            clear_abilities(face);
        }
        if self.retain_name {
            face.name = prior.name;
        } else if let Some(name) = &self.name {
            face.name.clone_from(name);
        }
        if let Some(legendary) = self.legendary {
            face.legendary = legendary;
        }
        let mut fixed = Vec::new();
        for (stat, previous, retain, set, characteristic) in [
            (
                &mut face.power,
                prior.power,
                self.retain_power,
                self.power,
                Characteristic::Power,
            ),
            (
                &mut face.toughness,
                prior.toughness,
                self.retain_toughness,
                self.toughness,
                Characteristic::Toughness,
            ),
        ] {
            let (value, excluded) = copy_stat(*stat, previous, retain, set).ok_or_else(conflict)?;
            *stat = value;
            if excluded {
                fixed.push(characteristic);
            }
        }
        if self.retain_colors || self.colors.is_some() {
            face.colors = self.colors.clone().unwrap_or(prior.colors);
            fixed.push(Characteristic::Colors);
        }
        if let Some(types) = &self.types {
            face.types.clone_from(types);
        }
        for &kind in &self.add_types {
            tx.spend()?;
            insert(&mut face.types, kind);
        }
        if face
            .types
            .iter()
            .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
            || !face.types.iter().any(|k| *k != Kind::Kindred)
        {
            return Err(illegal("110.4", "notPermanent"));
        }
        if let Some(subtypes) = &self.subtypes {
            face.subtypes.clear();
            fixed.push(Characteristic::Subtypes);
            for name in subtypes {
                tx.spend()?;
                if !subtypes::can_have(&face.types, name)? {
                    return Err(illegal("205.3", "incompatibleSubtype"));
                }
                insert(&mut face.subtypes, name.clone());
            }
        } else if self.types.is_some() {
            for name in std::mem::take(&mut face.subtypes) {
                tx.spend()?;
                if subtypes::can_have(&face.types, &name)? {
                    face.subtypes.push(name);
                }
            }
        }
        for name in &self.add_subtypes {
            tx.spend()?;
            if !subtypes::can_have(&face.types, name)? {
                return Err(illegal("205.3", "incompatibleSubtype"));
            }
            insert(&mut face.subtypes, name.clone());
        }
        // Consume the same exclusions as an imported layer-one snapshot,
        // before the result is stored and can itself become an original.
        if !fixed.is_empty() {
            face.definitions.push(Definition::CopyExcept { fixed });
            definitions::copied(face)?;
        }
        for &keyword in &self.grant {
            tx.spend()?;
            insert(&mut face.keywords, keyword);
        }
        face.abilities.extend_from_slice(&self.add_abilities);
        face.triggers.extend_from_slice(&self.add_triggers);
        admission::validate_face(face)?;
        tx.emit(
            &["613.2a", "707.9a", "707.9b", "707.9c", "707.9d"],
            "copyExceptions",
            json!({"object":recipient}),
        );
        Ok(())
    }
}
