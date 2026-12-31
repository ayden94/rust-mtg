use super::*;
use crate::judge_definitions::{formula, keep_stats};
use serde::Serialize;

// A definition belongs to the face, never to an arbitrary layer source.
// Queries select inputs, not recipients: even an empty result defines a value.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Definition {
    Stats {
        power: Option<Formula>,
        toughness: Option<Formula>,
    },
    Colors {
        colors: Vec<u8>,
    },
    ColorsOf {
        permanents: Query,
    },
    Changeling {},
    Devoid {},
    Subtypes {
        subtypes: Vec<String>,
    },
    CreatureTypesOf {
        permanents: Query,
    },
    // Only legal on a layer-1 copy snapshot. Its fixed values are the
    // corresponding fields of the snapshot, not another continuous effect.
    CopyExcept {
        fixed: Vec<Characteristic>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Characteristic {
    Power,
    Toughness,
    Colors,
    Subtypes,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Formula {
    base: Quantity,
    #[serde(default)]
    offset: i64,
    #[serde(default = "one")]
    multiplier: i32,
}

fn one() -> i32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
enum Quantity {
    Unknown,
    Life,
    Constant(i64),
    Permanents(Query),
    Cards(Cards),
    CardTypes(Cards),
    Colors(Query),
    GreatestOtherPower(Query),
    GreatestOtherToughness(Query),
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Scope {
    #[default]
    All,
    You,
    Opponents,
}

impl Scope {
    fn includes(self, game: &Game, you: Seat, player: Seat) -> bool {
        match self {
            Self::All => true,
            Self::You => you == player,
            Self::Opponents => game.opponents(you, player),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Query {
    scope: Scope,
    other: bool,
    selector: Selector,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            scope: Scope::All,
            other: false,
            selector: Selector::All,
        }
    }
}

impl Query {
    pub(super) fn matches(&self, game: &Game, source: &Object, candidate: &Object) -> bool {
        candidate.zone == Zone::Battlefield
            && (game.seats26.is_none()
                || range::reaches_object(
                    game,
                    source.controller.unwrap_or(source.owner),
                    candidate,
                ))
            && (!self.other || candidate.id != source.id)
            && self.scope.includes(
                game,
                source.controller.unwrap_or(source.owner),
                candidate.controller.unwrap_or(candidate.owner),
            )
            && layers::selects(&self.selector, candidate)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Cards {
    zone: Zone,
    #[serde(default)]
    scope: Scope,
    #[serde(default)]
    other: bool,
    #[serde(rename = "type")]
    card_type: Option<Kind>,
}

impl Cards {
    fn count(&self, game: &Game, source: &Object, distinct: bool) -> Result<usize> {
        match self.zone {
            Zone::Graveyard | Zone::Command | Zone::Exile => {}
            Zone::Library | Zone::Hand if !distinct && self.card_type.is_none() => {}
            _ => return Err(unsupported("604.3", "cardQueryZoneOrVisibility")),
        }
        let you = source.controller.unwrap_or(source.owner);
        let mut count = 0;
        let mut kinds = std::collections::HashSet::new();
        for card in &game.objects {
            if card.zone != self.zone
                || game.seats26.is_some() && !range::in_range(game, you, card.owner)
                || card.token
                || (self.other && source.id == card.id)
                || !self.scope.includes(game, you, card.owner)
            {
                continue;
            }
            if card.status.face_down {
                if self.card_type.is_none() {
                    count += 1;
                }
                continue;
            }
            let face = objects21::printed(card)?;
            if self.card_type.is_none_or(|k| face.types.contains(&k)) {
                count += 1;
                if distinct {
                    kinds.extend(face.types.iter().copied());
                }
            }
        }
        Ok(if distinct { kinds.len() } else { count })
    }
}

impl Formula {
    pub(super) fn reads_stats(&self) -> bool {
        matches!(
            self.base,
            Quantity::GreatestOtherPower(_) | Quantity::GreatestOtherToughness(_)
        )
    }

    pub(super) fn evaluate(&self, game: &Game, source: &Object, field: &[Object]) -> Result<i64> {
        let you = source.controller.unwrap_or(source.owner);
        let count = |n| i64::try_from(n).map(Some).map_err(|_| capacity());
        let base = match &self.base {
            Quantity::Unknown => None,
            Quantity::Life => Some(game.player(you)?.life),
            Quantity::Constant(n) => Some(*n),
            Quantity::GreatestOtherPower(query) | Quantity::GreatestOtherToughness(query) => {
                let power = matches!(self.base, Quantity::GreatestOtherPower(_));
                let stats: Vec<_> = field
                    .iter()
                    .filter(|o| {
                        o.id != source.id
                            && o.front.types.contains(&Kind::Creature)
                            && query.matches(game, source, o)
                    })
                    .map(|o| {
                        if power {
                            o.front.power
                        } else {
                            o.front.toughness
                        }
                    })
                    .collect();
                crate::judge_formulas20::greatest(&stats)
            }
            Quantity::Cards(cards) => count(cards.count(game, source, false)?)?,
            Quantity::CardTypes(cards) => count(cards.count(game, source, true)?)?,
            Quantity::Permanents(query) => count(
                field
                    .iter()
                    .filter(|o| query.matches(game, source, o))
                    .count(),
            )?,
            Quantity::Colors(query) => {
                let colors: std::collections::HashSet<_> = field
                    .iter()
                    .filter(|o| query.matches(game, source, o))
                    .flat_map(|o| &o.front.colors)
                    .collect();
                count(colors.len())?
            }
        };
        formula(base, self.multiplier, self.offset).ok_or_else(capacity)
    }
}

pub(super) fn validate(face: &Face) -> Result<()> {
    let mut claimed = Vec::new();
    for definition in &face.definitions {
        use Characteristic::*;
        let mut claim = |characteristic| {
            if claimed.contains(&characteristic) {
                return Err(unsupported("604.3a", "overlappingDefinitions"));
            }
            claimed.push(characteristic);
            Ok(())
        };
        match definition {
            Definition::Stats { power, toughness } => {
                if power.is_none() && toughness.is_none() {
                    return Err(Stop::InvalidState {
                        reason: "emptyStats",
                    });
                }
                if power.is_some() {
                    claim(Power)?;
                }
                if toughness.is_some() {
                    claim(Toughness)?;
                }
            }
            Definition::Colors { colors } => {
                if colors.iter().any(|&color| color >= 5) {
                    return Err(Stop::InvalidState { reason: "color" });
                }
                claim(Colors)?;
            }
            Definition::ColorsOf { .. } | Definition::Devoid {} => claim(Colors)?,
            Definition::Changeling {}
            | Definition::Subtypes { .. }
            | Definition::CreatureTypesOf { .. } => claim(Subtypes)?,
            Definition::CopyExcept { .. } => {
                return Err(unsupported("707.9d", "exceptionOutsideCopy"));
            }
        }
    }
    Ok(())
}

pub(super) fn copied(face: &mut Face) -> Result<()> {
    use Characteristic::*;
    let mut exceptions = face
        .definitions
        .iter()
        .filter_map(|definition| match definition {
            Definition::CopyExcept { fixed } => Some(fixed.clone()),
            _ => None,
        });
    if let Some(fixed) = exceptions.next() {
        if fixed.is_empty() || exceptions.next().is_some() {
            return Err(unsupported("707.9d", "ambiguousCopyException"));
        }
        face.definitions.retain(|definition| match definition {
            Definition::Stats { power, toughness } => keep_stats(
                power.is_some(),
                toughness.is_some(),
                fixed.contains(&Power),
                fixed.contains(&Toughness),
            ),
            Definition::Colors { .. } | Definition::ColorsOf { .. } | Definition::Devoid {} => {
                !fixed.contains(&Colors)
            }
            Definition::Changeling {}
            | Definition::Subtypes { .. }
            | Definition::CreatureTypesOf { .. } => !fixed.contains(&Subtypes),
            Definition::CopyExcept { .. } => false,
        });
    }
    validate(face)
}

fn names_object(selector: &Selector, id: Id) -> bool {
    match selector {
        Selector::Object(target) => *target == id,
        Selector::Both(left, right) => names_object(left, id) || names_object(right, id),
        _ => false,
    }
}

pub(super) fn inspect(game: &Game, id: Id) -> Result<Face> {
    let mut card = game.object(id)?.clone();
    if card.zone == Zone::Battlefield {
        return layers::evaluate(game)?
            .into_iter()
            .find(|o| o.id == id)
            .map(|mut o| {
                if o.front.types.contains(&Kind::Battle) {
                    o.front.defense = o.status.defense;
                }
                o.front
            })
            .ok_or(Stop::InvalidState {
                reason: "missingPermanent",
            });
    }
    // Registered layers describe battlefield effects. Do not silently
    // reinterpret an explicitly addressed off-field effect as a CDA.
    if game.layers.iter().any(|e| names_object(&e.selector, id)) {
        return Err(unsupported("604.3", "nonbattlefieldLayer"));
    }
    match card.zone {
        Zone::Exile | Zone::Command if card.status.face_down => return Ok(Face::default()),
        Zone::Stack if card.status.face_down => {
            return Ok(origin23::masked(
                card.status.origin23 == Some(origin23::History::Disguise),
            ));
        }
        Zone::Stack => {
            if let Some(copy) = card.status.copy.take() {
                card.front = *copy;
                copied(&mut card.front)?;
            } else if card.status.origin23 == Some(origin23::History::Prototype) {
                origin23::prototype(&mut card.front)?;
            } else if card.status.transformed {
                card.front = card.back.take().ok_or(Stop::InvalidState {
                    reason: "missingBackFace",
                })?;
            }
        }
        _ if card.status.face_down || card.status.transformed || card.status.copy.is_some() => {
            return Err(unsupported("604.3", "nonbattlefieldProfile"));
        }
        _ => {}
    }
    if card.split.is_some() {
        card.front = objects21::printed(&card)?.into_owned();
    }
    if card.front.definitions.is_empty() {
        if card.status.bestowed {
            links23::bestow_face(&mut card.front);
        }
        return Ok(card.front);
    }
    layers::inspect_card(game, card)
}
