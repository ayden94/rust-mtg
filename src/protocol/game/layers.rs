use super::*;
use crate::judge_definitions::stat;
use crate::judge_layers::first_eligible;

mod copy;
mod defining;
mod subtypes;
pub use copy::CopyExceptions;

pub(super) fn creature_subtype(name: &str) -> Option<&'static str> {
    subtypes::creatures().find(|s| s.eq_ignore_ascii_case(name))
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Layer {
    Copy,
    Control,
    Text,
    Types,
    Colors,
    Abilities,
    Define,
    Set,
    Adjust,
    Switch,
}

fn layer(change: &Modification) -> Layer {
    match change {
        Modification::BorgArtifactCreature => Layer::Types,
        Modification::Copy(_) => Layer::Copy,
        Modification::Control(_) => Layer::Control,
        Modification::ReplaceSubtype { .. } | Modification::ReplaceText(_) => Layer::Text,
        Modification::AddType(_) | Modification::RemoveType(_) | Modification::AddSubtype(_) => {
            Layer::Types
        }
        Modification::SetColors(_) => Layer::Colors,
        Modification::Grant(_)
        | Modification::Remove(_)
        | Modification::LoseAbilities
        | Modification::CipherLink(_) => Layer::Abilities,
        Modification::Define { .. } => Layer::Define,
        Modification::Set { .. } | Modification::SetPower(_) | Modification::SetToughness(_) => {
            Layer::Set
        }
        Modification::Adjust { .. } => Layer::Adjust,
        Modification::Switch => Layer::Switch,
    }
}

pub(super) fn selects(selector: &Selector, object: &Object) -> bool {
    match selector {
        Selector::Sector(sector) => object
            .status
            .traits23
            .as_ref()
            .is_some_and(|s| s.sector == Some(*sector)),
        Selector::Paired(paired) => {
            matches!(object.status.links23, Some(links23::Link::Paired { .. })) == *paired
        }
        Selector::Active23(marker) => marker.matches(&object.status),
        Selector::Named(names) => names.contains(&object.front.name),
        Selector::Transformed(expected) => {
            crate::judge_faces22::transformed(
                object.zone == Zone::Battlefield,
                object.back.is_some(),
                object.status.transformed,
                object.status.face_down,
                object.status.merged.is_some() || object.status.melded.is_some(),
            ) == *expected
        }
        Selector::AssimilatedWith { source, link } => {
            object.status.assimilated.contains(&(*source, *link))
        }
        Selector::All => true,
        Selector::Object(id) => *id == object.id,
        Selector::Controller(seat) => Some(*seat) == object.controller,
        Selector::Tapped(tapped) => object.status.tapped == *tapped,
        Selector::Token(token) => object.token == *token,
        Selector::Type(kind) => object.front.types.contains(kind),
        Selector::Subtype(name) => object.front.subtypes.contains(name),
        Selector::Color(color) => object.front.colors.contains(color),
        Selector::Keyword(keyword) => {
            object.front.keywords.contains(keyword)
                || (*keyword == Keyword::Hexproof && !object.front.hexproof_from.is_empty())
        }
        Selector::Both(left, right) => selects(left, object) && selects(right, object),
    }
}

fn insert<T: PartialEq>(values: &mut Vec<T>, value: T) {
    if !values.contains(&value) {
        values.push(value);
    }
}

// Walk only typed subtype positions in the serialized DSL. In particular
// card names and arbitrary strings in nested token/ability definitions stay put.
fn rewrite(value: &mut Value, from: &str, to: &str, marks: &mut Vec<bool>) {
    fn word(value: &mut Value, from: &str, to: &str, marks: &mut Vec<bool>) {
        let hit = value.as_str() == Some(from);
        marks.push(hit);
        if hit {
            *value = Value::String(to.to_owned());
        }
    }
    match value {
        Value::Object(fields) => {
            for (key, child) in fields.iter_mut() {
                match key.as_str() {
                    "subtype" | "addSubtype" | "bandsWithOther" => word(child, from, to, marks),
                    "replaceSubtype" => {
                        for field in ["from", "to"] {
                            word(&mut child[field], from, to, marks);
                        }
                    }
                    "subtypes" | "addSubtypes" => {
                        if let Some(list) = child.as_array_mut() {
                            let mut unique = Vec::new();
                            for mut name in list.drain(..) {
                                word(&mut name, from, to, marks);
                                insert(&mut unique, name);
                            }
                            *list = unique;
                        }
                    }
                    _ => rewrite(child, from, to, marks),
                }
            }
        }
        Value::Array(items) => {
            for child in items {
                rewrite(child, from, to, marks);
            }
        }
        _ => {}
    }
}

