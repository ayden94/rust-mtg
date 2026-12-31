use super::*;
use crate::judge_objects21 as kernel;
use serde::Serialize;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Half {
    Left,
    Right,
}

pub(super) fn validate_split(card: &Object, right: &Face) -> Result<()> {
    if card.back.is_some() || card.token || card.zone == Zone::Battlefield {
        return Err(Stop::InvalidState {
            reason: "splitLayout",
        });
    }
    if card.status.copy.is_some() || (card.status.face_down && card.zone != Zone::Exile) {
        return Err(unsupported("709.3b", "splitOrientationOrCopy"));
    }
    for face in [&card.front, right] {
        if !face
            .types
            .iter()
            .any(|t| matches!(t, Kind::Instant | Kind::Sorcery))
            || face
                .types
                .iter()
                .any(|t| !matches!(t, Kind::Instant | Kind::Sorcery | Kind::Kindred))
        {
            return Err(unsupported("709.5", "permanentSplit"));
        }
        if face.morph.is_some()
            || face.disguise.is_some()
            || face.mutate.is_some()
            || !face.additional_mutate.is_empty()
            || face.enchant.is_some()
            || face.mana_lane.is_some()
        {
            return Err(unsupported("709.4", "splitAbility"));
        }
    }
    printed(card).map(|_| ())
}

fn union<T: PartialEq + Clone>(left: &mut Vec<T>, right: &[T]) {
    for item in right {
        if !left.contains(item) {
            left.push(item.clone());
        }
    }
}

fn abilities(face: &mut Face, other: &Face) -> Result<()> {
    if let Some(conditions) = other.combat24 {
        if face.combat24.is_some() {
            return Err(unsupported("113.2c", "multipleCombatProfiles"));
        }
        face.combat24 = Some(conditions);
    }
    if let Some(beam) = &other.active23 {
        if face.active23.is_some() {
            return Err(unsupported("113.2c", "multipleBeamProfiles"));
        }
        face.active23 = Some(beam.clone());
    }
    face.battle23.extend_from_slice(&other.battle23);
    face.links23.extend_from_slice(&other.links23);
    face.cast23.extend_from_slice(&other.cast23);
    face.abilities.extend_from_slice(&other.abilities);
    face.triggers.extend_from_slice(&other.triggers);
    face.counter23.extend_from_slice(&other.counter23);
    face.keywords.extend_from_slice(&other.keywords);
    face.hexproof_from.extend_from_slice(&other.hexproof_from);
    face.protection.extend_from_slice(&other.protection);
    face.definitions.extend_from_slice(&other.definitions);
    Ok(())
}

// Physical faces stay separate, including when a fused spell uses both.
pub(super) fn printed(card: &Object) -> Result<Cow<'_, Face>> {
    let Some(right) = card.split.as_deref() else {
        return Ok(Cow::Borrowed(&card.front));
    };
    let (left, include_right) = kernel::halves(
        card.zone == Zone::Stack && card.status.origin23 != Some(origin23::History::Fused),
        card.status.half.map(|h| h == Half::Right),
    )
    .ok_or(Stop::InvalidState {
        reason: "splitHalf",
    })?;
    if !left {
        return Ok(Cow::Borrowed(right));
    }
    if !include_right {
        return Ok(Cow::Borrowed(&card.front));
    }
    if card.status.origin23 == Some(origin23::History::Fused) {
        return origin23::fuse(card).map(Cow::Owned);
    }
    combined(card, right).map(Cow::Owned)
}

pub(super) fn combined(card: &Object, right: &Face) -> Result<Face> {
    let mut face = card.front.clone();
    face.spell = None;
    face.mana_value = face
        .mana_value
        .checked_add(right.mana_value)
        .ok_or_else(capacity)?;
    face.legendary |= right.legendary;
    face.world |= right.world;
    union(&mut face.types, &right.types);
    union(&mut face.colors, &right.colors);
    union(&mut face.subtypes, &right.subtypes);
    abilities(&mut face, right)?;
    Ok(face)
}

