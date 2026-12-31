use super::*;
use serde::Serialize;

// Empty is shorthand for the original table, not the *current* survivors.
// The active player's seat persists as an anchor even if they leave mid-turn.
pub(super) fn validate(game: &Game) -> Result<()> {
    if game.range.is_some() && game.players.len() < 3 {
        return Err(Stop::InvalidState {
            reason: "rangeRequiresMultiplayer",
        });
    }
    validate_ring(game, game.active, &game.range_seats)
}

pub(super) fn validate_ring(game: &Game, active: Seat, seats: &[Seat]) -> Result<()> {
    if seats.is_empty() {
        return Ok(());
    }
    let valid_ring = game.range.is_some()
        && seats.len() <= game.players.len()
        && seats.contains(&active)
        && game.apnap().iter().all(|s| seats.contains(s))
        && seats.iter().all(|&s| usize::from(s) < game.players.len())
        && seats
            .iter()
            .zip(seats.iter().cycle().skip(1))
            .filter(|(a, b)| a >= b)
            .count()
            == 1;
    if !valid_ring {
        return Err(Stop::InvalidState {
            reason: "rangeSeats",
        });
    }
    Ok(())
}

// Geometry only: a leaves-the-battlefield observer can still need a former
// controller's position. Current player eligibility is a separate check.
pub(super) fn in_range(game: &Game, source: Seat, subject: Seat) -> bool {
    let Some(radius) = game.range else {
        return true;
    };
    let positions = positions(game.players.len(), &game.range_seats, (source, subject));
    if let Some(radii) = seats26::radii(game) {
        return crate::judge_seats26::reaches(radii, usize::from(source), positions);
    }
    crate::judge_range::within(positions.0, positions.1, positions.2, usize::from(radius))
}

pub(super) fn within_ring(n: usize, seats: &[Seat], pair: (Seat, Seat)) -> bool {
    let (n, a, b) = positions(n, seats, pair);
    crate::judge_range::within(n, a, b, 1)
}

fn positions(n: usize, seats: &[Seat], (source, subject): (Seat, Seat)) -> (usize, usize, usize) {
    if seats.is_empty() {
        (n, usize::from(source), usize::from(subject))
    } else {
        let index = |seat| seats.iter().position(|&s| s == seat).unwrap_or(seats.len());
        (seats.len(), index(source), index(subject))
    }
}

