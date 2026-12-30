use super::*;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Rule {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) duration: Option<shields::Duration>,
    id: Id,
    source: Option<Id>,
    own_face: Option<String>,
    controller: Option<Seat>,
    permanent_type: Option<Kind>,
    #[serde(default)]
    optional: bool,
    effect: EntryEffect,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
enum EntryEffect {
    Control {
        player: Seat,
    },
    CopyCreature {
        #[serde(default)]
        controlled: bool,
    },
    Tapped {},
    Counters {
        counter: Change,
        amount: u64,
    },
}

impl EntryEffect {
    fn class(self) -> u8 {
        match self {
            Self::Control { .. } => 0,
            Self::CopyCreature { .. } => 1,
            Self::Tapped {} | Self::Counters { .. } => 2,
        }
    }
}

pub(super) fn validate(game: &Game) -> Result<()> {
    if game.entry.len() > 128 {
        return Err(capacity());
    }
    let mut ids = BTreeSet::new();
    for r in &game.entry {
        if r.id == 0
            || !ids.insert(r.id)
            || r.source.is_some_and(|id| id == 0 || id >= game.next_id)
            || r.own_face.as_deref() == Some("")
            || (r.source.is_some() && r.own_face.is_some())
        {
            return Err(Stop::InvalidState {
                reason: "entryIdentity",
            });
        }
        if let Some(p) = r.controller {
            game.player(p)?;
        }
        match r.effect {
            EntryEffect::Control { player } => {
                game.player(player)?;
            }
            EntryEffect::Counters { counter, amount }
                if !matches!(counter, Change::Plus | Change::Minus) || amount == 0 =>
            {
                return Err(Stop::InvalidState {
                    reason: "entryCounter",
                });
            }
            _ => {}
        }
    }
    Ok(())
}

fn originals(field: &[Object], id: Id, actor: Seat, controlled: bool) -> Vec<Id> {
    field
        .iter()
        .filter(|o| {
            o.id != id
                && o.front.types.contains(&Kind::Creature)
                && (!controlled || o.controller == Some(actor))
        })
        .map(|o| o.id)
        .collect()
}

pub(super) fn replace(tx: &mut Tx, id: Id) -> Result<()> {
    if tx.game.entry.is_empty() {
        return Ok(());
    }
    // A hypothetical entrant is not a new source of effects on the rest of
    // the battlefield. The layer engine has no separate prospective mode.
    if tx.game.layers.iter().any(|l| l.source == Some(id)) {
        return Err(unsupported("614.12", "prospectiveStaticLayer"));
    }
    let mut used = BTreeSet::new();
    loop {
        tx.spend()?;
        let field = layers::evaluate(&tx.game)?;
        let o = field
            .iter()
            .find(|o| o.id == id)
            .ok_or(Stop::InvalidState { reason: "entrant" })?;
        let actor = o.controller.ok_or(Stop::InvalidState {
            reason: "entryController",
        })?;
        let mut classes = Vec::with_capacity(tx.game.entry.len());
        for i in 0..tx.game.entry.len() {
            tx.spend()?;
            let r = &tx.game.entry[i];
            let mut class = u8::MAX;
            if !used.contains(&r.id)
                && r.controller.is_none_or(|p| p == actor)
                && r.permanent_type.is_none_or(|k| o.front.types.contains(&k))
                && r.own_face
                    .as_ref()
                    .is_none_or(|s| !o.status.face_down && *s == o.front.name)
                && r.source
                    .is_none_or(|s| s != id && field.iter().any(|p| p.id == s))
            {
                if (r.own_face.is_some() || r.source.is_some())
                    && tx.game.layers.iter().any(|l| {
                        l.changes.iter().any(|c| {
                            matches!(c, Modification::LoseAbilities | Modification::Copy(_))
                        })
                    })
                {
                    return Err(unsupported("614.12", "entryAbilityProvenance"));
                }
                if let Some(s) = r.source {
                    let source = tx.game.object(s)?;
                    if source.status.face_down
                        || source.status.copy.is_some()
                        || source.back.is_some()
                    {
                        return Err(unsupported("614.12", "entryAbilityProvenance"));
                    }
                }
                class = match r.effect {
                    EntryEffect::CopyCreature { controlled }
                        if originals(&field, id, actor, controlled).is_empty() =>
                    {
                        u8::MAX
                    }
                    _ => r.effect.class(),
                };
            }
            classes.push(class);
        }
        let class = crate::judge_entry::first_class(&classes);
        if class == u8::MAX {
            return Ok(());
        }
        let (rule, intrinsic) = match class {
            0 => ("616.1b", false),
            1 => ("616.1c", false),
            _ => (
                "616.1e",
                o.front.types.contains(&Kind::Planeswalker)
                    || o.front.types.contains(&Kind::Battle),
            ),
        };
        if intrinsic {
            return Err(unsupported("616.1e", "intrinsicEntryCounterOrder"));
        }
        let eligible: Vec<_> = (0..classes.len())
            .filter(|&i| classes[i] == class)
            .collect();
        let options = eligible
            .iter()
            .map(|&i| json!(tx.game.entry[i].id))
            .collect();
        let selected = tx.choose(actor, rule, options)?;
        let r = tx.game.entry[eligible[selected]].clone();
        used.insert(r.id);
        if r.optional && tx.choose(actor, "614.12a", vec![json!(false), json!(true)])? == 0 {
            continue;
        }
        match r.effect {
            EntryEffect::Control { player } => {
                if !tx.game.live(player) {
                    return Err(unsupported("614.12", "departedEntryController"));
                }
                tx.game.object_mut(id)?.controller = Some(player);
            }
            EntryEffect::CopyCreature { controlled } => {
                let choices = originals(&field, id, actor, controlled);
                let selected =
                    tx.choose(actor, "614.12a", choices.iter().map(|i| json!(i)).collect())?;
                let snapshot = layers::copiable(&tx.game, choices[selected])?;
                if tx.game.entry.iter().any(|rule| {
                    used.contains(&rule.id)
                        && rule.own_face.as_deref() == Some(snapshot.name.as_str())
                }) {
                    // A newly copied instance need not be the ability that
                    // already applied. A name-keyed descriptor cannot tell.
                    return Err(unsupported("707.5", "reacquiredEntryAbility"));
                }
                tx.game.object_mut(id)?.status.copy = Some(Box::new(snapshot));
            }
            EntryEffect::Tapped {} => tx.game.object_mut(id)?.status.tapped = true,
            EntryEffect::Counters { counter, amount } => {
                if tx.game.replacements.iter().any(|r| r.kind == counter) {
                    return Err(unsupported("122.6", "nestedEntryCounterReplacement"));
                }
                let status = &mut tx.game.object_mut(id)?.status;
                let value = if counter == Change::Plus {
                    &mut status.plus
                } else {
                    &mut status.minus
                };
                *value = value.checked_add(amount).ok_or_else(capacity)?;
            }
        }
        tx.emit(
            &["614.12", rule, "616.1f"],
            "entryReplacement",
            json!({"object":id,"replacement":r.id,"controller":actor,"effect":r.effect}),
        );
    }
}
