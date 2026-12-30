mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "nextId":100,"objects":[
        {"id":1,"card":1,"zone":"battlefield","owner":0,"controller":0,
            "front":{"types":["creature"],"power":2,"toughness":2}},
        {"id":2,"card":2,"zone":"battlefield","owner":1,"controller":1,
            "front":{"types":["creature"],"power":2,"toughness":2}}]})
}

fn run(state: &Value, actions: Value, status: &str) -> Value {
    let request = json!({"operation":"adjudicate","version":8,"state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let report = ruling::response(&output.stdout);
    assert!(output.status.success(), "{report}");
    assert_eq!(report["status"], status, "{report}");
    report
}

fn events<'a>(report: &'a Value, name: &str) -> Vec<&'a Value> {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == name)
        .map(|e| &e["details"])
        .collect()
}

fn signals(report: &Value) -> Vec<(u64, &str)> {
    events(report, "triggered")
        .into_iter()
        .map(|e| (e["source"].as_u64().unwrap(), e["signal"].as_str().unwrap()))
        .collect()
}

#[test]
fn simultaneous_fight_only_survivors_observe_regeneration_and_its_tap() {
    let mut state = game();
    for i in 0..2 {
        state["objects"][i]["front"]["triggers"] =
            json!([{"event":"becomesTapped","effects":[]},{"event":"regenerated","effects":[]}]);
    }
    state["objects"][0]["status"] = json!({"regeneration":1});
    state["objects"][1]["front"]["keywords"] = json!(["exileInsteadOfDestruction"]);
    let actions = json!([{"actor":0,"choices":[0],"action":{"type":"apply","effects":[
        {"type":"fight","first":{"object":1},"second":{"object":2}}
    ]}}]);

    let out = run(&state, actions, "applied");

    assert_eq!(signals(&out), [(1, "becomesTapped"), (1, "regenerated")]);
    assert_eq!(events(&out, "regenerated").len(), 1);
    assert_eq!(out["state"]["objects"][0]["zone"], "exile");
    let survivor = &out["state"]["objects"][1]["status"];
    assert_eq!(survivor["tapped"], true);
    assert_eq!(survivor["damage"], 0);
    assert!(survivor["regeneration"].is_null());
}

#[test]
fn repeated_destruction_spends_only_chosen_shield_and_taps_once() {
    let mut state = game();
    state["objects"][0]["front"]["triggers"] =
        json!([{"event":"becomesTapped","effects":[]},{"event":"regenerated","effects":[]}]);
    state["objects"][0]["front"]["keywords"] =
        json!(["staticRegeneration", "exileInsteadOfDestruction"]);
    state["objects"][0]["status"] = json!({"regeneration":1});
    let destroy = json!({"type":"destroy","subject":{"object":1}});
    let actions = |choices: &[usize]| json!([{"actor":0,"choices":choices,"action":{"type":"apply","effects":[destroy,destroy]}}]);

    let pending = run(&state, actions(&[1]), "choiceRequired");
    let out = run(&state, actions(&[1, 0, 0, 0]), "applied");

    assert_eq!(pending["options"], json!(["static", "exile"]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(pending["state"]["objects"][0]["status"]["regeneration"], 1);
    assert_eq!(pending["state"]["objects"][0]["status"]["tapped"], false);
    assert_eq!(events(&out, "regenerated").len(), 2);
    assert_eq!(
        signals(&out),
        [(1, "becomesTapped"), (1, "regenerated"), (1, "regenerated")]
    );
}

#[test]
fn departing_detach_observer_uses_last_monstrous_x_for_doubled_endure() {
    let mut state = game();
    state["players"][0]["doubleTokensOfType"] = json!("creature");
    state["objects"][0]["front"]["triggers"] = json!([{"event":"becomesUnattached",
        "effects":[{"type":"status22","instruction":{"subject":"source",
            "action":{"endure":"monstrousX"}}}]}]);
    state["objects"].as_array_mut().unwrap().push(json!({
        "id":3,"card":3,"zone":"battlefield","owner":1,"controller":1,
        "status":{"attachedTo":2},"front":{"types":["artifact"],"subtypes":["Equipment"]}}));
    let actions = json!([{"actor":0,"action":{"type":"apply","effects":[
        {"type":"status22","instruction":{"subject":{"object":1},"action":{"monstrosity":3}}},
        {"type":"change","subject":{"object":1},"kind":"damage","amount":5},
        {"type":"change","subject":{"object":2},"kind":"damage","amount":2}
    ]}}]);
    let passes = json!([{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]);

    let departed = run(&state, actions, "applied");
    let out = run(&departed["state"], passes, "applied");

    assert_eq!(signals(&departed), [(1, "becomesUnattached")]);
    let frame = &departed["state"]["stack"][0];
    assert_eq!(frame["related"], 2);
    assert_eq!(frame["lastMonstrousX"], 3);
    assert_eq!(events(&out, "creationReplacement").len(), 1);
    assert_eq!(events(&out, "tokenCreated").len(), 2);
    for i in 0..2 {
        let spirit = &out["state"]["objects"][i];
        assert_eq!(spirit["controller"], 0);
        assert_eq!(spirit["front"]["subtypes"], json!(["Spirit"]));
        assert_eq!(spirit["front"]["power"], 3);
        assert_eq!(spirit["front"]["toughness"], 3);
    }
}