pub(super) fn reaches_object(game: &Game, actor: Seat, object: &Object) -> bool {
    in_range(game, actor, object.controller.unwrap_or(object.owner))
        || (object.zone == Zone::Battlefield
            && object.front.types.contains(&Kind::Battle)
            && object
                .status
                .protector
                .is_some_and(|p| game.live(p) && in_range(game, actor, p)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RangeRequest {
    version: u8,
    operation: String,
    state: Game,
    question: Instruction,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Entity {
    Player(Seat),
    Object(Id),
    Battle { object: Id, protector: Seat },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Prevention {
    Source,
    Recipient,
    Both,
    Neither,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Influence {
        actor: Seat,
        subject: Entity,
    },
    Target {
        controller: Seat,
        chooser: Option<Seat>,
        subject: Entity,
    },
    Choose {
        actor: Seat,
        subject: Entity,
    },
    Mode {
        actor: Seat,
        reference: Entity,
    },
    Choosers {
        controller: Seat,
        eligible: Vec<Seat>,
    },
    Activate {
        actor: Seat,
        object: Id,
    },
    Trigger {
        controller: Seat,
        participants: Vec<Entity>,
    },
    Prevent {
        controller: Seat,
        specified: Prevention,
        source: Id,
        recipient: Entity,
    },
    Affected {
        controller: Seat,
    },
    Win {
        player: Seat,
    },
    Draw {
        controller: Seat,
    },
    MandatoryLoop {
        objects: Vec<Id>,
    },
    Restart {},
}

fn live(game: &Game, seat: Seat) -> Result<()> {
    if !game.live(seat) {
        return Err(Stop::InvalidRequest {
            reason: "expectedLivePlayer",
        });
    }
    Ok(())
}

fn validate_eligible(game: &Game, players: &[Seat]) -> Result<()> {
    if players.is_empty() || players.len() > game.players.len() {
        return Err(Stop::InvalidRequest {
            reason: "eligiblePlayers",
        });
    }
    for (i, &seat) in players.iter().enumerate() {
        live(game, seat)?;
        if players[..i].contains(&seat) {
            return Err(Stop::InvalidRequest {
                reason: "duplicatePlayer",
            });
        }
    }
    Ok(())
}

struct Table<'a> {
    game: &'a Game,
    field: Vec<Object>,
}

impl Table<'_> {
    fn object(&self, id: Id) -> Result<&Object> {
        if let Some(o) = self.field.iter().find(|o| o.id == id) {
            return Ok(o);
        }
        self.game.object(id)
    }

    fn reaches(&self, actor: Seat, subject: &Entity) -> Result<bool> {
        let game = self.game;
        live(game, actor)?;
        let id = match *subject {
            Entity::Player(p) => {
                game.player(p)?;
                return Ok(game.live(p) && in_range(game, actor, p));
            }
            Entity::Object(id) | Entity::Battle { object: id, .. } => id,
        };
        let object = self.object(id)?;
        let controller = object.controller.unwrap_or(object.owner);
        live(game, controller)?;
        let local = in_range(game, actor, controller);
        let battle = object.zone == Zone::Battlefield && object.front.types.contains(&Kind::Battle);
        if let Entity::Battle { protector, .. } = *subject {
            live(game, protector)?;
            if !battle || object.status.protector.is_some_and(|p| p != protector) {
                return Err(Stop::InvalidRequest {
                    reason: "notBattle",
                });
            }
            return Ok(local || in_range(game, actor, protector));
        }
        if battle && !local && object.status.protector.is_none() {
            return Err(unsupported("801.2d", "battleProtector"));
        }
        Ok(reaches_object(game, actor, object))
    }

    fn answer(&self, question: Instruction) -> Result<Value> {
        use Instruction::*;
        let game = self.game;
        let neighborhood = |controller| -> Result<Vec<Seat>> {
            live(game, controller)?;
            Ok(game
                .apnap()
                .into_iter()
                .filter(|&s| in_range(game, controller, s))
                .collect())
        };
        let decision = |rule: &str, allowed: bool| json!({"rule":rule,"allowed":allowed});
        let list = |rule: &str, players: Vec<Seat>| json!({"rule":rule,"players":players});
        Ok(match question {
            Influence { actor, subject } => decision("801.2", self.reaches(actor, &subject)?),
            Target {
                controller,
                chooser,
                subject,
            } => {
                let local = self.reaches(controller, &subject)?;
                let chosen = match chooser {
                    Some(actor) => self.reaches(actor, &subject)?,
                    None => true,
                };
                decision(
                    if local && !chosen { "801.5a" } else { "801.4" },
                    local && chosen,
                )
            }
            Choose { actor, subject } => decision("801.5a", self.reaches(actor, &subject)?),
            Mode { actor, reference } => {
                let local = self.reaches(actor, &reference)?;
                json!({"rule":"801.5b","allowed":true,"referenceInRange":local})
            }
            Choosers {
                controller,
                eligible,
            } => {
                validate_eligible(game, &eligible)?;
                let mut candidates = neighborhood(controller)?;
                candidates.retain(|s| eligible.contains(s));
                if candidates.is_empty() {
                    // Increasing seats are to the left, including across seat zero.
                    candidates.extend(eligible.into_iter().min_by_key(|&s| (s < controller, s)));
                }
                list("801.5c", candidates)
            }
            Activate { actor, object } => {
                decision("801.6", self.reaches(actor, &Entity::Object(object))?)
            }
            Trigger {
                controller,
                participants,
            } => {
                if participants.is_empty() || participants.len() > 4096 {
                    return Err(Stop::InvalidRequest {
                        reason: "eventParticipants",
                    });
                }
                let mut local = true;
                for participant in participants {
                    local &= self.reaches(controller, &participant)?;
                }
                decision("801.7", local)
            }
            Prevent {
                controller,
                specified,
                source,
                recipient,
            } => {
                let from = self.reaches(controller, &Entity::Object(source))?;
                let to = self.reaches(controller, &recipient)?;
                let allowed = match specified {
                    Prevention::Source => from,
                    Prevention::Recipient => to,
                    Prevention::Both | Prevention::Neither => from && to,
                };
                decision("801.13b", allowed)
            }
            Affected { controller } => list("801.10", neighborhood(controller)?),
            Win { player } => {
                if game.range.is_none() {
                    return Err(Stop::InvalidRequest {
                        reason: "noRangeWinConversion",
                    });
                }
                let mut losses = neighborhood(player)?;
                losses.retain(|&s| game.opponents(player, s));
                list("801.14", losses)
            }
            Draw { controller } => list("801.15", neighborhood(controller)?),
            MandatoryLoop { objects } => {
                if objects.is_empty() || objects.len() > game.objects.len() {
                    return Err(Stop::InvalidRequest {
                        reason: "loopObjects",
                    });
                }
                let mut controllers = std::collections::BTreeSet::new();
                for id in objects {
                    let controller = self.object(id)?.controller.ok_or(Stop::InvalidRequest {
                        reason: "loopController",
                    })?;
                    live(game, controller)?;
                    controllers.insert(controller);
                }
                let mut players = game.apnap();
                players.retain(|&s| controllers.iter().any(|&c| in_range(game, c, s)));
                list("801.16", players)
            }
            Restart {} => list("801.17", game.apnap()),
        })
    }
}

fn query(mut request: RangeRequest) -> Result<Value> {
    request.state.admit()?;
    let game = &request.state;
    let table = Table {
        game,
        field: layers::evaluate(game)?,
    };
    let mut answer = table.answer(request.question)?;
    answer["status"] = json!("applied");
    Ok(answer)
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    let invalid = || json!({"version":8,"status":"invalidRequest"});
    let request: RangeRequest =
        super::super::json_input::typed_request(&input).map_err(|_| invalid())?;
    if request.version != 8 || request.operation != "range" {
        return Err(invalid());
    }
    let mut response = query(request).unwrap_or_else(|stop| json!(stop));
    response["version"] = json!(8);
    response["edition"] = json!("2026-11-06");
    if matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    ) {
        Err(response)
    } else {
        Ok(response)
    }
}