pub(super) fn describe(card: &Object, face: &mut Value, project: impl Fn(&Face) -> Value) {
    if let Some(right) = &card.split {
        if (card.zone != Zone::Stack || card.status.origin23 == Some(origin23::History::Fused))
            && !card.status.face_down
        {
            face["names"] = json!([card.front.name, right.name]);
            face["halves"] = json!([project(&card.front), project(right)]);
        }
    }
}

pub(super) fn select(card: &mut Object, half: Option<Half>) -> Result<()> {
    match (&card.split, half) {
        (None, None) => return Ok(()),
        (None, Some(_)) => return Err(illegal("709.3", "notSplit")),
        (Some(_), None) => return Err(illegal("709.3", "chooseHalf")),
        (Some(right), Some(Half::Right)) => card.front.clone_from(right),
        (Some(_), Some(Half::Left)) => {}
    }
    Ok(())
}

// The top physical piece occupies Object's ordinary card/front/token slots.
// Buried pieces share its owner and have no object IDs or independent status.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub card: Id,
    pub front: Face,
    #[serde(default)]
    pub token: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Merge {
    pub timestamp: u64,
    pub under: Vec<Component>,
}

impl Merge {
    pub(super) fn face(&self, top: &Face) -> Result<Face> {
        let mut face = top.clone();
        for component in &self.under {
            let other = &component.front;
            abilities(&mut face, other)?;
            if other.morph.is_some() && face.morph.is_some()
                || other.disguise.is_some() && face.disguise.is_some()
                || other.mana_lane.is_some() && face.mana_lane.is_some()
                || other.enchant.is_some()
            {
                return Err(unsupported("702.140e", "multipleAbilityProfiles"));
            }
            face.mana_lane = face.mana_lane.or(other.mana_lane);
            face.morph = face.morph.or_else(|| other.morph.clone());
            face.disguise = face.disguise.or_else(|| other.disguise.clone());
            if let Some(cost) = &other.mutate {
                if face.mutate.is_none() {
                    face.mutate = Some(cost.clone());
                } else {
                    face.additional_mutate.push(cost.clone());
                }
            }
            face.additional_mutate
                .extend_from_slice(&other.additional_mutate);
        }
        Ok(face)
    }
}

pub(super) fn latest(o: &Object) -> u64 {
    o.status
        .timestamp
        .max(o.status.merged.as_ref().map_or(0, |m| m.timestamp))
}

pub(super) fn contains(o: &Object, card: Id) -> bool {
    o.card == card
        || o.status
            .merged
            .as_ref()
            .is_some_and(|m| m.under.iter().any(|c| c.card == card))
}

fn supported(o: &Object) -> Result<()> {
    if o.meld.is_some() {
        return Err(unsupported("731.2", "meldComponent"));
    }
    if o.status.face_down {
        return Err(unsupported("731.2e", "faceDownComponent"));
    }
    if o.back.is_some() {
        return Err(unsupported("731.2i", "doubleFacedComponent"));
    }
    if o.commander {
        return Err(unsupported("903.3c", "commanderComponent"));
    }
    if o.split.is_some()
        || o.front
            .types
            .iter()
            .any(|t| matches!(t, Kind::Instant | Kind::Sorcery))
    {
        return Err(unsupported("731.2g", "nonpermanentComponent"));
    }
    Ok(())
}

pub(super) fn validate_merge(o: &Object, merge: &Merge) -> Result<()> {
    supported(o)?;
    if o.zone != Zone::Battlefield
        || merge.under.is_empty()
        || merge.timestamp == 0
        || merge.under.iter().any(|c| {
            c.front
                .types
                .iter()
                .any(|t| matches!(t, Kind::Instant | Kind::Sorcery))
        })
    {
        return Err(Stop::InvalidState {
            reason: "mergedLayout",
        });
    }
    Ok(())
}

pub(super) fn validate_spell(o: &Object) -> Result<()> {
    if o.zone != Zone::Stack
        || o.front.mutate.is_none()
        || !o.front.types.contains(&Kind::Creature)
        || o.status.copy.is_some()
        || o.token
    {
        return Err(Stop::InvalidState {
            reason: "mutatingSpell",
        });
    }
    supported(o)
}

