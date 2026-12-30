mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn judge(state: &Value, actions: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(
        child.stdin.take().unwrap(),
        &json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    let reply = ruling::response(&output.stdout);
    assert_eq!(reply["status"], status, "{reply}");
    assert_eq!(output.status.success(), status != "illegal");
    reply
}

fn game(objects: Value) -> Value {
    json!({"players":[{"life":20,"mana":[2,0,0,0,0,0]},{"life":20}],
        "active":0,"priority":0,"turn":2,"nextId":10,"objects":objects})
}

#[test]
fn discover_and_airbend_reject_second_alternative_and_restore_identity() {
    let mut state = game(json!([
        {"id":1,"card":1,"zone":"library","owner":0,
         "front":{"types":["creature"],"mutate":{},"toughness":3}},
        {"id":2,"card":2,"zone":"battlefield","owner":0,"controller":0,
         "front":{"types":["creature"],"toughness":2}}
    ]));
    let proposal = json!({"mutate":true,"targets":[{"object":2}]});
    let discover = json!({"actor":0,"choices":[1],"action":{"type":"apply","effects":[
        {"type":"hidden22","instruction":{"kind":"discover","subject":"controller",
        "limit":1,"proposal":proposal}}]}});
    let denied = judge(&state, json!([discover]), "illegal");

    assert_eq!(denied["rule"], "118.9a");
    assert_eq!(
        denied["state"],
        judge(&state, json!([]), "applied")["state"]
    );
    assert_eq!(denied["events"], json!([]));

    state["objects"][0]["zone"] = json!("exile");
    state["objects"][0]["status"] = json!({"airbent":true});
    let cast = |p: Value| json!({"actor":0,"action":{"type":"cast","card":1,"proposal":p}});
    let mut both = proposal;
    both["airbend"] = json!(true);
    let denied = judge(&state, json!([cast(both)]), "illegal");
    assert_eq!(denied["rule"], "118.9a");
    assert_eq!(
        denied["state"],
        judge(&state, json!([]), "applied")["state"]
    );
    assert_eq!(denied["events"], json!([]));

    let paid = cast(json!({"airbend":true,"payment":[2,0,0,0,0,0]}));
    let out = judge(&state, json!([paid]), "applied");
    assert_eq!(out["state"]["players"][0]["mana"][0], 0);
    assert_eq!(out["state"]["stack"][0]["source"], 10);
}

#[test]
fn behold_hand_reveal_triggers_targeted_ward_without_inheriting_disclosure() {
    let state = game(json!([
        {"id":1,"card":1,"zone":"hand","owner":0,"front":{"types":["instant"],
            "spell":{"cost":{"special":[{"type":"resource22","instruction":{
                "kind":"behold","quality":{"type":"artifact"},"link":1}}]}}}},
        {"id":2,"card":2,"zone":"hand","owner":0,"front":{"types":["artifact"]}},
        {"id":3,"card":3,"zone":"battlefield","owner":0,"controller":0,
            "front":{"types":["land"],"triggers":[{"event":"revealed","target":"creature","effects":[]}]}},
        {"id":4,"card":4,"zone":"battlefield","owner":1,"controller":1,
            "front":{"types":["land"]},"status":{"faceDown":true,"concealed":"cloak"}}
    ]));
    let cast = json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{}}});

    let out = judge(&state, json!([cast]), "applied");

    let stack = out["state"]["stack"].as_array().unwrap();
    assert_eq!(stack.len(), 3);
    assert_eq!(stack[0]["source"], 4);
    assert!(stack[0].get("revealed").is_none());
    assert!(stack[0].get("resources").is_none());
    assert_eq!(stack[1]["targets"], json!([{"object":4}]));
    assert_eq!(stack[1]["revealed"], json!([2]));
    assert_eq!(stack[2]["resources"][0]["revealed"], 2);
}