fn replace_words<T: serde::Serialize + serde::de::DeserializeOwned>(
    data: &mut T,
    from: &str,
    to: &str,
) -> Result<Vec<bool>> {
    let mut value = serde_json::to_value(&*data).map_err(|_| capacity())?;
    let mut marks = Vec::new();
    rewrite(&mut value, from, to, &mut marks);
    *data = serde_json::from_value(value).map_err(|_| capacity())?;
    Ok(marks)
}

#[derive(Clone)]
struct Field<'a> {
    game: &'a Game,
    objects: Vec<Object>,
    timestamps: Vec<u64>,
    effects: Vec<LayerEffect>,
    registered_effects: usize,
    // A static effect's ability can disappear before its first applicable layer.
    // Locks deliberately take precedence once that effect has started.
    silenced: Vec<bool>,
    locked: Vec<Option<Vec<usize>>>,
}

impl Field<'_> {
    fn targets(&self, index: usize) -> Option<Vec<usize>> {
        if let Some(targets) = &self.locked[index] {
            return Some(targets.clone());
        }
        let e = &self.effects[index];
        let mut controller = None;
        if let Some(id) = e.source {
            let i = self
                .objects
                .iter()
                .position(|o| o.zone == Zone::Battlefield && o.id == id)?;
            if self.silenced[i] {
                return None;
            }
            if self.game.seats26.is_some() {
                controller = self.objects[i].controller;
            }
        }
        Some(
            self.objects
                .iter()
                .enumerate()
                .filter(|(_, o)| o.zone == Zone::Battlefield && selects(&e.selector, o))
                .filter(|(_, o)| controller.is_none_or(|p| range::reaches_object(self.game, p, o)))
                .map(|(i, _)| i)
                .collect(),
        )
    }

    fn apply(&mut self, i: usize, part: Layer, targets: &[usize]) -> Result<Vec<bool>> {
        let mut marks = Vec::new();
        let changes = self.effects[i].changes.clone();
        for change in changes.iter().filter(|m| layer(m) == part) {
            for &j in targets {
                let object = &mut self.objects[j];
                let face = &mut object.front;
                match change {
                    Modification::BorgArtifactCreature => {
                        insert(&mut face.types, Kind::Artifact);
                        insert(&mut face.types, Kind::Creature);
                        let mut kept = Vec::new();
                        for subtype in face.subtypes.drain(..) {
                            if !subtypes::can_have(&[Kind::Creature], &subtype)? {
                                kept.push(subtype);
                            }
                        }
                        kept.push("Borg".to_owned());
                        face.subtypes = kept;
                    }
                    Modification::Copy(copy) => {
                        face.clone_from(copy);
                        definitions::copied(face)?;
                        self.timestamps[j] = self.effects[i].timestamp.max(object.status.timestamp);
                        // Registered sources describe the materialized face, not
                        // the card underneath its stored copy snapshot.
                        self.silenced[j] = i < self.registered_effects;
                    }
                    Modification::Control(s) => object.controller = Some(*s),
                    Modification::ReplaceText(text) => {
                        face.traits23.clone_from(&text.traits23);
                        face.links23.clone_from(&text.links23);
                        face.cast23.clone_from(&text.cast23);
                        face.combat24 = text.combat24;
                        face.battle23.clone_from(&text.battle23);
                        face.active23.clone_from(&text.active23);
                        face.keywords.clone_from(&text.keywords);
                        face.hexproof_from.clone_from(&text.hexproof_from);
                        face.protection.clone_from(&text.protection);
                        face.enchant.clone_from(&text.enchant);
                        face.abilities.clone_from(&text.abilities);
                        face.triggers.clone_from(&text.triggers);
                        face.counter23.clone_from(&text.counter23);
                        face.spell.clone_from(&text.spell);
                        face.mana_lane = text.mana_lane;
                        face.morph.clone_from(&text.morph);
                        face.disguise.clone_from(&text.disguise);
                        face.origin23.clone_from(&text.origin23);
                        face.as_transforms.clone_from(&text.as_transforms);
                        face.grants_protection.clone_from(&text.grants_protection);
                        face.mutate.clone_from(&text.mutate);
                        face.additional_mutate.clone_from(&text.additional_mutate);
                        face.definitions.clone_from(&text.definitions);
                        self.silenced[j] = true;
                    }
                    Modification::ReplaceSubtype { from, to } => {
                        marks.extend(replace_words(face, from, to)?);
                        for e in &mut self.effects {
                            if e.source == Some(object.id) {
                                marks.extend(replace_words(&mut e.selector, from, to)?);
                                marks.extend(replace_words(&mut e.changes, from, to)?);
                            }
                        }
                    }
                    Modification::AddType(k) => insert(&mut face.types, *k),
                    Modification::RemoveType(k) => {
                        if face.types.contains(k) {
                            face.types.retain(|x| x != k);
                            let mut kept = Vec::new();
                            for s in face.subtypes.drain(..) {
                                if subtypes::can_have(&face.types, &s)? {
                                    kept.push(s);
                                }
                            }
                            face.subtypes = kept;
                        }
                    }
                    Modification::AddSubtype(s) => {
                        let allowed = subtypes::can_have(&face.types, s)?;
                        marks.push(allowed);
                        if allowed {
                            insert(&mut face.subtypes, s.clone());
                        }
                    }
                    Modification::SetColors(colors) => face.colors.clone_from(colors),
                    Modification::Grant(k) => insert(&mut face.keywords, *k),
                    Modification::CipherLink(card) => insert(&mut face.cipher_links, *card),
                    Modification::Remove(k) => {
                        face.keywords.retain(|x| x != k);
                        if *k == Keyword::Hexproof {
                            face.hexproof_from.clear();
                        }
                    }
                    Modification::LoseAbilities => {
                        copy::clear_abilities(face);
                        self.silenced[j] = true;
                    }
                    Modification::Define { power, toughness } => {
                        face.power = *power;
                        face.toughness = *toughness;
                    }
                    Modification::Set { power, toughness } => {
                        face.power = stat(face.power, None, Some(*power));
                        face.toughness = stat(face.toughness, None, Some(*toughness));
                    }
                    Modification::Adjust { power, toughness } => {
                        face.power = face.power.checked_add(*power).ok_or_else(capacity)?;
                        face.toughness = face
                            .toughness
                            .checked_add(*toughness)
                            .ok_or_else(capacity)?;
                    }
                    Modification::SetPower(value) => face.power = *value,
                    Modification::SetToughness(value) => face.toughness = *value,
                    Modification::Switch => std::mem::swap(&mut face.power, &mut face.toughness),
                }
            }
        }
        Ok(marks)
    }

    fn signature(
        &self,
        i: usize,
        part: Layer,
        targets: &Option<Vec<usize>>,
    ) -> Result<(Value, Vec<bool>)> {
        let mut copy = self.clone();
        let marks = match targets {
            Some(ids) => copy.apply(i, part, ids)?,
            None => Vec::new(),
        };
        Ok((json!(self.effects[i]), marks))
    }

    fn next(&self, pending: &[usize], part: Layer, budget: &mut usize) -> Result<usize> {
        let n = pending.len();
        // The API is a pure projection without a Tx/fuel parameter. Bound its
        // dependency graph work explicitly, before allocating the matrices.
        let cost = n
            .checked_mul(n)
            .and_then(|v| v.checked_mul(n.max(self.objects.len()).max(self.effects.len())))
            .ok_or_else(capacity)?;
        *budget = budget.checked_sub(cost).ok_or_else(capacity)?;
        if n == 1
            || matches!(
                part,
                Layer::Define | Layer::Set | Layer::Adjust | Layer::Switch
            )
        {
            // No selector or source condition reads numeric P/T.
            return Ok(0);
        }
        let before: Vec<_> = pending.iter().map(|&i| self.targets(i)).collect();
        let mut edges = vec![vec![false; n]; n];
        for (a, &prerequisite) in pending.iter().enumerate() {
            let Some(targets) = &before[a] else { continue };
            let mut preview = self.clone();
            preview.apply(prerequisite, part, targets)?;
            for (b, &dependent) in pending.iter().enumerate().filter(|(b, _)| *b != a) {
                let after = preview.targets(dependent);
                edges[b][a] = before[b] != after
                    || (matches!(part, Layer::Text | Layer::Types)
                        && self.signature(dependent, part, &before[b])?
                            != preview.signature(dependent, part, &after)?);
            }
        }
        Self::eligible(&edges)
    }

    fn eligible(edges: &[Vec<bool>]) -> Result<usize> {
        let n = edges.len();
        let mut path = edges.to_vec();
        for via in 0..n {
            for a in 0..n {
                if path[a][via] {
                    for b in 0..n {
                        let tail = path[via][b];
                        path[a][b] |= tail;
                    }
                }
            }
        }
        let eligible: Vec<_> = (0..n)
            .map(|i| (0..n).all(|j| !edges[i][j] || path[j][i]))
            .collect();
        first_eligible(&eligible).ok_or(Stop::Indeterminate {
            rule: "613.8b",
            reason: "noEligibleEffect",
        })
    }
}