pub(super) fn mutation(card: &Object, mut spell: Ability, p: &Proposal) -> Result<Ability> {
    if p.alternative.is_some() || !card.front.types.contains(&Kind::Creature) {
        return Err(illegal("702.140a", "mutateCost"));
    }
    supported(card)?;
    if spell.max_targets != 0
        || spell.selection.is_some()
        || !spell.modes.is_empty()
        || !spell.effects.is_empty()
        || spell.divide.is_some()
    {
        return Err(unsupported("702.140c", "mutateSpellProgram"));
    }
    spell.cost = Some(
        card.front
            .mutate
            .clone()
            .ok_or_else(|| illegal("702.140a", "noMutate"))?,
    );
    spell.min_targets = 1;
    spell.max_targets = 1;
    spell.target_kind = TargetKind::Creature;
    Ok(spell)
}

pub(super) fn host(game: &Game, frame: &Frame) -> Result<Option<Object>> {
    let [target] = frame.targets.as_slice() else {
        return Ok(None);
    };
    mutation_host(game, frame.source, target)
}

pub(super) fn mutation_host(game: &Game, source: Id, target: &Target) -> Result<Option<Object>> {
    let Target::Object(announced) = target else {
        return Ok(None);
    };
    let owner = game.object(source)?.owner;
    Ok(layers::evaluate(game)?.into_iter().find(|o| {
        kernel::host(kernel::Candidate {
            announced: *announced,
            current: o.id,
            spell_owner: owner,
            owner: o.owner,
            creature: o.front.types.contains(&Kind::Creature),
            human: o
                .front
                .subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case("Human")),
        })
        .is_some()
    }))
}

pub(super) fn resolve(tx: &mut Tx, f: &Frame, target_legal: bool) -> Result<()> {
    let target = if target_legal {
        host(&tx.game, f)?
    } else {
        None
    };
    let Some(before) = target else {
        tx.emit(&["702.140b"], "mutateFallback", json!({"source":f.source}));
        zones::relocate(
            tx,
            Movement {
                id: f.source,
                zone: Zone::Battlefield,
                player: f.controller,
                bottom: false,
            },
        )?;
        return Ok(());
    };
    let id = before.id;
    supported(tx.game.object(id)?)?;
    let top = tx.choose(
        f.controller,
        "702.140c",
        vec![json!("top"), json!("bottom")],
    )? == 0;
    let timestamp = zones::timestamp(&tx.game, 0)?;
    let index = tx
        .game
        .objects
        .iter()
        .position(|o| o.id == f.source && o.zone == Zone::Stack)
        .ok_or(Stop::InvalidState {
            reason: "missingMutatingSpell",
        })?;
    let spell = tx.game.objects.remove(index);
    let mut piece = Component {
        card: spell.card,
        front: spell.front,
        token: spell.token,
    };
    let host = tx.game.object_mut(id)?;
    let merge = host.status.merged.get_or_insert_with(|| Merge {
        timestamp,
        under: Vec::new(),
    });
    merge.timestamp = timestamp;
    if top {
        std::mem::swap(&mut host.front, &mut piece.front);
        std::mem::swap(&mut host.card, &mut piece.card);
        std::mem::swap(&mut host.token, &mut piece.token);
        merge.under.insert(0, piece);
    } else {
        merge.under.push(piece);
    }
    effects::permanents::update_combat(tx, &before)?;
    tx.emit(
        &[
            "702.140c", "702.140d", "702.140e", "731.2", "731.2a", "731.2b", "731.2c", "731.2d",
        ],
        "merged",
        json!({"source":f.source,"object":id,"top":top,"timestamp":timestamp}),
    );
    let field = layers::evaluate(&tx.game)?;
    let current = field
        .iter()
        .find(|o| o.id == id)
        .ok_or(Stop::InvalidState {
            reason: "mergedObject",
        })?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event: Signal::Mutates,
            actor: current.controller.unwrap_or(current.owner),
            object: Some(id),
            related: Some(id),
        },
    )
}
