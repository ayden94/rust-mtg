mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, fuel: u64, exit: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let req =
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions,"fuel":fuel});
    serde_json::to_writer(child.stdin.take().unwrap(), &req).unwrap();
    let output = child.wait_with_output().unwrap();
    let response = ruling::response(&output.stdout);
    assert_eq!(output.status.code(), Some(exit), "{response}");
    response
}

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":1,"priority":0,"active":0,"nextId":10,
        "objects":[
            {"id":1,"card":1,"owner":1,"zone":"hand","front":{"name":"Glass","types":["artifact"]}},
            {"id":2,"card":2,"owner":0,"zone":"battlefield","controller":0,
             "front":{"name":"Fox","types":["creature"],"power":1,"toughness":1}},
            {"id":3,"card":3,"owner":1,"zone":"battlefield","controller":1,
             "front":{"name":"Bear","types":["creature"],"power":2,"toughness":2,
                      "triggers":[{"event":"enters","itself":true,"effects":[]}]},
             "status":{"plus":2}},
            {"id":4,"card":4,"owner":1,"zone":"battlefield","controller":1,
             "front":{"name":"Elk","types":["creature"],"power":3,"toughness":3}}],
        "entry":[
            {"id":11,"ownFace":"Bear","effect":{"kind":"counters","counter":"plus","amount":1}},
            {"id":12,"source":2,"permanentType":"creature","effect":{"kind":"tapped"}},
            {"id":13,"ownFace":"Glass","effect":{"kind":"copyCreature","controlled":true}},
            {"id":14,"controller":0,"effect":{"kind":"control","player":1}}]})
}

fn enter(choices: &[usize]) -> Value {
    json!([{"actor":0,"choices":choices,"action":{"type":"move","object":1,"zone":"battlefield",
        "player":0,"bottom":false}}])
}

#[test]
fn control_changes_copy_chooser_and_original_pool_before_entry() {
    let state = game();

    let r = run(&state, enter(&[]), 4096, 0);

    assert_eq!(r["status"], "choiceRequired");
    assert_eq!(r["actor"], 1);
    assert_eq!(r["options"], json!([3, 4]));
    assert_eq!(r["state"]["nextId"], 10);
    assert_eq!(r["events"], json!([]));
}

#[test]
fn copied_face_supplies_new_replacements_and_trigger_without_copying_counters() {
    let state = game();
    let pending = run(&state, enter(&[0]), 4096, 0);
    assert_eq!(pending["rule"], "616.1e");
    assert_eq!(pending["options"], json!([11, 12]));
    assert_eq!(pending["events"], json!([]));

    let r = run(&pending["state"], enter(&[0, 1]), 4096, 0);

    assert_eq!(r["status"], "applied");
    let o = &r["state"]["objects"][0];
    assert_eq!(o["controller"], 1);
    assert_eq!(o["status"]["copy"]["name"], "Bear");
    assert_eq!(o["status"]["plus"], 1);
    assert_eq!(o["status"]["tapped"], true);
    assert_eq!(r["state"]["stack"][0]["source"], 10);
    assert_eq!(r["state"]["stack"][0]["controller"], 1);
    let order: Vec<_> = r["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "entryReplacement")
        .map(|e| e["details"]["replacement"].as_u64().unwrap())
        .collect();
    assert_eq!(order, [14, 13, 12, 11]);
}

#[test]
fn declined_entry_choice_is_not_offered_again() {
    let mut state = game();
    state["entry"] = json!([{"id":7,"optional":true,"effect":{"kind":"tapped"}}]);

    let r = run(&state, enter(&[0]), 4096, 0);

    assert_eq!(r["status"], "applied");
    assert_eq!(r["state"]["objects"][0]["status"]["tapped"], false);
}

#[test]
fn projected_type_from_existing_layer_qualifies_entrant() {
    let mut state = game();
    state["entry"] = json!([{"id":7,"permanentType":"creature","effect":{"kind":"tapped"}}]);
    state["layers"] = json!([{"id":6,"timestamp":5,"source":2,"selector":{"type":"artifact"},
        "changes":[{"addType":"creature"},{"set":{"power":2,"toughness":2}}]}]);

    let r = run(&state, enter(&[]), 4096, 0);

    assert_eq!(r["status"], "applied");
    assert_eq!(r["state"]["objects"][0]["status"]["tapped"], true);
}

#[test]
fn duplicate_entry_ids_and_non_counter_changes_are_invalid_snapshots() {
    for rules in [
        json!([{"id":3,"effect":{"kind":"tapped"}},{"id":3,"effect":{"kind":"tapped"}}]),
        json!([{"id":2,"effect":{"kind":"counters","counter":"damage","amount":1}}]),
    ] {
        let mut state = game();
        state["entry"] = rules;

        let r = run(&state, json!([]), 4096, 1);

        assert_eq!(r["status"], "invalidState");
    }
}

#[test]
fn replacement_fuel_exhaustion_restores_pre_entry_object() {
    let state = game();

    let r = run(&state, enter(&[]), 3, 0);

    assert_eq!(r["status"], "suspended");
    assert_eq!(r["state"]["objects"][0]["zone"], "hand");
    assert_eq!(r["events"], json!([]));
}

#[test]
fn retired_source_cannot_modify_later_entry() {
    let mut state = game();
    state["entry"] = json!([{"id":7,"source":2,"effect":{"kind":"tapped"}}]);
    let mut actions = enter(&[]);
    actions.as_array_mut().unwrap().insert(
        0,
        json!({"actor":0,"action":{"type":"move","object":2,"zone":"exile","player":0,"bottom":false}}),
    );

    let r = run(&state, actions, 4096, 0);

    assert_eq!(r["status"], "applied");
    assert_eq!(r["state"]["objects"][0]["status"]["tapped"], false);
}

#[test]
fn nested_counter_replacement_stops_instead_of_placing_wrong_number() {
    let mut state = game();
    state["entry"] = json!([{"id":7,"effect":{"kind":"counters","counter":"plus","amount":2}}]);
    state["replacements"] = json!([{"id":8,"kind":"plus","rewrite":{"multiply":2}}]);

    let r = run(&state, enter(&[]), 4096, 0);

    assert_eq!(r["status"], "unsupported");
    assert_eq!(r["rule"], "122.6");
    assert_eq!(r["state"]["objects"][0]["zone"], "hand");
    assert_eq!(r["events"], json!([]));
}

#[test]
fn simultaneous_entrants_are_not_offered_as_preexisting_originals() {
    let state = game();
    let action = json!([{"actor":0,"action":{"type":"apply","effects":[{"type":"token",
        "count":2,"subject":{"player":0},"face":{"name":"Glass","types":["artifact"]}}]}}]);

    let r = run(&state, action, 4096, 0);

    assert_eq!(r["status"], "unsupported");
    assert_eq!(r["state"]["nextId"], 10);
    assert_eq!(r["events"], json!([]));
}