#[test]
fn manifest_dread_shows_only_looked_at_cards_and_rolls_back_pending_choice() {
    let state = game(json!([
        {"id":1,"card":1,"zone":"library","owner":1,"front":{"name":"First"}},
        {"id":2,"card":2,"zone":"library","owner":1,"front":{"name":"Second"}},
        {"id":3,"card":3,"zone":"library","owner":1,"front":{"name":"Third"}}
    ]));
    let action = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"hidden22","instruction":{"kind":"manifestDread","subject":{"player":1}}}
    ]}});

    let prompt = judge(&state, json!([action]), "choiceRequired");

    assert_eq!(prompt["actor"], 1);
    assert_eq!(prompt["shown"].as_array().unwrap().len(), 2);
    assert_eq!(prompt["shown"][0]["front"]["name"], "First");
    assert_eq!(prompt["shown"][1]["front"]["name"], "Second");
    assert_eq!(prompt["events"], json!([]));
    assert_eq!(
        prompt["state"],
        judge(&state, json!([]), "applied")["state"]
    );
}

#[test]
fn discover_checks_combined_split_value_before_casting_only_right_half() {
    let state = game(json!([{"id":1,"card":1,"zone":"library","owner":0,
        "front":{"name":"Left","types":["sorcery"],"manaValue":2},
        "split":{"name":"Right","types":["instant"],"manaValue":1}}]));
    let action = |limit: u8, choices: Value| {
        json!({"actor":0,"choices":choices,"action":{"type":"apply","effects":[
            {"type":"hidden22","instruction":{"kind":"discover","limit":limit,
            "subject":"controller","proposal":{"half":"right"}}}
        ]}})
    };

    let miss = judge(&state, json!([action(2, json!([]))]), "applied");
    let hit = judge(&state, json!([action(3, json!([1]))]), "applied");

    assert_eq!(miss["state"]["stack"], json!([]));
    assert_eq!(miss["state"]["objects"][0]["zone"], "library");
    assert_eq!(hit["state"]["stack"][0]["lastKnown"]["name"], "Right");
    assert_eq!(hit["state"]["stack"][0]["lastKnown"]["manaValue"], 1);
}

#[test]
fn paid_morph_reveal_does_not_disclose_through_unrelated_stack_frame() {
    let mut state = game(json!([
        {"id":1,"card":1,"zone":"battlefield","owner":0,"controller":0,
         "front":{"types":["creature"],"toughness":3,"morph":{"special":[{"type":"revealHand"}]}},
         "status":{"faceDown":true,"concealed":"manifest"}},
        {"id":2,"card":2,"zone":"hand","owner":0,"front":{"types":["land"]}}
    ]));
    state["stack"] = json!([{"source":0,"controller":1,"spell":false,"targets":[],"effects":[]}]);
    let action = json!({"actor":0,"action":{"type":"face","instruction":{
        "kind":"turnUpPaid","object":1,"payment":[0,0,0,0,0,0],"specialObjects":[2]}}});

    let out = judge(&state, json!([action]), "applied");

    assert_eq!(out["state"]["objects"][0]["status"]["faceDown"], false);
    assert!(out["state"]["objects"][0]["status"]
        .get("concealed")
        .is_none());
    assert!(out["state"]["stack"][0].get("revealed").is_none());
}

#[test]
fn modal_permanent_converts_without_changing_identity_or_turning_face_up() {
    let state = game(
        json!([{"id":1,"card":1,"zone":"battlefield","owner":0,"controller":0,
        "modal":true,"front":{"types":["land"]},"back":{"types":["artifact"],
        "triggers":[{"event":"turnedFaceUp","effects":[]},{"event":"changesFace","effects":[]}]}}]),
    );
    let action = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"identity22","instruction":{"kind":"convert","subject":{"object":1}}}
    ]}});

    let out = judge(&state, json!([action]), "applied");

    assert_eq!(out["state"]["objects"][0]["id"], 1);
    assert_eq!(out["state"]["objects"][0]["status"]["transformed"], true);
    assert_eq!(out["state"]["stack"].as_array().unwrap().len(), 1);
    assert!(out["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "triggered" && e["details"]["signal"] == "changesFace"));
}
