use super::*;
use crate::judge_view::{visibility, Visibility};
use crate::judge_zones::Place;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ViewRequest {
    version: u8,
    operation: String,
    state: Game,
    viewer: Seat,
}

fn place(zone: Zone) -> Place {
    match zone {
        Zone::Library => Place::Library,
        Zone::Hand => Place::Hand,
        Zone::Battlefield => Place::Battlefield,
        Zone::Graveyard => Place::Graveyard,
        Zone::Stack => Place::Stack,
        Zone::Exile => Place::Exile,
        Zone::Command => Place::Command,
    }
}

// Ability programs can contain arbitrary object references and nested faces.
// Keep even inspectable cards on the same nonrecursive allowlist.
pub(super) fn face(f: &Face) -> Value {
    let mut value = json!({
        "name":f.name, "types":f.types, "subtypes":f.subtypes, "colors":f.colors,
        "legendary":f.legendary, "world":f.world, "keywords":f.keywords,
        "power":f.power, "toughness":f.toughness, "loyalty":f.loyalty,
        "defense":f.defense, "manaValue":f.mana_value, "manaLane":f.mana_lane
    });
    if let Some(cost) = &f.mana_cost {
        value["manaCost"] = json!(cost);
    }
    if !f.hexproof_from.is_empty() {
        value["hexproofFrom"] = json!(f.hexproof_from);
    }
    value
}

fn characteristics(raw: &Object, current: &Object) -> Value {
    match raw.zone {
        Zone::Command if raw.status.face_down => face(&Face::default()),
        Zone::Battlefield => face(&current.front),
        Zone::Stack if raw.status.face_down => face(&origin23::masked(
            raw.status.origin23 == Some(origin23::History::Disguise),
        )),
        Zone::Stack => {
            let printed = raw.back.as_ref().filter(|_| raw.status.transformed);
            let actual = raw.status.copy.as_deref().or(printed).unwrap_or(&raw.front);
            if raw.status.bestowed {
                let mut bestowed = actual.clone();
                links23::bestow_face(&mut bestowed);
                face(&bestowed)
            } else {
                face(actual)
            }
        }
        _ => face(&raw.front),
    }
}

