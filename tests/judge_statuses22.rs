mod ruling;
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn state() -> Value {
    let creature = |id, owner| json!({"id":id,"card":id,"owner":owner,"controller":owner,"zone":"battlefield","front":{"types":["creature"],"power":2,"toughness":2}});
    json!({"active":0,"priority":0,"turn":2,"players":[{"life":20},{"life":20}],"nextId":100,"objects":[creature(1,0),creature(2,1)]})
}

fn run(state: &Value, actions: Vec<Value>) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    write!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions})
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    let report = ruling::response(&output.stdout);
    assert!(output.status.success(), "{report}");
    report
}
fn applied(state: &Value, actions: Vec<Value>) -> Value {
    let report = run(state, actions);
    assert_eq!(report["status"], "applied", "{report}");
    report
}
fn status(action: Value) -> Value {
    json!({"type":"status22","instruction":{"subject":{"object":1},"action":action}})
}
fn apply(effects: Vec<Value>) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects}})
}

#[test]
fn monstrous_transition_once_retains_x_after_departure_and_reentry() {
    let mut g = state();
    g["objects"][0]["front"]["triggers"] = json!([{"event":"becameMonstrous","itself":true,"effects":[{"type":"status22","instruction":{"subject":{"object":2},"action":{"monstrosity":"monstrousX"}}}]}]);
    let r = applied(
        &g,
        vec![apply(vec![
            status(json!({"monstrosity":3})),
            status(json!({"monstrosity":9})),
        ])],
    );
    assert_eq!(r["state"]["stack"].as_array().unwrap().len(), 1);
    let move_to = |id, zone| json!({"actor":0,"action":{"type":"move","object":id,"player":0,"zone":zone,"bottom":false}});
    let r = applied(&r["state"], vec![move_to(1, "exile")]);
    let successor = r["state"]["objects"][0]["id"].as_u64().unwrap();
    let r = applied(
        &r["state"],
        vec![
            move_to(successor, "battlefield"),
            json!({"actor":0,"action":{"type":"pass"}}),
            json!({"actor":1,"action":{"type":"pass"}}),
        ],
    );
    let objects = r["state"]["objects"].as_array().unwrap();
    assert!(objects.iter().find(|o| o["card"] == 1).unwrap()["status"]["monstrousCount"].is_null());
    assert_eq!(
        objects.iter().find(|o| o["card"] == 2).unwrap()["status"]["monstrousCount"],
        3
    );
}

