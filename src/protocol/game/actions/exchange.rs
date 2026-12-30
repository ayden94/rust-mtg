use super::*;
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Side {
    zone: Zone,
    cards: Option<Vec<Id>>,
}

impl Side {
    fn members(&self, game: &Game, owner: Seat) -> Result<Option<Vec<Id>>> {
        if !matches!(
            self.zone,
            Zone::Graveyard | Zone::Library | Zone::Hand | Zone::Exile
        ) {
            return Err(unsupported("701.12e", "exchangeZone"));
        }
        let ids = self.cards.clone().unwrap_or_else(|| {
            game.objects
                .iter()
                .filter(|o| o.zone == self.zone && o.owner == owner)
                .map(|o| o.id)
                .collect()
        });
        let mut seen = HashSet::new();
        for &id in &ids {
            if !seen.insert(id) {
                return Err(illegal("701.12d", "duplicateExchangeCard"));
            }
            let Ok(o) = game.object(id) else {
                return Ok(None);
            };
            if o.owner != owner || o.zone != self.zone || o.token {
                return Ok(None);
            }
            if o.commander || o.front.subtypes.iter().any(|s| s == "Attraction") {
                return Err(unsupported("701.12a", "exchangeDestinationReplacement"));
            }
        }
        Ok(Some(ids))
    }
}

pub(super) fn zones(tx: &mut Tx, player: Seat, first: &Side, second: &Side) -> Result<()> {
    if first.zone == second.zone {
        return Err(illegal("701.12d", "sameExchangeZone"));
    }
    // Freeze both sets before any moves. No battlefield/stack departures,
    // entry triggers or replacement decisions are interleaved on this path.
    let (Some(a), Some(b)) = (
        first.members(&tx.game, player)?,
        second.members(&tx.game, player)?,
    ) else {
        return Ok(());
    };
    for (zone, mut ids) in [(first.zone, b), (second.zone, a)] {
        let mut order = Vec::new();
        if matches!(zone, Zone::Library | Zone::Graveyard) {
            while !ids.is_empty() {
                tx.spend()?;
                let rule = if zone == Zone::Library {
                    "401.4"
                } else {
                    "404.3"
                };
                let i = tx.choose(player, rule, ids.iter().map(|id| json!(id)).collect())?;
                order.push(ids.remove(i));
            }
        } else {
            order = ids;
        }
        for id in order.into_iter().rev() {
            zones::relocate(
                tx,
                Movement {
                    id,
                    player,
                    zone,
                    bottom: false,
                },
            )?;
        }
    }
    tx.emit(
        &["701.12a", "701.12d", "701.12f"],
        "exchangeZones",
        json!({"player":player,"first":first.zone,"second":second.zone}),
    );
    Ok(())
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stat {
    Power,
    Toughness,
}

pub(super) fn life_stat(
    tx: &mut Tx,
    frame: &Frame,
    player: Seat,
    id: Id,
    stat: Stat,
) -> Result<()> {
    let Some(o) = layers::evaluate(&tx.game)?
        .into_iter()
        .find(|o| o.id == id && o.front.types.contains(&Kind::Creature))
    else {
        return Ok(());
    };
    let p = tx.game.player(player)?;
    let old = p.life;
    let (value, change) = match stat {
        Stat::Power => (o.front.power, Modification::SetPower(old)),
        Stat::Toughness => (o.front.toughness, Modification::SetToughness(old)),
    };
    let (kind, delta) = if value > old {
        (
            Change::GainLife,
            life_exchange(old, value, !p.cant_gain_life, true),
        )
    } else {
        (
            Change::LoseLife,
            life_exchange(value, old, true, !p.cant_lose_life),
        )
    };
    if delta == 0 && old != value {
        return Ok(());
    }
    effects::modify(tx, id, change)?;
    if delta > 0 {
        changes::apply(tx, adjustment(tx, frame, player, kind, delta))?;
    }
    tx.emit(
        &["701.12g", "613.4b"],
        "exchangeLifeStat",
        json!({"player":player,"object":id,"stat":stat,"life":old,"value":value}),
    );
    Ok(())
}

pub(super) fn text(tx: &mut Tx, first: Id, second: Id) -> Result<()> {
    let ids = [first, second];
    let field = layers::evaluate(&tx.game)?;
    if first == second
        || ids.iter().any(|&id| {
            !field
                .iter()
                .any(|o| o.id == id && o.front.types.contains(&Kind::Creature))
        })
    {
        return Ok(());
    }
    if tx
        .game
        .layers
        .iter()
        .any(|e| e.source.is_some_and(|s| ids.contains(&s)))
    {
        return Err(unsupported("612.5", "exchangeExternalStaticAbility"));
    }
    // Snapshot at layer three, before granted/removed abilities. Never copy
    // the name, stats, type line or mana cost of the other creature.
    let text = layers::text_snapshot(&tx.game)?;
    for (to, from) in [(first, second), (second, first)] {
        let source = text
            .iter()
            .find(|o| o.id == from)
            .ok_or(Stop::InvalidState {
                reason: "textSource",
            })?;
        effects::modify(
            tx,
            to,
            Modification::ReplaceText(Box::new(source.front.clone())),
        )?;
    }
    tx.emit(
        &["701.12h", "612.5"],
        "exchangeText",
        json!({"first":first,"second":second}),
    );
    Ok(())
}