fn project(game: &Game, viewer: Seat) -> Result<Value> {
    game.validate()?;
    game.player(viewer)?;
    if formats26::drafting(game) {
        return Ok(
            json!({"status":"applied","view":{"viewer":viewer,"formats26":formats26::view(game,viewer)?}}),
        );
    }
    let field = layers::evaluate(game)?;
    let evaluated: HashMap<_, _> = field.iter().map(|o| (o.id, o)).collect();
    let mut players = Vec::new();
    for (seat, player) in game.players.iter().enumerate() {
        let count = |zone| {
            game.objects
                .iter()
                .filter(|o| usize::from(o.owner) == seat && o.zone == zone)
                .count()
        };
        let mut visible = json!({
            "life":player.life, "mana":player.mana, "poison":player.poison,
            "lost":player.lost, "team":player.team,
            "handCount":count(Zone::Hand), "libraryCount":count(Zone::Library),
            "graveyardCount":count(Zone::Graveyard), "exileCount":count(Zone::Exile),
            "commandCount":count(Zone::Command)
        });
        if player.shroud {
            visible["shroud"] = json!(true);
        }
        if player.hexproof {
            visible["hexproof"] = json!(true);
        }
        players.push(visible);
    }

    let mut objects = Vec::new();
    let mut public = HashMap::new();
    for raw in &game.objects {
        if variant22::in_deck(game, raw) || traits23::phased_out(raw) {
            continue;
        }
        let current = if raw.zone == Zone::Battlefield {
            *evaluated.get(&raw.id).ok_or(Stop::InvalidState {
                reason: "missingPermanent",
            })?
        } else {
            raw
        };
        let status = &raw.status;
        let access = visibility(
            place(raw.zone),
            raw.owner,
            current.controller,
            viewer,
            status.face_down,
            game.outcome.is_some(),
        );
        let hidden_access = matches!(status.links23,Some(links23::Link::Hidden{source,viewers}) if raw.zone==Zone::Exile && (viewers & (1<<viewer)!=0 || evaluated.get(&source).is_some_and(|o|o.controller==Some(viewer))));
        let access = if hidden_access
            || choices22::public(game, raw.id)
            || matches!(status.origin23, Some(origin23::History::Foretold(_)))
                && (viewer == raw.owner || game.outcome.is_some())
        {
            Visibility::Inspect
        } else {
            access
        };
        let revealed = raw.zone == Zone::Hand && resource22::revealed(game, raw);
        if matches!(access, Visibility::Count) && !revealed {
            continue;
        }
        let mut object = json!({
            "zone":raw.zone, "owner":raw.owner, "controller":current.controller,
            "faceDown":status.face_down, "characteristics":characteristics(raw, current)
        });
        if raw.zone == Zone::Stack && status.origin23 == Some(origin23::History::Prototype) {
            object["characteristics"] = face(&definitions::inspect(game, raw.id)?);
        }
        if raw.split.is_some() && !status.face_down {
            let mut projected = face(objects21::printed(raw)?.as_ref());
            objects21::describe(raw, &mut projected, face);
            object["characteristics"] = projected;
        }
        let secret_agenda = raw.zone == Zone::Command
            && status.face_down
            && raw.front.traits23.as_ref().is_some_and(|p| p.hidden_agenda);
        if (matches!(access, Visibility::Inspect) || revealed)
            && (!secret_agenda || raw.owner == viewer)
        {
            object["front"] = if raw.split.is_some() {
                object["characteristics"].clone()
            } else {
                face(&raw.front)
            };
            object["back"] = raw.back.as_ref().map(face).unwrap_or(Value::Null);
            if let Some(name) = status
                .traits23
                .as_ref()
                .and_then(|s| s.chosen_name.as_ref())
            {
                object["chosenName"] = json!(name);
            }
            if hidden_access {
                object["characteristics"] = face(&Face::default());
            }
            if let Some(merge) = &status.merged {
                object["under"] = json!(merge
                    .under
                    .iter()
                    .map(|c| face(&c.front))
                    .collect::<Vec<_>>());
            }
        }
        if raw.zone == Zone::Battlefield {
            if let Some(origin) = status.concealed {
                object["concealed"] = json!(origin);
            }
            object["permanent"] = json!({
                "tapped":status.tapped, "damage":status.damage, "plus":status.plus,
                "minus":status.minus, "loyalty":status.loyalty, "defense":status.defense
            });
            if current.front.types.contains(&Kind::Battle) {
                object["characteristics"]["defense"] = json!(status.defense);
                object["permanent"]["protector"] = json!(status.protector);
            }
            if status.harnessed {
                object["permanent"]["harnessed"] = json!(true);
            }
        }
        if status.time > 0 {
            object["time"] = json!(status.time);
        }
        if raw.zone != Zone::Hand {
            public.insert(raw.id, objects.len());
        }
        objects.push(object);
    }

    for raw in game
        .objects
        .iter()
        .filter(|o| o.zone == Zone::Battlefield && !traits23::phased_out(o))
    {
        if let Some(host) = raw.status.attached_to {
            objects[public[&raw.id]]["permanent"]["attachedTo"] = match host {
                attachments::Host::Player { player } => json!({"player":player}),
                attachments::Host::Object(id) => public
                    .get(&id)
                    .map_or(Value::Null, |index| json!({"index":index})),
            };
        }
    }

    // A missing or private source must not become a cross-zone tracking key.
    let mut stack = Vec::new();
    for frame in &game.stack {
        let targets: Vec<_> = frame
            .targets
            .iter()
            .map(|target| match target {
                Target::Player(seat) => json!({"player":seat}),
                Target::Object(id) => public
                    .get(id)
                    .map_or(Value::Null, |index| json!({"index":index})),
            })
            .collect();
        stack.push(json!({
            "spell":frame.spell, "controller":frame.controller,
            "sourceIndex":public.get(&frame.source), "targets":targets
        }));
    }
    let mut result = json!({
        "status":"applied", "view":{
            "viewer":viewer, "active":game.active, "priority":game.priority,
            "turn":game.turn, "step":game.step, "variant":game.variant,
            "outcome":game.outcome, "players":players, "objects":objects, "stack":stack
        }
    });
    if game.formats26.is_some() {
        result["view"]["formats26"] = formats26::view(game, viewer)?;
    }
    Ok(result)
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    // A serde diagnostic may quote a private string or field name.
    let invalid = || json!({"version":8,"status":"invalidRequest"});
    let request: ViewRequest =
        super::super::json_input::typed_request(&input).map_err(|_| invalid())?;
    if request.version != 8 || request.operation != "view" {
        return Err(invalid());
    }
    let mut response = match project(&request.state, request.viewer) {
        Ok(view) => view,
        Err(Stop::InvalidRequest { .. }) => return Err(invalid()),
        Err(Stop::InvalidState { .. } | Stop::Illegal { .. }) => {
            return Err(json!({"version":8,"status":"invalidState"}));
        }
        Err(Stop::Suspended { .. }) => json!({"status":"suspended"}),
        Err(Stop::Indeterminate { .. }) => json!({"status":"indeterminate"}),
        Err(Stop::Unsupported { .. } | Stop::ChoiceRequired { .. }) => {
            json!({"status":"unsupported"})
        }
    };
    response["version"] = json!(8);
    response["edition"] = json!("2026-11-06");
    Ok(response)
}
