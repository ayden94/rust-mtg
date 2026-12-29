mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn game(objects: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "objects":objects,"nextId":100})
}

fn run(state: Value, actions: Value, status: &str) -> Value {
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
    let output = child.wait_with_output().unwrap();
    let out: Value = ruling::response(&output.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(output.status.code(), Some(0));
    out["state"].clone()
}

fn apply(state: Value, effects: Value, choices: Value, status: &str) -> Value {
    let actions =
        json!([{"actor":0,"action":{"type":"apply","effects":effects},"choices":choices}]);
    run(state, actions, status)
}

fn cards(state: &Value, zone: &str) -> Vec<u64> {
    state["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["zone"] == zone)
        .map(|o| o["card"].as_u64().unwrap())
        .collect()
}

#[test]
fn distribution_skips_hexproof_and_noncreatures_without_reallocating() {
    let mut state = game(json!([
        {"id":1,"card":1,"zone":"battlefield","controller":1,"owner":1,
            "front":{"types":["creature"],"toughness":3}},
        {"id":2,"card":2,"zone":"battlefield","controller":1,"owner":1,
            "front":{"types":["artifact"]}}
    ]));
    state["layers"] = json!([{"id":10,"timestamp":5,"selector":{"object":1},
        "source":null,"changes":[{"grant":"hexproof"}]}]);
    state["stack"] = json!([{"source":3,"controller":0,"spell":false,
        "lastKnown":{"keywords":["lifelink"]},"targets":[{"object":1},{"object":2},{"player":1}],
        "distribution":[1,2,3],"effects":[{"type":"distribute","kind":"damage"}]}]);
    let passes = json!([{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]);

    let out = run(state, passes, "applied");

    assert_eq!(out["players"][0]["life"], 23);
    assert_eq!(out["players"][1]["life"], 17);
    assert_eq!(out["objects"][0]["status"]["damage"], 0);
}

#[test]
fn fight_wither_uses_both_original_powers_before_state_actions() {
    let state = game(json!([
        {"id":1,"card":1,"zone":"battlefield","controller":0,"owner":0,
            "front":{"types":["creature"],"power":2,"toughness":3,"keywords":["wither"]}},
        {"id":2,"card":2,"zone":"battlefield","controller":1,"owner":1,
            "front":{"types":["creature"],"power":3,"toughness":3}}
    ]));
    let effects = json!([
        {"type":"fight","first":{"object":1},"second":{"object":2}},
        {"type":"change","subject":{"object":1},"kind":"plus","amount":1}
    ]);

    let out = apply(state, effects, json!([]), "applied");

    assert_eq!(cards(&out, "battlefield"), vec![1, 2]);
    assert_eq!(out["objects"][0]["status"]["damage"], 3);
    assert_eq!(out["objects"][1]["status"]["minus"], 2);
}

#[test]
fn library_choice_replay_preserves_kept_ids_and_moves_selected_cards() {
    let state = game(json!([
        {"id":1,"card":1,"zone":"library","owner":0,"front":{}},
        {"id":2,"card":2,"zone":"library","owner":0,"front":{}},
        {"id":3,"card":3,"zone":"library","owner":0,"front":{}},
        {"id":4,"card":4,"zone":"library","owner":0,"front":{}}
    ]));
    let effects = json!([
        {"type":"mana","subject":"controller","lane":4,"amount":1},
        {"type":"scry","subject":"controller","count":3},
        {"type":"surveil","subject":"controller","count":1}
    ]);

    let checkpoint = apply(state, effects.clone(), json!([]), "choiceRequired");
    let out = apply(
        checkpoint.clone(),
        effects,
        json!([1, 0, 0, 1, 1]),
        "applied",
    );

    assert_eq!(checkpoint["players"][0]["mana"][4], 0);
    assert_eq!(out["players"][0]["mana"][4], 1);
    assert_eq!(cards(&out, "library"), vec![2, 4, 1]);
    assert_eq!(cards(&out, "graveyard"), vec![3]);
    assert_eq!(out["nextId"], 101);
}

#[test]
fn counter_removes_only_spell_frame_even_with_shared_source() {
    let mut state = game(json!([
        {"id":1,"card":1,"zone":"stack","owner":1,"controller":1,"front":{"types":["instant"]}}
    ]));
    state["stack"] = json!([
        {"source":1,"spell":false,"controller":1,"effects":[],"targets":[]},
        {"source":1,"spell":true,"controller":1,"effects":[],"targets":[]}
    ]);
    let effects = json!([{"type":"counter","subject":{"object":1}}]);

    let out = apply(state, effects, json!([]), "applied");

    assert_eq!(cards(&out, "graveyard"), vec![1]);
    assert_eq!(out["stack"].as_array().unwrap().len(), 1);
    assert_eq!(out["stack"][0]["spell"], false);
}

#[test]
fn copy_snapshots_transformed_face_not_counters_or_later_transform() {
    let state = game(json!([
        {"id":1,"card":1,"zone":"battlefield","controller":0,"owner":0,
            "front":{"types":["artifact"]},"status":{"plus":2},
            "back":{"types":["creature"],"power":2,"toughness":4,"keywords":["indestructible"]}},
        {"id":2,"card":2,"zone":"battlefield","controller":0,"owner":0,
            "front":{"types":["artifact"]}}
    ]));
    let effects = json!([
        {"type":"transform","subject":{"object":1}},
        {"type":"copy","subject":{"object":2},"from":{"object":1}},
        {"type":"transform","subject":{"object":1}},
        {"type":"destroy","subject":{"object":2}}
    ]);

    let out = apply(state, effects, json!([]), "applied");

    assert_eq!(cards(&out, "battlefield"), vec![1, 2]);
    assert_eq!(out["layers"][0]["changes"][0]["copy"]["power"], 2);
    assert_eq!(out["objects"][0]["status"]["transformed"], false);
}
