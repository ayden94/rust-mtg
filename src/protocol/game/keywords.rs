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
    Create {
        subject: Subject,
        token: Predefined,
    },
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
    Any,
    Name(String),
    Type(Kind),
    Subtype(String),
    ManaValueAtMost(u64),
}

impl Filter {
    fn accepts(&self, face: &Face) -> bool {
        match self {
            Self::Any => true,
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
        | Investigate { subject }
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
            Ok(())
        }
        Create { token, .. } => tokens::create(tx, player, *token).map(|_| ()),
        Shuffle { permutation, .. } => shuffle(tx, player, permutation, None),
        Search {
            filter,
            reveal,
            permutation,
            ..
        } => shuffle(tx, player, permutation, Some((filter, *reveal))),
        RevealTop { count, .. } | LookTop { count, .. } | ReorderTop { count, .. } => {
            let slots = library(&tx.game, player, usize::from(*count));
            let mut ids: Vec<_> = slots.iter().map(|&i| tx.game.objects[i].id).collect();
            tx.irreversible |= !ids.is_empty();
            if matches!(instruction, RevealTop { .. }) {
                reveal(tx, player, &ids);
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

fn place(tx: &mut Tx, slot: usize, id: Id) -> Result<()> {
    let source = tx
        .game
        .objects
        .iter()
        .position(|o| o.id == id)
        .ok_or(Stop::InvalidState { reason: "library" })?;
    tx.game.objects.swap(slot, source);
    Ok(())
}

fn shuffle(
    tx: &mut Tx,
    player: Seat,
    permutation: &[usize],
    search: Option<(&Filter, bool)>,
) -> Result<()> {
    let slots = library(&tx.game, player, usize::MAX);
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
    tx.irreversible = true;
    let order: Vec<_> = permutation
        .iter()
        .map(|&i| tx.game.objects[slots[i]].id)
        .collect();
    let removed = match search {
        Some((filter, show)) => find(tx, player, &slots, filter, show)?,
        None => None,
    };
    // A move to hand can shift every absolute slot. Project the trusted
    // permutation onto the cards still in the library, not the old slots.
    let remaining = library(&tx.game, player, usize::MAX);
    let ids = order.into_iter().filter(|&id| Some(id) != removed);
    for (slot, id) in remaining.iter().copied().zip(ids) {
        tx.spend()?;
        place(tx, slot, id)?;
    }
    tx.emit(
        &["701.24a", "701.24e"],
        "shuffle",
        json!({"player":player,"count":remaining.len()}),
    );
    Ok(())
}

fn find(
    tx: &mut Tx,
    player: Seat,
    slots: &[usize],
    filter: &Filter,
    show: bool,
) -> Result<Option<Id>> {
    let mut options = Vec::new();
    let rule = if matches!(filter, Filter::Any) {
        "701.23d"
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
        if filter.accepts(objects21::printed(card)?.as_ref())
            || (matches!(filter, Filter::Name(_))
                && card
                    .split
                    .as_deref()
                    .is_some_and(|face| filter.accepts(face)))
        {
            options.push(Some(card.id));
        }
    }
    let found = if options.is_empty() {
        None
    } else {
        let i = tx.choose(player, rule, options.iter().map(|id| json!(id)).collect())?;
        options[i]
    };
    tx.emit(
        &["701.23a", rule, "712.6a"],
        "search",
        json!({"player":player,"found":found.is_some()}),
    );
    if let Some(id) = found {
        if show {
            reveal(tx, player, &[id]);
        }
        zones::relocate(
            tx,
            Movement {
                id,
                zone: Zone::Hand,
                player,
                bottom: false,
            },
        )?;
    }
    Ok(found)
}

fn library(game: &Game, player: Seat, count: usize) -> Vec<usize> {
    game.objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.owner == player && o.zone == Zone::Library)
        .take(count)
        .map(|(slot, _)| slot)
        .collect()
}

fn reveal(tx: &mut Tx, player: Seat, ids: &[Id]) {
    if !ids.is_empty() {
        tx.emit(
            &["701.20a", "701.20b"],
            "reveal",
            json!({"player":player,"objects":ids}),
        );
    }
}
