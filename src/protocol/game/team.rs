//! CR 810 resource checkpoints, not ordinary multiplayer seats with copied totals.
use super::*;
use crate::judge_team::{change_life, pay_pair, settle, Pool};
use crate::life::Player as Side;
use crate::progression::Outcome as ResultOfLosses;
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Head {
    mana: Mana,
    #[serde(default = "opening_hand")]
    hand_size: u64,
    failed_draw: bool,
    cant_gain_life: bool,
    cant_lose_life: bool,
    cant_get_poison: bool,
    cant_win: bool,
    cant_lose: bool,
}

fn opening_hand() -> u64 {
    7
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
struct Team {
    life: i64,
    poison: u64,
    members: [Head; 2],
}

impl Default for Team {
    fn default() -> Self {
        Self {
            life: 30,
            poison: 0,
            members: std::array::from_fn(|_| Head {
                hand_size: opening_hand(),
                ..Head::default()
            }),
        }
    }
}

impl Team {
    fn pool(&self) -> Pool {
        Pool {
            life: self.life,
            poison: self.poison,
            protected: self.members.iter().any(|p| p.cant_lose),
            failed_draw: self.members.iter().any(|p| p.failed_draw),
        }
    }

    fn prevents(&self, gain: bool) -> bool {
        self.members.iter().any(|p| {
            if gain {
                p.cant_gain_life
            } else {
                p.cant_lose_life
            }
        })
    }
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Snapshot {
    teams: [Team; 2],
    starting_team: Seat,
    outcome: Option<Outcome>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TeamRequest {
    version: u8,
    operation: String,
    state: Snapshot,
    actions: Vec<TeamCommand>,
    fuel: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TeamCommand {
    actor: Seat,
    action: TeamAction,
    #[serde(default)]
    choices: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
enum TeamAction {
    Check {},
    Concede {},
    Apply {
        effects: Vec<Effect>,
    },
    Damage {
        player: Seat,
        amount: u64,
        #[serde(default)]
        infect: bool,
        #[serde(default)]
        lifelink: bool,
    },
    PayLife {
        amounts: [u64; 2],
    },
    SetLife {
        player: Seat,
        life: i64,
        #[serde(default)]
        both: bool,
    },
    ExchangeLife {
        players: [Seat; 2],
    },
    RemovePoison {
        player: Seat,
        amount: u64,
    },
    Results {
        wins: Vec<Seat>,
        losses: Vec<Seat>,
    },
    #[serde(other)]
    Unsupported,
}

const SEATS: [[Seat; 2]; 2] = [[0, 1], [2, 3]];

fn side(player: Seat) -> Result<usize> {
    if player >= 4 {
        return Err(illegal("810.1", "seat"));
    }
    Ok(usize::from(player / 2))
}

struct Stage {
    state: Snapshot,
    events: Vec<Event>,
    fuel: u64,
}

impl Stage {
    fn spend(&mut self) -> Result<()> {
        self.fuel = self
            .fuel
            .checked_sub(1)
            .ok_or(Stop::Suspended { reason: "fuel" })?;
        Ok(())
    }

    fn emit(&mut self, rules: &[&'static str], event: &'static str, details: Value) {
        self.events.push(Event {
            rules: rules.to_vec(),
            event,
            details,
        });
    }

    fn finish(&mut self, result: ResultOfLosses, rule: &'static str) {
        let outcome = match result {
            ResultOfLosses::Draw => Outcome::Draw,
            ResultOfLosses::Winner(Side::One) => Outcome::Winners(SEATS[0].to_vec()),
            ResultOfLosses::Winner(Side::Two) => Outcome::Winners(SEATS[1].to_vec()),
        };
        self.emit(
            &["104.1", "810.8a", rule],
            "gameOver",
            json!({"outcome":outcome}),
        );
        self.state.outcome = Some(outcome);
    }

    fn departures(&mut self, result: Option<ResultOfLosses>) {
        if let Some(outcome) = result {
            let rule = match outcome {
                ResultOfLosses::Draw => "104.4d",
                ResultOfLosses::Winner(_) => "104.2c",
            };
            self.finish(outcome, rule);
        }
    }

    fn check(&mut self) {
        let [a, b] = &self.state.teams;
        let result = settle(a.pool(), b.pool());
        for i in 0..2 {
            let pool = self.state.teams[i].pool();
            let mut rules = vec!["704.3", "810.8a"];
            if pool.life <= 0 {
                rules.extend(["704.6a", "810.8c"]);
            }
            if pool.poison >= 15 {
                rules.extend(["704.6b", "810.8d"]);
            }
            if pool.failed_draw {
                rules.push("704.5b");
            }
            if rules.len() > 2 {
                self.emit(
                    &rules,
                    "teamLossCheck",
                    json!({"team":i,"protected":pool.protected}),
                );
            }
            for member in &mut self.state.teams[i].members {
                member.failed_draw = false;
            }
        }
        self.departures(result);
    }

    fn results(&mut self, wins: &[Seat], losses: &[Seat]) -> Result<()> {
        let mut lost = [false; 2];
        let mut won = [false; 2];
        for &player in losses {
            self.spend()?;
            let i = side(player)?;
            lost[i] = !self.state.teams[i].pool().protected;
            self.emit(
                &["104.3e", "810.8a"],
                "lossEffect",
                json!({"player":player,"team":i,"prevented":!lost[i]}),
            );
        }
        for &player in wins {
            self.spend()?;
            let i = side(player)?;
            won[i] = !lost[i] && !self.state.teams[i].members.iter().any(|p| p.cant_win);
            self.emit(
                &["104.2b", "104.3f", "810.8a"],
                "winEffect",
                json!({"player":player,"team":i,"prevented":!won[i]}),
            );
        }
        self.departures(crate::progression::settle_losses(lost[0], lost[1]));
        if self.state.outcome.is_none() {
            let winner = match won {
                [true, true] => return Err(unsupported("104.2b", "competingWins")),
                [true, false] => Side::One,
                [false, true] => Side::Two,
                [false, false] => return Ok(()),
            };
            self.finish(ResultOfLosses::Winner(winner), "104.2b");
        }
        Ok(())
    }

    fn life(&mut self, player: Seat, amount: u64, gain: bool, rule: &'static str) -> Result<()> {
        let i = side(player)?;
        let team = &mut self.state.teams[i];
        if amount == 0 || team.prevents(gain) {
            return Ok(());
        }
        team.life = change_life(team.life, amount, gain).ok_or_else(capacity)?;
        let life = team.life;
        self.emit(
            &["810.9", "119.3", rule],
            if gain { "gainLife" } else { "loseLife" },
            json!({"player":player,"team":i,"amount":amount,"life":life}),
        );
        Ok(())
    }

    fn poison(&mut self, player: Seat, amount: u64, add: bool) -> Result<()> {
        let i = side(player)?;
        let team = &mut self.state.teams[i];
        let before = team.poison;
        if add {
            if team.members.iter().any(|p| p.cant_get_poison) {
                return Ok(());
            }
            team.poison = before.checked_add(amount).ok_or_else(capacity)?;
        } else {
            team.poison = crate::judge_changes::remaining(before, amount);
        }
        let poison = team.poison;
        if poison != before {
            self.emit(
                &["810.10", if add { "810.10c" } else { "810.10b" }],
                if add { "poison" } else { "removePoison" },
                json!({"player":player,"team":i,"amount":poison.abs_diff(before),"poison":poison}),
            );
        }
        Ok(())
    }

    fn damage(
        &mut self,
        actor: Seat,
        player: Seat,
        amount: u64,
        infect: bool,
        lifelink: bool,
    ) -> Result<()> {
        let i = side(player)?;
        if amount == 0 {
            return Ok(());
        }
        self.emit(
            &["810.9", "120.4b", if infect { "120.3b" } else { "120.3a" }],
            "damage",
            json!({"controller":actor,"player":player,"team":i,"amount":amount,"infect":infect}),
        );
        if infect {
            self.poison(player, amount, true)?;
        } else {
            self.life(player, amount, false, "120.3a")?;
        }
        if lifelink {
            self.life(actor, amount, true, "120.3f")?;
        }
        Ok(())
    }

    fn proliferate(
        &mut self,
        actor: Seat,
        choices: &mut impl Iterator<Item = usize>,
    ) -> Result<()> {
        side(actor)?;
        let mut selected = Vec::new();
        let mut recipients = Vec::new();
        for (i, members) in SEATS.iter().enumerate() {
            if self.state.teams[i].poison == 0 {
                continue;
            }
            let mut heads = Vec::new();
            for &seat in members {
                self.spend()?;
                let options = vec![Value::Null, json!({"player":seat})];
                let index = choices.next().ok_or(Stop::ChoiceRequired {
                    shown: Vec::new(),
                    rule: "701.34a",
                    actor,
                    options,
                })?;
                match index {
                    0 => (),
                    1 => heads.push(seat),
                    _ => return Err(illegal("701.34a", "invalidChoice")),
                }
            }
            selected.extend_from_slice(&heads);
            let pick = if heads.len() == 2 {
                choices.next().ok_or_else(|| Stop::ChoiceRequired {
                    shown: Vec::new(),
                    rule: "701.34b",
                    actor,
                    options: members.map(|seat| json!(seat)).to_vec(),
                })?
            } else {
                0
            };
            if let Some(&first) = heads.first() {
                let seat =
                    crate::judge_exceptions22::poison_recipient(first, heads.get(1).copied(), pick)
                        .ok_or_else(|| illegal("701.34b", "invalidChoice"))?;
                recipients.push(seat);
            }
        }
        for &seat in &recipients {
            self.poison(seat, 1, true)?;
        }
        self.emit(
            &["701.34a", "701.34b", "810.10d"],
            "proliferate",
            json!({"player":actor,"selected":selected,"recipients":recipients}),
        );
        Ok(())
    }

    fn effect(
        &mut self,
        actor: Seat,
        effect: Effect,
        choices: &mut impl Iterator<Item = usize>,
    ) -> Result<()> {
        let player = |subject| match subject {
            Subject::Controller => Ok(actor),
            Subject::Player(seat) => Ok(seat),
            _ => Err(unsupported("810.5", "nonPlayerSubject")),
        };
        match effect {
            Effect::Perform { instruction } => match *instruction {
                mechanics::Instruction::Proliferate { subject } => {
                    self.proliferate(player(subject)?, choices)
                }
                _ => Err(unsupported("810.5", "teamEffect")),
            },
            Effect::Change {
                subject,
                kind,
                amount,
            } => {
                let seat = player(subject)?;
                match kind {
                    Change::Damage => self.damage(actor, seat, amount, false, false),
                    Change::GainLife => self.life(seat, amount, true, "810.9g"),
                    Change::LoseLife => self.life(seat, amount, false, "810.9h"),
                    Change::Poison => self.poison(seat, amount, true),
                    _ => Err(unsupported("810.5", "individualResource")),
                }
            }
            Effect::Win { subject } => self.results(&[player(subject)?], &[]),
            Effect::Lose { subject } => self.results(&[], &[player(subject)?]),
            Effect::Unsupported { rule } => Err(unsupported(&rule, "effect")),
            _ => Err(unsupported("810.5", "teamEffect")),
        }
    }

    fn set(&mut self, player: Seat, life: i64, rule: &'static str) -> Result<()> {
        let old = self.state.teams[side(player)?].life;
        self.life(player, old.abs_diff(life), life > old, rule)
    }

    fn exchange(&mut self, players: [Seat; 2]) -> Result<()> {
        let [a, b] = players;
        let (i, j) = (side(a)?, side(b)?);
        let (left, right) = (&self.state.teams[i], &self.state.teams[j]);
        let (x, y) = (left.life, right.life);
        if i == j || x == y || left.prevents(x < y) || right.prevents(y < x) {
            self.emit(
                &["810.9e", "701.12a", "701.12c"],
                "exchangeUnchanged",
                json!({"players":players}),
            );
            return Ok(());
        }
        self.set(a, y, "701.12c")?;
        self.set(b, x, "701.12c")
    }

    fn apply(&mut self, command: TeamCommand) -> Result<()> {
        self.spend()?;
        let actor = command.actor;
        let i = side(actor)?;
        let mut choices = command.choices.into_iter();
        match command.action {
            TeamAction::Check {} => {}
            TeamAction::Concede {} => {
                self.emit(
                    &["104.3a", "810.8b"],
                    "concede",
                    json!({"player":actor,"team":i}),
                );
                self.departures(crate::progression::settle_losses(i == 0, i == 1));
            }
            TeamAction::Apply { effects } => {
                for effect in effects {
                    self.spend()?;
                    self.effect(actor, effect, &mut choices)?;
                    if self.state.outcome.is_some() {
                        break;
                    }
                }
            }
            TeamAction::Damage {
                player,
                amount,
                infect,
                lifelink,
            } => self.damage(actor, player, amount, infect, lifelink)?,
            TeamAction::RemovePoison { player, amount } => self.poison(player, amount, false)?,
            TeamAction::PayLife { amounts } => {
                let team = &mut self.state.teams[i];
                let life = pay_pair(team.life, amounts[0], amounts[1], team.prevents(false))
                    .ok_or_else(|| illegal("810.9b", "teamLifePayment"))?;
                team.life = life;
                self.emit(
                    &["119.4a", "119.4b", "810.9b", "810.9h"],
                    "lifePaid",
                    json!({"team":i,"players":SEATS[i],"amounts":amounts,"life":life}),
                );
            }
            TeamAction::SetLife { player, life, both } => {
                let members = SEATS[side(player)?];
                let selected = if both {
                    let choice = choices.next().ok_or_else(|| Stop::ChoiceRequired {
                        shown: Vec::new(),
                        rule: "810.9d",
                        actor: members[0],
                        options: members.map(|seat| json!(seat)).to_vec(),
                    })?;
                    let seat = *members
                        .get(choice)
                        .ok_or_else(|| illegal("810.9d", "invalidChoice"))?;
                    self.emit(
                        &["805.2", "810.9d"],
                        "choice",
                        json!({"actor":members[0],"index":choice,"player":seat}),
                    );
                    seat
                } else {
                    player
                };
                self.set(selected, life, "810.9c")?;
            }
            TeamAction::ExchangeLife { players } => self.exchange(players)?,
            TeamAction::Results { wins, losses } => self.results(&wins, &losses)?,
            TeamAction::Unsupported => return Err(unsupported("805.5", "teamAction")),
        }
        if choices.next().is_some() {
            return Err(illegal("101.4", "unusedChoices"));
        }
        if self.state.outcome.is_none() {
            self.check();
        }
        Ok(())
    }
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    let request: TeamRequest = super::super::json_input::typed_request(&input)
        .map_err(|e| json!({"version":8,"status":"invalidRequest","reason":e.to_string()}))?;
    if request.version != 8 || request.operation != "team" || request.actions.len() > 1024 {
        return Err(json!({"version":8,"status":"invalidRequest","reason":"operationOrSize"}));
    }
    let mut state = request.state;
    if state.starting_team >= 2 || state.outcome.is_some() {
        return Err(json!({"version":8,"status":"invalidState","reason":"teamSnapshot"}));
    }
    let mut events = Vec::new();
    let mut committed = 0usize;
    let mut fuel = request.fuel.unwrap_or(4096);
    let mut response = json!({"status":"applied"});
    for command in request.actions {
        let mut tx = Stage {
            state: state.clone(),
            events: Vec::new(),
            fuel,
        };
        let decision = tx.apply(command);
        fuel = tx.fuel;
        let receipt = judge::finish(state, decision.map(|()| (tx.state, tx.events)));
        state = receipt.state;
        events.extend(receipt.events);
        if let Some(stop) = receipt.failure {
            response = json!(stop);
            break;
        }
        committed += 1;
        if state.outcome.is_some() {
            response["status"] = json!("gameOver");
            break;
        }
    }
    response["version"] = json!(8);
    response["edition"] = json!("2026-11-06");
    response["skipFirstDrawTeam"] = json!(state.starting_team);
    response["state"] = json!(state);
    response["events"] = json!(events);
    response["remainingFuel"] = json!(fuel);
    response["committed"] = json!(committed);
    if matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidState")
    ) {
        Err(response)
    } else {
        Ok(response)
    }
}
