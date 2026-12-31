use super::action::Event;
use super::model::{Game, Id, Object, Player, Seat, Variant};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::VecDeque;

pub type Result<T> = std::result::Result<T, Stop>;

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum Stop {
    InvalidRequest {
        reason: &'static str,
    },
    InvalidState {
        reason: &'static str,
    },
    Illegal {
        rule: &'static str,
        reason: &'static str,
    },
    Unsupported {
        rule: String,
        reason: &'static str,
    },
    ChoiceRequired {
        #[serde(skip_serializing_if = "Vec::is_empty")]
        shown: Vec<Value>,
        rule: &'static str,
        actor: Seat,
        options: Vec<Value>,
    },
    Indeterminate {
        rule: &'static str,
        reason: &'static str,
    },
    Suspended {
        reason: &'static str,
    },
}

pub fn illegal(rule: &'static str, reason: &'static str) -> Stop {
    Stop::Illegal { rule, reason }
}

pub fn unsupported(rule: &str, reason: &'static str) -> Stop {
    Stop::Unsupported {
        rule: rule.to_owned(),
        reason,
    }
}

pub fn capacity() -> Stop {
    Stop::Suspended {
        reason: "representationLimit",
    }
}

impl Game {
    pub fn player(&self, seat: Seat) -> Result<&Player> {
        self.players
            .get(usize::from(seat))
            .ok_or(Stop::InvalidState { reason: "seat" })
    }

    pub fn player_mut(&mut self, seat: Seat) -> Result<&mut Player> {
        self.players
            .get_mut(usize::from(seat))
            .ok_or(Stop::InvalidState { reason: "seat" })
    }

    pub fn live(&self, seat: Seat) -> bool {
        self.players.get(usize::from(seat)).is_some_and(|p| !p.lost)
    }

    pub fn opponents(&self, a: Seat, b: Seat) -> bool {
        self.live(a)
            && self.live(b)
            && a != b
            && (self.variant != Variant::Teams
                || self.players[usize::from(a)].team != self.players[usize::from(b)].team)
    }

    pub fn apnap(&self) -> Vec<Seat> {
        let n = self.players.len();
        (0..n)
            .filter_map(|i| Seat::try_from((usize::from(self.active) + i) % n).ok())
            .filter(|&seat| self.live(seat))
            .collect()
    }

    pub fn next(&self, after: Seat) -> Result<Seat> {
        let order = self.apnap();
        order
            .iter()
            .copied()
            .filter(|s| *s > after)
            .min()
            .or_else(|| order.into_iter().min())
            .ok_or(Stop::InvalidState {
                reason: "noPlayers",
            })
    }

    pub fn object(&self, id: Id) -> Result<&Object> {
        self.objects
            .iter()
            .find(|o| o.id == id)
            .ok_or_else(|| illegal("400.7", "unknownObject"))
    }

    pub fn object_mut(&mut self, id: Id) -> Result<&mut Object> {
        self.objects
            .iter_mut()
            .find(|o| o.id == id)
            .ok_or_else(|| illegal("400.7", "unknownObject"))
    }

    pub fn allocate(&mut self) -> Result<Id> {
        let id = self.next_id;
        self.next_id = crate::identity::advance_cursor(id).ok_or_else(capacity)?;
        Ok(id)
    }
}

#[derive(Clone)]
pub struct Tx {
    pub links23_random: VecDeque<Vec<usize>>,
    pub cast23: VecDeque<super::Proposal>,
    pub origin23: Option<Box<super::program::Proposal>>,
    pub stack_cause: bool,
    pub damage_recipient: Option<Seat>,
    pub disclosures: Vec<(Id, Option<Seat>)>,
    pub game: Game,
    pub events: Vec<Event>,
    pub fuel: u64,
    pub choices: VecDeque<usize>,
    pub commander_checked: std::collections::BTreeSet<Id>,
    // Resolving frames have already left the stack. Only the current
    // transaction may consult these retired battlefield identities.
    pub departed: std::collections::BTreeMap<Id, (super::model::Face, Seat)>,
    pub departed_monstrous: std::collections::BTreeMap<Id, u64>,
    pub mana_log: Vec<Id>,
    pub mill_log: Vec<Vec<Id>>,
    pub irreversible: bool,
    pub aura_target: Option<super::attachments::Host>,
    pub simultaneous_gains: Option<Vec<super::action::Occurrence>>,
    pub deferred_departure: Option<Id>,
    pub deferred_detach: Vec<super::action::Occurrence>,
}

impl Tx {
    pub(super) fn spent_red(&mut self, seat: Seat) -> Result<()> {
        let p = self.game.player_mut(seat)?;
        p.battle23 = p.battle23.min(p.mana[3]);
        Ok(())
    }
    pub fn spend(&mut self) -> Result<()> {
        self.fuel = self
            .fuel
            .checked_sub(1)
            .ok_or(Stop::Suspended { reason: "fuel" })?;
        Ok(())
    }

    pub fn emit(&mut self, rules: &[&'static str], event: &'static str, details: Value) {
        self.events.push(Event {
            rules: rules.to_vec(),
            event,
            details,
        });
    }

    // Decision indices are scoped to one action. Missing answers request a
    // replay from its checkpoint, never a partially modified public board.
    pub fn choose(
        &mut self,
        actor: Seat,
        rule: &'static str,
        options: Vec<Value>,
    ) -> Result<usize> {
        match options.len() {
            0 => Err(illegal(rule, "noChoices")),
            1 => Ok(0),
            _ => match self.choices.pop_front() {
                None => {
                    // The public state rolls back, but the chooser may inspect
                    // cards shown to them during this part of resolution.
                    let shown = super::choices22::shown(self, actor);
                    Err(Stop::ChoiceRequired {
                        rule,
                        actor,
                        options,
                        shown,
                    })
                }
                Some(index) if index < options.len() => {
                    self.emit(
                        &[rule],
                        "choice",
                        json!({
                            "rule": rule, "actor": actor, "index": index
                        }),
                    );
                    Ok(index)
                }
                Some(_) => Err(illegal(rule, "invalidChoice")),
            },
        }
    }
}