fn project(game: &Game, through: Layer, inspect: Option<Object>) -> Result<Vec<Object>> {
    let mut effects = game.layers.clone();
    formats26::project(game, &mut effects)?;
    let mut objects: Vec<_> = game
        .objects
        .iter()
        .filter(|o| o.zone == Zone::Battlefield && !traits23::phased_out(o))
        .cloned()
        .collect();
    for o in &mut objects {
        if o.status.active23.reconfigured && o.status.attached_to.is_some() {
            effects.push(LayerEffect {
                id: o.id,
                timestamp: o.status.timestamp,
                source: None,
                selector: Selector::Object(o.id),
                changes: vec![Modification::RemoveType(Kind::Creature)],
                until_end: false,
            });
        }
        if let Some(mate) = &o.status.melded {
            // Project the designation without moving it between physical cards.
            o.commander |= mate.commander;
            let mana_value = if through == Layer::Copy {
                0
            } else {
                o.front
                    .mana_value
                    .checked_add(mate.front.mana_value)
                    .ok_or_else(capacity)?
            };
            o.front = o
                .meld
                .as_ref()
                .and_then(|m| m.combined.as_deref())
                .ok_or(Stop::InvalidState {
                    reason: "missingCombinedFace",
                })?
                .clone();
            o.front.mana_value = mana_value;
        }
        if o.status.origin23 == Some(origin23::History::Prototype) {
            origin23::prototype(&mut o.front)?;
        }
        if o.status.transformed {
            o.front = o.back.clone().ok_or(Stop::InvalidState {
                reason: "missingBackFace",
            })?;
        }
        if let Some(copy) = &o.status.copy {
            effects.push(LayerEffect {
                id: o.id,
                timestamp: o.status.timestamp,
                source: None,
                selector: Selector::Object(o.id),
                changes: vec![Modification::Copy(copy.clone())],
                until_end: false,
            });
        }
        if let Some(merge) = &o.status.merged {
            effects.push(LayerEffect {
                id: o.id,
                timestamp: merge.timestamp,
                source: None,
                selector: Selector::Object(o.id),
                changes: vec![Modification::Copy(Box::new(merge.face(&o.front)?))],
                until_end: false,
            });
        }
    }
    for card in game.objects.iter().filter(|o| o.zone == Zone::Exile) {
        if let Some(host) = card.status.encoded_on {
            effects.push(LayerEffect {
                id: card.id,
                timestamp: card.status.timestamp,
                source: None,
                selector: Selector::Object(host),
                changes: vec![Modification::CipherLink(card.id)],
                until_end: false,
            });
        }
    }
    objects.extend(inspect);
    for object in &objects {
        definitions::validate(&object.front)?;
    }
    let mut field = Field {
        game,
        silenced: vec![false; objects.len()],
        timestamps: objects.iter().map(|o| o.status.timestamp).collect(),
        objects,
        locked: vec![None; effects.len()],
        effects,
        registered_effects: game.layers.len(),
    };
    let mut budget = 4_000_000;
    for part in [
        Layer::Copy,
        Layer::Control,
        Layer::Text,
        Layer::Types,
        Layer::Colors,
        Layer::Abilities,
        Layer::Define,
        Layer::Set,
        Layer::Adjust,
        Layer::Switch,
    ] {
        if part == Layer::Types || part == Layer::Abilities {
            if part == Layer::Abilities {
                traits23::agendas(game, &mut field.objects);
            }
            for object in &mut field.objects {
                traits23::project(game, object, part == Layer::Types)?;
            }
        }
        if matches!(part, Layer::Types | Layer::Colors | Layer::Define) {
            field.define(game, part, &mut budget)?;
        }
        if part == Layer::Types {
            for o in &mut field.objects {
                if o.status.bestowed {
                    links23::bestow_face(&mut o.front);
                }
            }
        }
        if part == Layer::Types {
            for o in &mut field.objects {
                if o.zone == Zone::Battlefield && counter23::impending(o) {
                    o.front.types.retain(|k| *k != Kind::Creature);
                    o.front.subtypes.retain(|s| creature_subtype(s).is_none());
                }
            }
        }
        if part == Layer::Abilities {
            for o in &mut field.objects {
                for ability in &o.front.counter23 {
                    if let counter23::Profile::Backup { below, .. } = ability {
                        for &keyword in below {
                            insert(&mut o.front.keywords, keyword);
                        }
                    }
                }
            }
        }
        if part == Layer::Abilities {
            for o in &mut field.objects {
                if o.zone == Zone::Battlefield {
                    origin23::grant(o);
                }
            }
        }
        let mut pending: Vec<_> = field
            .effects
            .iter()
            .enumerate()
            .filter(|(_, e)| e.changes.iter().any(|m| layer(m) == part))
            .map(|(i, _)| i)
            .collect();
        pending.sort_by_key(|&i| {
            let e = &field.effects[i];
            e.source
                .and_then(|id| field.objects.iter().find(|o| o.id == id))
                .map_or(e.timestamp, |o| e.timestamp.max(o.status.timestamp))
        });
        while !pending.is_empty() {
            let next = field.next(&pending, part, &mut budget)?;
            let i = pending.remove(next);
            if let Some(ids) = field.targets(i) {
                field.apply(i, part, &ids)?;
                field.locked[i] = Some(ids);
            }
        }
        if part == Layer::Copy {
            for (i, o) in field.objects.iter_mut().enumerate() {
                if o.zone == Zone::Battlefield && o.status.face_down {
                    o.front = origin23::masked(
                        o.status.concealed == Some(hidden22::Origin::Cloak)
                            || o.status.origin23 == Some(origin23::History::Disguise),
                    );
                    field.silenced[i] = true;
                }
            }
        }
        if part == through && matches!(part, Layer::Copy | Layer::Text) {
            break;
        }
        if part == Layer::Types {
            for o in &mut field.objects {
                if o.zone == Zone::Battlefield {
                    subtypes::intrinsic_mana(&mut o.front)?;
                    if seats26::emperor(game) && o.front.types.contains(&Kind::Creature) {
                        o.front.abilities.push(Ability {
                            target_kind: TargetKind::Teammate,
                            min_targets: 1,
                            max_targets: 1,
                            sorcery_only: true,
                            cost: Some(Cost {
                                tap: true,
                                ..Cost::default()
                            }),
                            effects: vec![Effect::Deploy {}],
                            ..Ability::default()
                        });
                    }
                    if variant22::ring(game, o).is_some() {
                        o.front.legendary = true;
                    }
                }
            }
        }
        if part == Layer::Adjust {
            for o in &mut field.objects {
                if o.zone != Zone::Battlefield {
                    continue;
                }
                let delta = i128::from(o.status.plus) - i128::from(o.status.minus);
                for stat in [&mut o.front.power, &mut o.front.toughness] {
                    *stat = i64::try_from(i128::from(*stat) + delta).map_err(|_| capacity())?;
                }
            }
        }
    }
    Ok(field.objects)
}

pub(super) fn evaluate(game: &Game) -> Result<Vec<Object>> {
    let mut field = project(game, Layer::Switch, None)?;
    for o in &field {
        if o.front.types.contains(&Kind::Battle) {
            for subtype in &o.front.subtypes {
                if !subtypes::can_have(&o.front.types, subtype)? {
                    return Err(unsupported("205.3q", "battleSubtype"));
                }
            }
        }
    }
    attachments::project(&mut field)?;
    Ok(field)
}

pub(super) fn inspect_card(game: &Game, card: Object) -> Result<Face> {
    project(game, Layer::Switch, Some(card))?
        .pop()
        .map(|o| o.front)
        .ok_or(Stop::InvalidState {
            reason: "missingInspectedCard",
        })
}

pub(super) fn copiable(game: &Game, id: Id) -> Result<Face> {
    project(game, Layer::Copy, None)?
        .into_iter()
        .find(|o| o.id == id)
        .map(|o| o.front)
        .ok_or_else(|| illegal("707.2", "noBattlefieldOriginal"))
}

pub(super) fn text_snapshot(game: &Game) -> Result<Vec<Object>> {
    project(game, Layer::Text, None)
}
