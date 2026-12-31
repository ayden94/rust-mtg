use super::*;
use crate::judge_keywords::inverse_of;
use serde::{Deserialize, Serialize};

mod tokens;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    RevealTop {
        subject: Subject,
        count: u16,
    },
    LookTop {
        subject: Subject,
        count: u16,
    },
    ReorderTop {
        subject: Subject,
        count: u16,
    },
    Shuffle {
        subject: Subject,
        permutation: Vec<usize>,
    },
    ShuffleInto {
        subject: Subject,
        cards: Vec<Subject>,
        permutation: Vec<usize>,
    },
    SearchMany {
        subject: Subject,
        filter: Filter,
        count: u16,
        portion: Option<u16>,
        #[serde(default)]
        reveal: bool,
        #[serde(default)]
        destination: Destination,
        permutation: Option<Vec<usize>>,
    },
    Search {
        subject: Subject,
        filter: Filter,
        #[serde(default)]
        reveal: bool,
        permutation: Vec<usize>,
    },
    Investigate {
        subject: Subject,
    },
    CreateTreasure {
        subject: Subject,
    },
    Create {
        subject: Subject,
        token: Predefined,
    },
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Destination {
    Battlefield,
    #[default]
    Hand,
    Top,
}

struct SearchPlan<'a> {
    filter: &'a Filter,
    count: u16,
    portion: Option<u16>,
    reveal: bool,
    destination: Destination,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Predefined {
    Clue,
    Food,
    Walker,
    Shard,
    Mutagen,
    Treasure,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Filter {
    Qualities(Vec<active23::Quality>),
    ExactValue { value: u64, creature: bool },
    Any,
    Undefined,
    Name(String),
    Type(Kind),
    Subtype(String),
    ManaValueAtMost(u64),
}

impl Filter {
    pub(super) fn accepts(&self, face: &Face) -> bool {
        match self {
            Self::Qualities(types) => !types.is_empty() && types.iter().all(|q| q.matches(face)),
            Self::ExactValue { value, creature } => {
                face.mana_value == *value && (!creature || face.types.contains(&Kind::Creature))
            }
            Self::Any => true,
            Self::Undefined => false,
            Self::Name(name) => !name.is_empty() && face.name == *name,
            Self::Type(kind) => face.types.contains(kind),
            Self::Subtype(subtype) => face
                .subtypes
                .iter()
                .any(|s| s.eq_ignore_ascii_case(subtype)),
            Self::ManaValueAtMost(limit) => face.mana_value <= *limit,
        }
    }
}

pub fn apply(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    use Instruction::*;
    let subject = match instruction {
        RevealTop { subject, .. }
        | LookTop { subject, .. }
        | ReorderTop { subject, .. }
        | Search { subject, .. }
        | SearchMany { subject, .. }
        | ShuffleInto { subject, .. }
        | Investigate { subject }
        | CreateTreasure { subject }
        | Create { subject, .. }
        | Shuffle { subject, .. } => subject,
    };
    let Some(Target::Player(player)) = effects::subject(&tx.game, frame, subject)? else {
        return Ok(());
    };
    match instruction {
        Investigate { .. } => {
            let id = tokens::create(tx, player, Predefined::Clue)?;
            tx.emit(
                &["701.16a"],
                "investigate",
                json!({"player":player,"object":id}),
            );
            hidden22::observe(tx, Signal::Investigated, player, Some(id))
        }
        CreateTreasure { .. } => tokens::create(tx, player, Predefined::Treasure).map(|_| ()),
        Create {
            token: Predefined::Treasure,
            ..
        } => Err(unsupported("111.10a", "sacrificeManaAbility")),
        Create { token, .. } => tokens::create(tx, player, *token).map(|_| ()),
        Shuffle { permutation, .. } => library_action(tx, player, Some(permutation), None),
        ShuffleInto {
            cards, permutation, ..
        } => {
            let mut selected = std::collections::BTreeSet::new();
            for card in cards {
                tx.spend()?;
                let Some(Target::Object(id)) = effects::subject(&tx.game, frame, card)? else {
                    continue;
                };
                let o = tx.game.object(id)?;
                if o.owner != player || !selected.insert(id) {
                    return Err(illegal("701.24c", "shuffleOwnerOrDuplicate"));
                }
                if o.token || matches!(o.zone, Zone::Stack | Zone::Battlefield | Zone::Library) {
                    return Err(unsupported("701.24c", "shuffleOrigin"));
                }
                zones::relocate(
                    tx,
                    Movement {
                        id,
                        player,
                        zone: Zone::Library,
                        bottom: true,
                    },
                )?;
            }
            tx.emit(
                &["701.24c", "701.24d"],
                "shuffleInto",
                json!({"player":player,"cards":selected}),
            );
            library_action(tx, player, Some(permutation), None)
        }
        SearchMany {
            filter,
            count,
            portion,
            reveal,
            destination,
            permutation,
            ..
        } => library_action(
            tx,
            player,
            permutation.as_deref(),
            Some(SearchPlan {
                filter,
                count: *count,
                portion: *portion,
                reveal: *reveal,
                destination: *destination,
            }),
        ),
        Search {
            filter,
            reveal,
            permutation,
            ..
        } => library_action(
            tx,
            player,
            Some(permutation),
            Some(SearchPlan {
                filter,
                count: 1,
                portion: None,
                reveal: *reveal,
                destination: Destination::Hand,
            }),
        ),
        RevealTop { count, .. } | LookTop { count, .. } | ReorderTop { count, .. } => {
            let slots = library(&tx.game, player, usize::from(*count));
            let mut ids: Vec<_> = slots.iter().map(|&i| tx.game.objects[i].id).collect();
            tx.irreversible |= !ids.is_empty();
            if matches!(instruction, RevealTop { .. }) {
                reveal(tx, player, &ids)?;
            } else {
                tx.emit(
                    &["701.20e", "609.3"],
                    "lookTop",
                    json!({"viewer":player,"objects":ids}),
                );
            }
            if matches!(instruction, ReorderTop { .. }) {
                for &slot in &slots {
                    tx.spend()?;
                    let pick =
                        tx.choose(player, "401.4", ids.iter().map(|id| json!(id)).collect())?;
                    let id = ids.remove(pick);
                    place(tx, slot, id)?;
                    choices22::reordered(tx, id)?;
                }
                tx.emit(
                    &["400.5", "401.4"],
                    "reorderTop",
                    json!({"player":player,"count":slots.len()}),
                );
            }
            Ok(())
        }
    }
}

pub(super) fn place(tx: &mut Tx, slot: usize, id: Id) -> Result<()> {
    let source = tx
        .game
        .objects
        .iter()
        .position(|o| o.id == id)
        .ok_or(Stop::InvalidState { reason: "library" })?;
    tx.game.objects.swap(slot, source);
    Ok(())
}

fn library_action(
    tx: &mut Tx,
    player: Seat,
    permutation: Option<&[usize]>,
    search: Option<SearchPlan<'_>>,
) -> Result<()> {
    let slots = library(&tx.game, player, usize::MAX);
    let order = permutation
        .map(|p| shuffled_order(tx, &slots, p))
        .transpose()?;
    tx.irreversible = true;
    let mut found = Vec::new();
    let mut top = false;
    if let Some(plan) = search {
        let limit = plan
            .portion
            .map_or(slots.len(), usize::from)
            .min(slots.len());
        found = find(tx, player, &slots[..limit], &plan)?;
        top = matches!(plan.destination, Destination::Top);
        if !top {
            for &id in &found {
                zones::relocate(
                    tx,
                    Movement {
                        id,
                        zone: if matches!(plan.destination, Destination::Battlefield) {
                            Zone::Battlefield
                        } else {
                            Zone::Hand
                        },
                        player,
                        bottom: false,
                    },
                )?;
            }
        }
    }
    if let Some(order) = order {
        // Project the full record onto cards not found. A hand move may
        // have shifted every absolute slot. Reserved cards are never shuffled.
        let reserved: std::collections::HashSet<_> = found.iter().copied().collect();
        let remaining = library(&tx.game, player, usize::MAX);
        let slots = remaining
            .into_iter()
            .filter(|&slot| !reserved.contains(&tx.game.objects[slot].id))
            .collect::<Vec<_>>();
        let ids = order.into_iter().filter(|id| !reserved.contains(id));
        for (slot, id) in slots.iter().copied().zip(ids) {
            tx.spend()?;
            place(tx, slot, id)?;
            choices22::reordered(tx, id)?;
        }
        tx.emit(
            &["701.24a", "701.24b", "701.24e"],
            "shuffle",
            json!({"player":player,"count":slots.len()}),
        );
        hidden22::observe(tx, Signal::Shuffled, player, None)?;
    }
    if top {
        for id in found.into_iter().rev() {
            zones::relocate(
                tx,
                Movement {
                    id,
                    zone: Zone::Library,
                    player,
                    bottom: false,
                },
            )?;
        }
    }
    Ok(())
}

pub(super) fn shuffled_order(
    tx: &mut Tx,
    slots: &[usize],
    permutation: &[usize],
) -> Result<Vec<Id>> {
    let malformed = || illegal("701.24a", "shufflePermutation");
    if permutation.len() != slots.len() {
        return Err(malformed());
    }
    let mut inverse = vec![0; slots.len()];
    for (destination, &source) in permutation.iter().enumerate() {
        tx.spend()?;
        *inverse.get_mut(source).ok_or_else(malformed)? = destination;
    }
    if !inverse_of(permutation, &inverse) || !inverse_of(&inverse, permutation) {
        return Err(malformed());
    }
    Ok(permutation
        .iter()
        .map(|&i| tx.game.objects[slots[i]].id)
        .collect())
}

fn find(tx: &mut Tx, player: Seat, slots: &[usize], plan: &SearchPlan<'_>) -> Result<Vec<Id>> {
    let mark = tx.disclosures.len();
    for &slot in slots {
        tx.disclosures
            .push((tx.game.objects[slot].id, Some(player)));
    }
    let (found, rule) = select(tx, player, slots, plan.filter, plan.count)?;
    tx.disclosures.truncate(mark);
    complete_search(tx, player, &found, rule, plan.reveal)?;
    Ok(found)
}

pub(super) fn select(
    tx: &mut Tx,
    player: Seat,
    slots: &[usize],
    filter: &Filter,
    count: u16,
) -> Result<(Vec<Id>, &'static str)> {
    let mut options = Vec::new();
    let rule = if matches!(filter, Filter::Any) {
        "701.23d"
    } else if matches!(filter, Filter::Undefined) {
        "701.23c"
    } else {
        options.push(None);
        "701.23b"
    };
    for &slot in slots {
        tx.spend()?;
        let card = &tx.game.objects[slot];
        if card.token {
            return Err(unsupported("111.8", "tokenInLibrary"));
        }
        let accepts = if matches!(filter, Filter::Qualities(_) | Filter::ExactValue { .. }) {
            filter.accepts(&definitions::inspect(&tx.game, card.id)?)
        } else {
            filter.accepts(objects21::printed(card)?.as_ref())
        };
        if accepts
            || (matches!(filter, Filter::Name(_))
                && card
                    .split
                    .as_deref()
                    .is_some_and(|face| filter.accepts(face)))
        {
            options.push(Some(card.id));
        }
    }
    let mut found = Vec::new();
    let limit = crate::judge_keywords::search_limit(slots.len(), count);
    while !options.is_empty() && found.len() < limit {
        tx.spend()?;
        let i = tx.choose(player, rule, options.iter().map(|id| json!(id)).collect())?;
        let Some(id) = options.remove(i) else { break };
        found.push(id);
    }
    Ok((found, rule))
}

pub(super) fn complete_search(
    tx: &mut Tx,
    player: Seat,
    found: &[Id],
    rule: &'static str,
    show: bool,
) -> Result<()> {
    tx.emit(
        &["701.23a", rule, "712.6a"],
        "search",
        json!({"player":player,"found":!found.is_empty()}),
    );
    hidden22::observe(tx, Signal::Searched, player, None)?;
    if show {
        reveal(tx, player, found)?;
    }
    Ok(())
}

pub(super) fn library(game: &Game, player: Seat, count: usize) -> Vec<usize> {
    game.objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.owner == player && o.zone == Zone::Library)
        .take(count)
        .map(|(slot, _)| slot)
        .collect()
}

pub(super) fn reveal(tx: &mut Tx, player: Seat, ids: &[Id]) -> Result<()> {
    if !ids.is_empty() {
        tx.emit(
            &["701.20a", "701.20b"],
            "reveal",
            json!({"player":player,"objects":ids}),
        );
        for &id in ids {
            choices22::observe_reveal(tx, player, id)?;
        }
    }
    Ok(())
}
