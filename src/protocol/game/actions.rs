use super::*;
use crate::judge_actions::{control_pair, life_exchange};
use serde::{Deserialize, Serialize};

mod cards;
pub(super) mod exchange;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    PlayCard {
        player: Subject,
        card: Subject,
        zone: Zone,
        mode: priority::PlayMode,
        proposal: Option<Box<Proposal>>,
        #[serde(default)]
        optional: bool,
        #[serde(default, rename = "withoutManaCost")]
        without_mana_cost: bool,
    },
    ExchangeNumbers {
        first: exchange::Number,
        second: exchange::Number,
    },
    ExchangeLife {
        first: Subject,
        second: Subject,
    },
    ExchangeControl {
        first: Subject,
        second: Subject,
    },
    ExchangeZones {
        subject: Subject,
        first: exchange::Side,
        second: exchange::Side,
    },
    ExchangeText {
        first: Subject,
        second: Subject,
    },
    ExchangeLifeStat {
        player: Subject,
        creature: Subject,
        stat: exchange::Stat,
    },
    ClashPlayers {
        players: Vec<Seat>,
    },
    Clash {
        subject: Subject,
    },
    Fateseal {
        opponent: Subject,
        count: u16,
    },
    Recruit {
        subject: Subject,
    },
    Learn {
        subject: Subject,
    },
    Heal {
        subject: Subject,
    },
}

impl Instruction {
    pub(super) fn bind(&mut self, slot: impl Fn(&mut Subject) -> Result<bool>) -> Result<bool> {
        match self {
            Self::PlayCard { player, card, .. } => Ok(slot(player)? & slot(card)?),
            Self::ExchangeNumbers { first, second } => {
                Ok(slot(first.subject_mut())? & slot(second.subject_mut())?)
            }
            Self::ExchangeZones {
                subject,
                first,
                second,
            } => {
                let mut keep = slot(subject)?;
                for s in first.card.iter_mut().chain(&mut second.card) {
                    keep &= slot(s)?;
                }
                Ok(keep)
            }
            _ => Err(unsupported("601.2c", "unboundModeInstruction")),
        }
    }
}

pub(super) fn apply(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    use Instruction::*;
    let resolve = |s| effects::subject(&tx.game, frame, s);
    match instruction {
        PlayCard {
            player,
            card,
            zone,
            mode,
            proposal,
            optional,
            without_mana_cost,
        } => {
            let (Some(Target::Player(actor)), Some(Target::Object(id))) =
                (resolve(player)?, resolve(card)?)
            else {
                return Ok(());
            };
            let object = tx.game.object(id)?;
            if object.zone != *zone {
                return Ok(());
            }
            if object.token
                || !matches!(
                    zone,
                    Zone::Hand | Zone::Exile | Zone::Graveyard | Zone::Library
                )
            {
                return Err(unsupported("701.18b", "instructionOrigin"));
            }
            priority::play(
                tx,
                actor,
                id,
                proposal.as_deref().cloned(),
                Some(priority::Instruction {
                    mode: *mode,
                    optional: *optional,
                    free: *without_mana_cost,
                }),
            )?;
        }
        ExchangeNumbers { first, second } => exchange::numbers(tx, frame, first, second)?,
        ExchangeZones {
            subject,
            first,
            second,
        } => {
            if let Some(Target::Player(player)) = resolve(subject)? {
                exchange::zones(tx, frame, player, first, second)?;
            }
        }
        ExchangeText { first, second } => {
            if let (Some(Target::Object(a)), Some(Target::Object(b))) =
                (resolve(first)?, resolve(second)?)
            {
                exchange::text(tx, a, b)?;
            }
        }
        ExchangeLifeStat {
            player,
            creature,
            stat,
        } => {
            if let (Some(Target::Player(p)), Some(Target::Object(id))) =
                (resolve(player)?, resolve(creature)?)
            {
                exchange::life_stat(tx, frame, p, id, *stat)?;
            }
        }
        Clash { subject } => {
            if let Some(state) = &frame.resolved_targets {
                state.clash_winner.set(None);
            }
            if let Some(Target::Player(player)) = resolve(subject)? {
                cards::clash(tx, frame, player)?;
            }
        }
        ClashPlayers { players } => cards::clash_players(tx, frame, players, None)?,
        ExchangeLife { first, second } => {
            if let (Some(Target::Player(a)), Some(Target::Player(b))) =
                (resolve(first)?, resolve(second)?)
            {
                exchange_life(tx, frame, a, b)?;
            }
        }
        ExchangeControl { first, second } => {
            if let (Some(Target::Object(a)), Some(Target::Object(b))) =
                (resolve(first)?, resolve(second)?)
            {
                exchange_control(tx, a, b)?;
            }
        }
        Heal { subject } => {
            if let Some(Target::Object(id)) = resolve(subject)? {
                let o = tx.game.object_mut(id)?;
                if o.zone == Zone::Battlefield {
                    let amount = std::mem::take(&mut o.status.damage);
                    tx.emit(&["701.69a"], "heal", json!({"object":id,"amount":amount}));
                }
            }
        }
        Fateseal { opponent, count } => {
            if let Some(Target::Player(seat)) = resolve(opponent)? {
                if tx.game.opponents(frame.controller, seat) {
                    cards::fateseal(tx, frame.controller, seat, usize::from(*count))?;
                }
            }
        }
        Recruit { subject } | Learn { subject } => {
            if let Some(Target::Player(player)) = resolve(subject)? {
                match instruction {
                    Recruit { .. } => cards::recruit(tx, frame, player)?,
                    _ => cards::learn(tx, frame, player)?,
                }
            }
        }
    }
    Ok(())
}

