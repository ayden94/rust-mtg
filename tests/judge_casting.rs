mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn object(id: u64, zone: &str, face: Value) -> Value {
    let mut object = json!({"id":id,"card":id,"owner":0,"zone":zone,"front":face});
    if zone == "battlefield" {
        object["controller"] = json!(0);
    }
    object
}

fn game(objects: Vec<Value>) -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "nextId":100,"objects":objects})
}

fn perform(state: &Value, actions: Vec<Value>) -> Value {
    let input = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let out: Value = ruling::response(&result.stdout);
    let failure = matches!(out["status"].as_str(), Some("illegal" | "invalidState"));
    assert_eq!(result.status.code(), Some(i32::from(failure)), "{out}");
    out
}

fn cast(proposal: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":proposal}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn zone(state: &Value, card: u64) -> &Value {
    &state["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|object| object["card"] == card)
        .unwrap()["zone"]
}

#[test]
fn cast_locks_selected_costs_and_spends_mana_from_activated_land() {
    let ability = json!({"alternatives":[{"generic":1}],"additional":[{"discard":1}],
        "mandatory":[{"life":2}],"increase":2,"reduction":3,"minimum":1});
    let state = game(vec![
        object(1, "hand", json!({"types":["artifact"],"spell":ability})),
        object(2, "battlefield", json!({"types":["land"],"manaLane":3})),
        object(3, "hand", json!({"types":["land"]})),
    ]);
    let p = json!({"alternative":0,"additional":[0],"manaSources":[2],
        "payment":[0,0,0,1,0,0],"discard":[3]});

    let out = perform(&state, vec![cast(p), pass(0), pass(1)]);

    assert_eq!(out["status"], "applied", "{out}");
    let state = &out["state"];
    assert_eq!(zone(state, 1), "battlefield");
    assert_eq!(zone(state, 3), "graveyard");
    assert_eq!(state["players"][0]["mana"], json!([0, 0, 0, 0, 0, 0]));
    assert_eq!(state["players"][0]["life"], 18);
}

#[test]
fn casting_illegal_proposals_restore_identity_and_all_costs() {
    let spell = json!({"cost":{},"alternatives":[{"generic":2}],"additional":[{}],
        "minTargets":2,"maxTargets":2,"targetKind":"player","divide":2,"modes":[[]]});
    let state = game(vec![
        object(1, "hand", json!({"types":["instant"],"spell":spell})),
        object(2, "battlefield", json!({"types":["land"],"manaLane":0})),
    ]);
    let valid = json!({"mode":0,"targets":[{"player":0},{"player":1}],"distribution":[1,1]});
    for (key, bad) in [
        ("mode", json!(1)),
        ("targets", json!([{"player":0},{"player":0}])),
        ("distribution", json!([0, 2])),
        ("additional", json!([0, 0])),
        ("x", json!(1)),
        ("alternative", json!(0)),
    ] {
        let mut proposal = valid.clone();
        proposal[key] = bad;
        if key == "alternative" {
            proposal["manaSources"] = json!([2]);
            proposal["payment"] = json!([2, 0, 0, 0, 0, 0]);
        }

        let out = perform(&state, vec![cast(proposal)]);

        assert_eq!(out["status"], "illegal", "{key}: {out}");
        assert_eq!(out["state"]["nextId"], state["nextId"]);
        assert_eq!(zone(&out["state"], 1), "hand");
        assert_eq!(out["state"]["objects"][1]["status"]["tapped"], false);
    }
}

#[test]
fn sacrifice_cost_preserves_ability_while_invalidating_earlier_spells_only_target() {
    let spell = json!({"cost":{},"targetKind":"permanent","minTargets":1,"maxTargets":1,
        "effects":[{"type":"change","kind":"gainLife","subject":"controller","amount":10}]});
    let ability = json!({"cost":{"sacrifice":true},"effects":[
        {"type":"change","kind":"gainLife","subject":"controller","amount":1}]});
    let state = game(vec![
        object(1, "hand", json!({"types":["instant"],"spell":spell})),
        object(
            2,
            "battlefield",
            json!({"types":["artifact"],"abilities":[ability]}),
        ),
    ]);
    let activate = json!({"actor":0,"action":{"type":"activate","source":2,
        "ability":0,"proposal":{}}});
    let actions = vec![
        cast(json!({"targets":[{"object":2}]})),
        activate,
        pass(0),
        pass(1),
        pass(0),
        pass(1),
    ];

    let out = perform(&state, actions);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["state"]["players"][0]["life"], 21);
    assert_eq!(zone(&out["state"], 1), "graveyard");
    assert_eq!(zone(&out["state"], 2), "graveyard");
}

#[test]
fn commander_tax_and_x_are_added_before_payment() {
    let mut commander = object(
        1,
        "command",
        json!({"types":["artifact"],"spell":{"cost":{},"variable":true}}),
    );
    commander["commander"] = json!(true);
    let mut state = game(vec![commander]);
    state["variant"] = json!("commander");
    state["players"][0]["commanderCasts"] = json!({"1":2});
    state["players"][0]["mana"] = json!([6, 0, 0, 0, 0, 0]);

    let out = perform(&state, vec![cast(json!({"x":2,"payment":[6,0,0,0,0,0]}))]);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["state"]["players"][0]["commanderCasts"]["1"], 3);
    assert_eq!(zone(&out["state"], 1), "stack");
}

#[test]
fn illegal_cast_can_keep_only_a_mana_ability_that_was_activated() {
    let state = game(vec![
        object(
            1,
            "hand",
            json!({"types":["instant"],"spell":{"cost":{"generic":2}}}),
        ),
        object(2, "battlefield", json!({"types":["land"],"manaLane":4})),
    ]);
    let mut command = cast(json!({"manaSources":[2],"payment":[0,0,0,0,2,0]}));
    command["keepMana"] = json!([2]);

    let out = perform(&state, vec![command]);

    assert_eq!(out["status"], "illegal", "{out}");
    assert_eq!(zone(&out["state"], 1), "hand");
    assert_eq!(out["state"]["objects"][1]["status"]["tapped"], true);
    assert_eq!(out["state"]["players"][0]["mana"][4], 1);
}

#[test]
fn missing_cost_is_unpayable_and_noninstant_requires_main_phase() {
    let mut state = game(vec![object(
        1,
        "hand",
        json!({"types":["artifact"],"spell":{"cost":null}}),
    )]);
    let no_cost = perform(&state, vec![cast(json!({}))]);
    state["objects"][0]["front"]["spell"]["cost"] = json!({});
    state["step"] = json!("upkeep");
    let wrong_step = perform(&state, vec![cast(json!({}))]);
    state["objects"][0]["front"]["keywords"] = json!(["flash"]);
    let with_flash = perform(&state, vec![cast(json!({}))]);

    assert_eq!(no_cost["status"], "illegal", "{no_cost}");
    assert_eq!(wrong_step["status"], "illegal", "{wrong_step}");
    assert_eq!(with_flash["status"], "applied", "{with_flash}");
}
