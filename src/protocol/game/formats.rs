//! Focused rulings at caller-supplied command-zone procedure boundaries.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

pub(super) mod planar;
pub(super) mod schemes;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum CardType {
    Plane,
    Phenomenon,
    Scheme,
    OngoingScheme,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct Card {
    pub(super) id: Id,
    pub(super) name: String,
    pub(super) card_type: CardType,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Exposed {
    pub(super) deck: usize,
    pub(super) card: Card,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    deny_unknown_fields,
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub(super) enum Format {
    Planechase {
        communal: bool,
        decks: Vec<VecDeque<Card>>,
        exposed: Option<Exposed>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        additional_exposed: Vec<Exposed>,
        #[serde(default)]
        roll_turn: u64,
        #[serde(default)]
        rolls: u64,
        walk_trigger: Option<Seat>,
    },
    Archenemy {
        archenemy: Seat,
        deck: VecDeque<Card>,
        #[serde(default)]
        exposed: Vec<Card>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        detached: Vec<Card>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        face_up_in_deck: Vec<Id>,
        #[serde(default)]
        last_entry: u64,
    },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Snapshot {
    game: Game,
    format: Format,
    #[serde(default)]
    external_checkpoint: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Die {
    Blank,
    Chaos,
    Planeswalker,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    deny_unknown_fields,
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Instruction {
    ResumeExternal {},
    StartingPlane {},
    Roll {
        result: Die,
        payment: Option<Mana>,
    },
    EffectRoll {
        result: Die,
    },
    ResolveWalk {},
    CounterWalk {},
    EffectWalk {},
    OwnerLeft {},
    CheckPhenomenon {
        source_trigger_live: bool,
        card: Option<Id>,
    },
    BeginPrecombatMain {},
    SetInMotion {
        cards: Vec<Option<Id>>,
    },
    Abandon {
        card: Id,
    },
    CheckSchemes {
        pending: bool,
        stacked: bool,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatCommand {
    actor: Seat,
    action: Instruction,
    #[serde(default)]
    choices: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FormatRequest {
    version: u8,
    operation: String,
    state: Snapshot,
    actions: Vec<FormatCommand>,
    fuel: Option<u64>,
}

fn invalid(reason: &'static str) -> Stop {
    Stop::InvalidState { reason }
}

impl Snapshot {
    fn validate(&self) -> Result<()> {
        let g = &self.game;
        g.validate()?;
        if g.formats26.is_some() {
            return Err(unsupported("117.5", "useAdjudicate"));
        }
        if g.outcome.is_some()
            || (g.players.iter().any(|p| p.lost)
                && !matches!(
                    self.format,
                    Format::Planechase {
                        communal: false,
                        ..
                    }
                ))
        {
            return Err(unsupported("800.4a", "departuresOrTerminal"));
        }
        self.format.validate(g)
    }
}

impl Format {
    pub(super) fn validate(&self, g: &Game) -> Result<()> {
        let mut ids = HashSet::new();
        let mut check = |c: &Card| -> Result<()> {
            if c.id == 0 || c.name.trim().is_empty() || !ids.insert(c.id) {
                Err(invalid("formatCardIdentity"))
            } else {
                Ok(())
            }
        };
        match self {
            Format::Planechase {
                communal,
                decks,
                exposed,
                additional_exposed,
                roll_turn,
                rolls,
                walk_trigger,
            } => {
                if g.variant != Variant::Ordinary {
                    return Err(unsupported("901.2", "nonOrdinaryPlanarTurnStructure"));
                }
                let seats = g.players.len();
                if decks.len() != if *communal { 1 } else { seats }
                    || exposed
                        .iter()
                        .chain(additional_exposed)
                        .any(|e| e.deck >= decks.len())
                    || (exposed.is_none() && !additional_exposed.is_empty())
                    || *roll_turn > g.turn
                    || (*roll_turn == 0 && *rolls != 0)
                    || walk_trigger.is_some_and(|s| usize::from(s) >= seats)
                    || (exposed.is_none() && (*roll_turn != 0 || walk_trigger.is_some()))
                {
                    return Err(invalid("planarSnapshot"));
                }
                for (index, deck) in decks.iter().enumerate() {
                    let mut names = HashSet::new();
                    let mut phenomena = 0;
                    for c in deck.iter().chain(
                        exposed
                            .iter()
                            .chain(additional_exposed)
                            .filter(|e| e.deck == index)
                            .map(|e| &e.card),
                    ) {
                        check(c)?;
                        if !names.insert(&c.name)
                            || !matches!(c.card_type, CardType::Plane | CardType::Phenomenon)
                        {
                            return Err(invalid("planarDeck"));
                        }
                        phenomena += usize::from(c.card_type == CardType::Phenomenon);
                    }
                    let n = if *communal { seats } else { 1 };
                    if !*communal && g.players[index].lost && names.is_empty() {
                        continue;
                    }
                    if names.len() < (10 * n).min(40) || phenomena > 2 * n {
                        return Err(invalid("planarComposition"));
                    }
                }
            }
            Format::Archenemy {
                archenemy,
                deck,
                exposed,
                detached,
                face_up_in_deck,
                last_entry,
            } => {
                if usize::from(*archenemy) >= g.players.len()
                    || (!g.live(*archenemy) && g.outcome.is_none())
                    || *last_entry > g.turn
                    || deck.len() + exposed.len() + detached.len() < 20
                {
                    return Err(invalid("schemeSnapshot"));
                }
                if g.variant == Variant::Commander {
                    return Err(unsupported("904.13", "archenemyCommander"));
                }
                if g.variant == Variant::Teams {
                    let solo = usize::from(*archenemy);
                    let mut allies = g
                        .players
                        .iter()
                        .enumerate()
                        .filter(|(seat, _)| *seat != solo);
                    let ally = allies.next().and_then(|(_, p)| p.team);
                    if ally == g.players[solo].team || allies.any(|(_, p)| p.team != ally) {
                        return Err(invalid("archenemyTeams"));
                    }
                }
                let mut names = HashMap::new();
                let in_deck: HashSet<_> = deck.iter().map(|c| c.id).collect();
                let mut marked = HashSet::new();
                if face_up_in_deck
                    .iter()
                    .any(|id| !in_deck.contains(id) || !marked.insert(*id))
                {
                    return Err(invalid("faceUpSchemeDeck"));
                }
                for c in deck.iter().chain(exposed).chain(detached) {
                    check(c)?;
                    let copies = names.entry(&c.name).or_insert(0);
                    *copies += 1;
                    if *copies > 2
                        || !matches!(c.card_type, CardType::Scheme | CardType::OngoingScheme)
                    {
                        return Err(invalid("schemeDeck"));
                    }
                }
            }
        }
        Ok(())
    }
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    let r: FormatRequest = super::super::json_input::typed_request(&input)
        .map_err(|e| json!({"version":8,"status":"invalidRequest","reason":e.to_string()}))?;
    if r.version != 8 || r.operation != "variant" || r.actions.len() > 1024 {
        return Err(json!({"version":8,"status":"invalidRequest","reason":"operationOrSize"}));
    }
    let mut state = r.state;
    let mut fuel = r.fuel.unwrap_or(4096);
    let mut events = Vec::new();
    let mut committed = 0;
    let mut decision = state.validate();
    for command in r.actions {
        if decision.is_err() {
            break;
        }
        let mut tx = Tx::stage(&state.game, command.choices, fuel);
        let mut format = state.format.clone();
        let mut external = state.external_checkpoint;
        decision = (|| {
            tx.spend()?;
            if !tx.game.live(command.actor) {
                return Err(invalid("actor"));
            }
            if matches!(command.action, Instruction::ResumeExternal {}) {
                if !external {
                    return Err(illegal("117.5", "noExternalCheckpoint"));
                }
                external = false;
            } else {
                if external {
                    return Err(unsupported("117.5", "externalCardTextCheckpoint"));
                }
                external = match &format {
                    Format::Planechase { .. } => {
                        planar::apply(&mut tx, &mut format, command.actor, command.action)?
                    }
                    Format::Archenemy { .. } => {
                        schemes::apply(&mut tx, &mut format, command.actor, command.action)?
                    }
                };
            }
            if !tx.choices.is_empty() {
                return Err(illegal("101.4", "unusedChoices"));
            }
            Ok(())
        })();
        fuel = tx.fuel;
        if decision.is_ok() {
            state = Snapshot {
                game: tx.game,
                format,
                external_checkpoint: external,
            };
            events.extend(tx.events);
            committed += 1;
        }
    }
    let mut out = decision.map_or_else(|e| json!(e), |()| json!({"status":"applied"}));
    out["state"] = json!(state);
    out["events"] = json!(events);
    out["version"] = json!(8);
    out["edition"] = json!("2026-11-06");
    out["remainingFuel"] = json!(fuel);
    out["committed"] = json!(committed);
    if matches!(out["status"].as_str(), Some("invalidState" | "illegal")) {
        Err(out)
    } else {
        Ok(out)
    }
}