fn adjustment(tx: &Tx, frame: &Frame, player: Seat, kind: Change, amount: u64) -> Adjustment {
    Adjustment {
        source: (frame.source != 0).then_some(frame.source),
        face: tx
            .departed
            .get(&frame.source)
            .map(|(face, _)| face.clone())
            .or_else(|| frame.last_known.as_deref().cloned())
            .or_else(|| tx.game.object(frame.source).ok().map(|o| o.front.clone())),
        controller: frame.controller,
        target: Target::Player(player),
        kind,
        amount,
        combat: false,
    }
}

fn exchange_life(tx: &mut Tx, frame: &Frame, a: Seat, b: Seat) -> Result<()> {
    let (low, high) = if tx.game.player(a)?.life <= tx.game.player(b)?.life {
        (a, b)
    } else {
        (b, a)
    };
    let lower = tx.game.player(low)?;
    let upper = tx.game.player(high)?;
    let amount = life_exchange(
        lower.life,
        upper.life,
        !lower.cant_gain_life,
        !upper.cant_lose_life,
    );
    if amount != 0 {
        // Independent life packets can be committed in APNAP order. An
        // overlapping redirected or retyped packet needs joint replacement
        // processing, not a second evaluation against an intermediate state.
        if tx.game.replacements.iter().any(|r| {
            matches!(r.kind, Change::GainLife | Change::LoseLife)
                && matches!(r.rewrite, Rewrite::Redirect(_) | Rewrite::Replace(_))
        }) {
            return Err(unsupported("701.12c", "exchangePacketInteraction"));
        }
        let mut batch = Vec::new();
        for seat in tx.game.apnap() {
            if seat == low {
                batch.push(adjustment(tx, frame, seat, Change::GainLife, amount));
            } else if seat == high {
                batch.push(adjustment(tx, frame, seat, Change::LoseLife, amount));
            }
        }
        changes::simultaneous(tx, batch)?;
    }
    tx.emit(
        &["701.12a", "701.12c"],
        "exchangeLife",
        json!({"first":a,"second":b,"proposedAmount":amount}),
    );
    Ok(())
}

fn exchange_control(tx: &mut Tx, a: Id, b: Id) -> Result<()> {
    let before = layers::evaluate(&tx.game)?;
    let controller = |id| {
        before
            .iter()
            .find(|o| o.id == id)
            .and_then(|o| o.controller)
    };
    let Some((for_a, for_b)) = control_pair(controller(a), controller(b)) else {
        return Ok(());
    };
    let timestamp = tx
        .game
        .layers
        .iter()
        .map(|e| e.timestamp)
        .chain(tx.game.objects.iter().map(|o| o.status.timestamp))
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(capacity)?;
    for (id, player) in [(a, for_a), (b, for_b)] {
        let key = loop {
            tx.spend()?;
            let fresh = tx.game.allocate()?;
            if !tx.game.layers.iter().any(|e| e.id == fresh) {
                break fresh;
            }
        };
        tx.game.layers.push(LayerEffect {
            id: key,
            timestamp,
            source: None,
            selector: Selector::Object(id),
            changes: vec![Modification::Control(player)],
            until_end: false,
        });
    }
    for (old, new) in before.iter().zip(layers::evaluate(&tx.game)?) {
        tx.spend()?;
        let id = old.id;
        let changed = old.controller != new.controller;
        if changed {
            variant22::clear_bearer(&mut tx.game, id);
            counter23::control_changed(tx.game.object_mut(id)?);
        }
        let combat = &mut tx.game.combat;
        if changed
            || !new.front.types.contains(&Kind::Creature)
            || new.front.types.contains(&Kind::Battle)
        {
            combat.attacks.retain(|attack| attack.attacker != id);
            combat.defenders.remove(&id);
            combat
                .blocks
                .retain(|b| b.blocker != id && b.attacker != id);
            combat.blocked.retain(|&attacker| attacker != id);
            combat.first_strikers.retain(|&source| source != id);
        }
        if (changed || old.front.types != new.front.types)
            && combat
                .attacks
                .iter()
                .any(|x| x.defender == Target::Object(id))
        {
            return Err(unsupported("506.4", "exchangeAttackedPermanent"));
        }
    }
    tx.emit(
        &["701.12a", "701.12b", "613.1b"],
        "exchangeControl",
        json!({"first":a,"second":b}),
    );
    Ok(())
}
