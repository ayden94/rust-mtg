use super::*;
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Side {
    zone: Zone,
    cards: Option<Vec<Id>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) card: Option<Subject>,
}

impl Side {
    fn members(&self, game: &Game, frame: &Frame, owner: Seat) -> Result<Option<Vec<Id>>> {
        if !matches!(
            self.zone,
            Zone::Graveyard | Zone::Library | Zone::Hand | Zone::Exile | Zone::Battlefield
        ) {
            return Err(unsupported("701.12e", "exchangeZone"));
        }
        let ids = match (&self.card, &self.cards) {
            (Some(_), Some(_)) => {
                return Err(Stop::InvalidRequest {
                    reason: "exchangeSelection",
                })
            }
            (Some(subject), None) => match effects::subject(game, frame, subject)? {
                Some(Target::Object(id)) => vec![id],
                _ => return Ok(None),
            },
            (None, Some(ids)) => ids.clone(),
            (None, None) => game
                .objects
                .iter()
                .filter(|o| o.zone == self.zone && o.owner == owner)
                .map(|o| o.id)
                .collect(),
        };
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

pub(in crate::protocol::game) fn transfer(
    tx: &mut Tx,
    player: Seat,
    field: &[Id],
    zone: Zone,
    other: &[Id],
) -> Result<()> {
    let ([outgoing], [incoming]) = (field, other) else {
        return Err(unsupported("701.12e", "exchangeAttachmentPair"));
    };
    let item = tx.game.object(*outgoing)?;
    let Some(host @ attachments::Host::Object(_)) = item.status.attached_to else {
        return Err(unsupported("701.12e", "exchangeObjectHost"));
    };
    if item.status.merged.is_some() || item.status.melded.is_some() {
        return Err(unsupported("701.12e", "exchangeComposite"));
    }
    // A failed attachment cancels just this instruction, not earlier
    // instructions, and must not leak departure triggers or fresh IDs.
    let mut staged = tx.clone();
    zones::relocate(
        &mut staged,
        Movement {
            id: *outgoing,
            player,
            zone,
            bottom: false,
        },
    )?;
    let next = zones::enter_attached(
        &mut staged,
        Movement {
            id: *incoming,
            player,
            zone: Zone::Battlefield,
            bottom: false,
        },
        host,
    )?;
    tx.fuel = staged.fuel;
    if let Some(id) = next {
        staged.emit(
            &["701.12a", "701.12d", "701.12e"],
            "exchangeZones",
            json!({"player":player,"outgoing":outgoing,"incoming":incoming,"object":id,"host":host}),
        );
        *tx = staged;
    } else {
        // A replacement decision may itself have made the new link illegal.
        // Its answer cannot be recycled for a subsequent instruction.
        tx.choices = staged.choices;
    }
    Ok(())
}

pub(super) fn zones(
    tx: &mut Tx,
    frame: &Frame,
    player: Seat,
    first: &Side,
    second: &Side,
) -> Result<()> {
    if first.zone == second.zone {
        return Err(illegal("701.12d", "sameExchangeZone"));
    }
    // Freeze both sets before any moves.
    let (Some(a), Some(b)) = (
        first.members(&tx.game, frame, player)?,
        second.members(&tx.game, frame, player)?,
    ) else {
        return Ok(());
    };
    if first.zone == Zone::Battlefield {
        return transfer(tx, player, &a, second.zone, &b);
    }
    if second.zone == Zone::Battlefield {
        return transfer(tx, player, &b, first.zone, &a);
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stat {
    Power,
    Toughness,
}

impl Stat {
    fn read(self, face: &Face) -> i64 {
        match self {
            Self::Power => face.power,
            Self::Toughness => face.toughness,
        }
    }

    fn set(self, n: i64) -> Modification {
        match self {
            Self::Power => Modification::SetPower(n),
            Self::Toughness => Modification::SetToughness(n),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Number {
    Life(Subject),
    Power(Subject),
    Toughness(Subject),
}

enum Endpoint {
    Life(Seat),
    Creature(Id, Stat),
}

impl Number {
    pub(super) fn subject_mut(&mut self) -> &mut Subject {
        match self {
            Self::Life(s) | Self::Power(s) | Self::Toughness(s) => s,
        }
    }

    fn resolve(&self, game: &Game, frame: &Frame) -> Result<Option<Endpoint>> {
        let (subject, stat) = match self {
            Self::Life(s) => (s, None),
            Self::Power(s) => (s, Some(Stat::Power)),
            Self::Toughness(s) => (s, Some(Stat::Toughness)),
        };
        Ok(match (effects::subject(game, frame, subject)?, stat) {
            (Some(Target::Player(seat)), None) => Some(Endpoint::Life(seat)),
            (Some(Target::Object(id)), Some(stat)) => Some(Endpoint::Creature(id, stat)),
            _ => None,
        })
    }
}

pub(super) fn numbers(tx: &mut Tx, frame: &Frame, first: &Number, second: &Number) -> Result<()> {
    use Endpoint::*;
    let (Some(a), Some(b)) = (
        first.resolve(&tx.game, frame)?,
        second.resolve(&tx.game, frame)?,
    ) else {
        return Ok(());
    };
    match (a, b) {
        (Life(a), Life(b)) => exchange_life(tx, frame, a, b),
        (Life(player), Creature(id, stat)) | (Creature(id, stat), Life(player)) => {
            life_stat(tx, frame, player, id, stat)
        }
        (Creature(a, left), Creature(b, right)) => {
            let field = layers::evaluate(&tx.game)?;
            let read = |id, stat: Stat| {
                field
                    .iter()
                    .find(|o| o.id == id && o.front.types.contains(&Kind::Creature))
                    .map(|o| stat.read(&o.front))
            };
            let Some((new_left, new_right)) = crate::judge_exchange22::exchange_stats(
                read(a, left),
                read(b, right),
                a == b && left == right,
            ) else {
                return Ok(());
            };
            if a == b {
                effects::modify_many(tx, a, vec![left.set(new_left), right.set(new_right)])?;
            } else {
                effects::modify(tx, a, left.set(new_left))?;
                effects::modify(tx, b, right.set(new_right))?;
            }
            tx.emit(
                &["701.12a", "701.12g", "613.4b"],
                "exchangeNumbers",
                json!({"first":a,"second":b,"left":left,"right":right,
                       "newLeft":new_left,"newRight":new_right}),
            );
            Ok(())
        }
    }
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
    let value = stat.read(&o.front);
    let (kind, delta) = if value > old {
        (
            Change::GainLife,
            life_exchange(
                old,
                value,
                !tx.game.pool_has(player, |p| p.cant_gain_life)?,
                true,
            ),
        )
    } else {
        (
            Change::LoseLife,
            life_exchange(
                value,
                old,
                true,
                !tx.game.pool_has(player, |p| p.cant_lose_life)?,
            ),
        )
    };
    if delta == 0 && old != value {
        return Ok(());
    }
    effects::modify(tx, id, stat.set(old))?;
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
