mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn item(id: u64, seat: u8, front: Value) -> Value {
    json!({"id":id,"card":id,"owner":seat,"controller":seat,"zone":"battlefield","front":front})
}

fn board(objects: Vec<Value>) -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
           "nextId":20,"objects":objects})
}

fn run(state: &Value, actions: Vec<Value>) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let value = ruling::response(&output.stdout);
    let rejected = matches!(
        value["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    );
    assert_eq!(output.status.success(), !rejected, "{value}");
    value
}

fn pass(seat: u8) -> Value {
    json!({"actor":seat,"action":{"type":"pass"}})
}

fn apply(effect: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[effect]}})
}

fn creature(id: u64, seat: u8) -> Value {
    item(
        id,
        seat,
        json!({"types":["creature"],"power":2,"toughness":2}),
    )
}

fn object(game: &Value, card: u64) -> &Value {
    game["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == card)
        .unwrap()
}

#[test]
fn equipment_can_move_but_self_or_protected_host_keeps_old_attachment() {
    let equipment = item(1, 0, json!({"types":["artifact"],"subtypes":["Equipment"]}));
    let mut protected = creature(3, 1);
    protected["front"]["protection"] = json!([{"type":"artifact"}]);
    let state = board(vec![equipment, creature(2, 0), protected, creature(4, 1)]);
    let attach = |id| apply(json!({"type":"attach","item":{"object":1},"host":{"object":id}}));

    let out = run(&state, vec![attach(2), attach(3), attach(1), attach(2)]);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(object(&out["state"], 1)["status"]["attachedTo"], 2);
    assert_eq!(
        out["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["event"] == "attached")
            .count(),
        1
    );
    let moved = run(&out["state"], vec![attach(4)]);
    assert_eq!(object(&moved["state"], 1)["status"]["attachedTo"], 4);
}

#[test]
fn equip_rechecks_control_on_resolution_but_not_while_attached() {
    let sword = item(
        1,
        0,
        json!({"types":["artifact"],"subtypes":["Equipment"],
        "abilities":[{"cost":{},"minTargets":1,"maxTargets":1,"targetKind":"creature",
            "effects":[{"type":"equip","quality":{"subtype":"Knight"}}]}]}),
    );
    let mut knight = creature(2, 0);
    knight["front"]["subtypes"] = json!(["Knight"]);
    let state = board(vec![sword, knight, creature(3, 0)]);
    let equip = |id| {
        json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,
        "proposal":{"targets":[{"object":id}]}}})
    };
    let steal = apply(json!({"type":"modify","subject":{"object":2},"change":{"control":1}}));
    let mut upkeep = state.clone();
    upkeep["step"] = json!("upkeep");

    let mistimed = run(&upkeep, vec![equip(2)]);
    let wrong = run(&state, vec![equip(3)]);
    let changed = run(&state, vec![equip(2), steal.clone(), pass(0), pass(1)]);
    let retained = run(&state, vec![equip(2), pass(0), pass(1), steal]);

    assert_eq!(mistimed["status"], "illegal");
    assert_eq!(wrong["status"], "illegal");
    assert_eq!(changed["status"], "applied", "{changed}");
    assert_eq!(
        object(&changed["state"], 1)["status"]["attachedTo"],
        Value::Null
    );
    assert_eq!(object(&retained["state"], 1)["status"]["attachedTo"], 2);
    let field = retained["evaluated"].as_array().unwrap();
    assert_eq!(
        field.iter().find(|o| o["card"] == 1).unwrap()["controller"],
        0
    );
    assert_eq!(
        field.iter().find(|o| o["card"] == 2).unwrap()["controller"],
        1
    );
}

#[test]
fn equipment_falls_off_when_its_host_is_no_longer_a_creature() {
    let mut equipment = item(1, 0, json!({"types":["artifact"],"subtypes":["Equipment"]}));
    equipment["status"] = json!({"attachedTo":2});
    let state = board(vec![equipment, item(2, 0, json!({"types":["land"]}))]);

    let out = run(&state, vec![json!({"actor":0,"action":{"type":"check"}})]);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(
        object(&out["state"], 1)["status"]["attachedTo"],
        Value::Null
    );
    assert_eq!(out["events"][0]["rules"][0], "704.5n");
}

#[test]
fn an_aura_spell_attaches_on_resolution_and_dies_when_its_host_leaves() {
    let aura = json!({"id":1,"card":1,"zone":"hand","owner":0,"front":{
        "types":["enchantment"],"subtypes":["Aura"],"enchant":"creature",
        "spell":{"cost":{},"targetKind":"creature","minTargets":1,"maxTargets":1}
    }});
    let state = board(vec![aura, creature(2, 1)]);
    let cast =
        json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{"targets":[{"object":2}]}}});
    let out = run(&state, vec![cast, pass(0), pass(1)]);
    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(object(&out["state"], 1)["status"]["attachedTo"], 2);

    let leave = run(
        &out["state"],
        vec![apply(json!({"type":"destroy","subject":{"object":2}}))],
    );

    assert_eq!(leave["status"], "applied", "{leave}");
    assert_eq!(object(&leave["state"], 1)["zone"], "graveyard");
    assert_eq!(object(&leave["state"], 2)["zone"], "graveyard");
}

#[test]
fn protection_stops_targeting_and_prevents_nontargeted_damage() {
    let mut source = creature(1, 0);
    source["front"]["colors"] = json!([3]);
    let effect = json!({"type":"change","subject":{"object":2},"kind":"damage","amount":4});
    source["front"]["abilities"] = json!([
        {"cost":{},"targetKind":"creature","minTargets":1,"maxTargets":1,"effects":[effect]},
        {"cost":{},"effects":[effect]}
    ]);
    let mut host = creature(2, 1);
    host["front"]["protection"] = json!([{"color":3}]);
    let state = board(vec![source, host]);
    let activate = |i, targets: Value| json!({"actor":0,"action":{"type":"activate","source":1,"ability":i,"proposal":{"targets":targets}}});

    let denied = run(&state, vec![activate(0, json!([{"object":2}]))]);
    let out = run(&state, vec![activate(1, json!([])), pass(0), pass(1)]);

    assert_eq!(denied["status"], "illegal");
    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(object(&out["state"], 2)["zone"], "battlefield");
    assert_eq!(object(&out["state"], 2)["status"]["damage"], 0);
}

#[test]
fn two_pending_activations_of_the_same_source_transform_only_once() {
    let mut source = creature(1, 0);
    source["front"]["abilities"] =
        json!([{"cost":{},"effects":[{"type":"transform","subject":"source"}]}]);
    source["back"] = json!({"types":["creature"],"power":5,"toughness":4});
    let action =
        json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}});

    let out = run(
        &board(vec![source]),
        vec![action.clone(), action, pass(0), pass(1), pass(0), pass(1)],
    );

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(object(&out["state"], 1)["status"]["transformed"], true);
    assert_eq!(object(&out["state"], 1)["status"]["transforms"], 1);
    assert_eq!(out["evaluated"][0]["front"]["power"], 5);
    assert!(out["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "transformAlreadyPerformed"));
}