#[test]
fn suspicion_triggers_only_on_real_transitions_not_copy_or_expiry() {
    let mut g = state();
    g["objects"][0]["front"]["triggers"] = json!([{"event":"becameSuspected","itself":true,"effects":[]},{"event":"suspicionCleared","itself":true,"effects":[]}]);
    let mut action = apply(vec![
        status(json!("suspect")),
        status(json!("suspect")),
        json!({"type":"copy","subject":{"object":2},"from":{"object":1}}),
        status(json!("clearSuspicion")),
        status(json!("clearSuspicion")),
        status(json!("suspect")),
    ]);
    action["choices"] = json!([0, 0]);
    let r = applied(&g, vec![action]);
    let signals: Vec<_> = r["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "triggered")
        .map(|e| (&e["details"]["source"], &e["details"]["signal"]))
        .collect();
    assert_eq!(
        signals,
        vec![
            (&json!(1), &json!("becameSuspected")),
            (&json!(1), &json!("suspicionCleared")),
            (&json!(1), &json!("becameSuspected"))
        ]
    );
    assert!(r["state"]["objects"][1]["status"]["suspectedLayer"].is_null());
    let r = applied(
        &r["state"],
        vec![
            json!({"actor":0,"action":{"type":"move","object":1,"zone":"exile","player":0,"bottom":false}}),
        ],
    );
    assert!(!r["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "triggered"));
    assert!(!r["state"]["layers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["selector"] == json!({"object":1})));
}

#[test]
fn resolving_and_delayed_abilities_read_x_from_source_at_departure() {
    let mut g = state();
    let transfer = json!({"type":"status22","instruction":{"subject":{"object":2},"action":{"monstrosity":"monstrousX"}}});
    let setup = json!({"type":"schedule","instruction":{"kind":"next","trigger":{"event":"becameSuspected","effects":[transfer]}}});
    g["stack"] = json!([{"source":1,"controller":0,"spell":false,"targets":[],"effects":[setup,status(json!({"monstrosity":4})),{"type":"sacrifice","subject":"source"},transfer]}]);
    let passes = || {
        vec![
            json!({"actor":0,"action":{"type":"pass"}}),
            json!({"actor":1,"action":{"type":"pass"}}),
        ]
    };
    let r = applied(&g, passes());
    assert_eq!(r["state"]["delayed"][0]["lastMonstrousX"], 4);
    assert_eq!(
        r["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == 2)
            .unwrap()["status"]["monstrousCount"],
        4
    );
    let trigger = apply(vec![
        json!({"type":"status22","instruction":{"subject":{"object":2},"action":"suspect"}}),
    ]);
    let r = applied(&r["state"], vec![trigger]);
    assert_eq!(r["state"]["stack"][0]["lastMonstrousX"], 4);
}

#[test]
fn destruction_replacements_offer_only_applicable_alternatives() {
    let mut g = state();
    g["objects"][0]["front"]["triggers"] =
        json!([{"event":"regenerated","itself":true,"effects":[]}]);
    g["objects"][0]["front"]["keywords"] =
        json!(["staticRegeneration", "exileInsteadOfDestruction"]);
    let mut action = apply(vec![
        status(json!("regenerate")),
        json!({"type":"destroy","subject":{"object":1}}),
    ]);
    let pending = run(&g, vec![action.clone()]);
    assert_eq!(pending["options"], json!(["static", "shield", "exile"]));
    assert!(pending["state"]["objects"][0]["status"]["regeneration"].is_null());
    for (pick, remaining) in [(0, 1), (1, 0), (2, 0)] {
        action["choices"] = json!([pick]);
        let r = applied(&g, vec![action.clone()]);
        let source = &r["state"]["objects"][0];
        assert_eq!(
            r["state"]["stack"].as_array().unwrap().len(),
            usize::from(pick != 2)
        );
        assert_eq!(
            source["status"]["regeneration"].as_u64().unwrap_or(0),
            remaining
        );
        assert_eq!(
            source["zone"],
            if pick == 2 { "exile" } else { "battlefield" }
        );
    }
    g["objects"][0]["front"]["keywords"] = json!([
        "staticRegeneration",
        "cantRegenerate",
        "exileInsteadOfDestruction"
    ]);
    action["choices"] = json!([]);
    let r = applied(&g, vec![action]);
    assert_eq!(r["state"]["objects"][0]["zone"], "exile");
    assert_eq!(r["state"]["stack"], json!([]));
}

#[test]
fn simultaneous_lethal_events_choose_in_apnap_and_only_survivors_see_regeneration() {
    let mut g = state();
    g["active"] = json!(1);
    for i in 0..2 {
        g["objects"][i]["front"]["keywords"] =
            json!(["staticRegeneration", "exileInsteadOfDestruction"]);
        g["objects"][i]["front"]["triggers"] = json!([{"event":"regenerated","effects":[]}]);
        g["objects"][i]["status"] = json!({"damage":2,"regeneration":1});
    }
    let mut check = json!({"actor":0,"action":{"type":"check"}});
    assert_eq!(run(&g, vec![check.clone()])["actor"], 1);
    check["choices"] = json!([2]);
    let second = run(&g, vec![check.clone()]);
    assert_eq!(second["actor"], 0);
    assert_eq!(second["events"], json!([]));
    check["choices"] = json!([2, 1]);
    let r = applied(&g, vec![check]);
    let stack = r["state"]["stack"].as_array().unwrap();
    assert_eq!(stack.len(), 1);
    assert_eq!(stack[0]["source"], 1);
    assert_eq!(stack[0]["related"], 1);
    assert!(r["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["card"] == 2 && o["zone"] == "exile"));
}
