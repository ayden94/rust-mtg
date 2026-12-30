mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn cli(request: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let out = ruling::response(&result.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(
        result.status.success(),
        !matches!(status, "illegal" | "invalidState" | "invalidRequest")
    );
    out
}

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,
    "nextId":100,"objects":[
        {"id":1,"card":11,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":4}},
        {"id":2,"card":12,"owner":1,"controller":1,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":4}}
    ]})
}

fn apply(state: &Value, effects: Value, choices: &[usize], status: &str) -> Value {
    cli(
        json!({"version":8,"operation":"adjudicate","state":state,"actions":[
            {"actor":0,"choices":choices,"action":{"type":"apply","effects":effects}}
        ]}),
        status,
    )
}

fn view(state: &Value, viewer: u8) -> Value {
    cli(
        json!({"version":8,"operation":"view","state":state,"viewer":viewer}),
        "applied",
    )
}

fn pay() -> Value {
    json!({"type":"perform","instruction":{"kind":"payBlight","subject":"controller",
        "count":2,"effects":[{"type":"tap","subject":"blightedCreature"}]}})
}

fn mandatory() -> Value {
    json!({"type":"perform","instruction":{"kind":"blight","subject":"controller","count":1}})
}

fn events(report: &Value) -> Vec<&str> {
    report["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event"].as_str().unwrap())
        .collect()
}

#[test]
fn optional_blight_offers_only_eligible_layer_controllers_and_replays() {
    let mut state = game();
    state["objects"][0]["status"] = json!({"cantReceiveMinus":true});
    state["layers"] = json!([{"id":7,"timestamp":1,"source":null,"selector":{"object":2},
        "changes":[{"control":0}]}]);

    let pending = apply(&state, json!([pay()]), &[], "choiceRequired");
    let paid = apply(&state, json!([pay()]), &[1], "applied");
    let declined = apply(&state, json!([pay()]), &[0], "applied");
    let invalid = apply(&state, json!([pay()]), &[2], "illegal");

    assert_eq!(pending["rule"], "701.68b");
    assert_eq!(pending["options"], json!([null, 2]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(paid["evaluated"][1]["status"]["minus"], 2);
    assert_eq!(paid["evaluated"][1]["status"]["tapped"], true);
    assert_eq!(declined["evaluated"][1]["status"]["tapped"], false);
    assert!(!events(&declined).contains(&"blight"));
    assert_eq!(invalid["committed"], 0);
}

#[test]
fn impossible_payment_is_skipped_but_mandatory_blight_still_triggers() {
    for types in [json!(["creature"]), json!(["artifact"])] {
        let mut state = game();
        state["objects"][0]["front"]["types"] = types.clone();
        state["objects"][0]["status"] = json!({"cantReceiveMinus":true});
        state["objects"][0]["front"]["triggers"] =
            json!([{"event":"blights","controlled":true,"effects":[]}]);

        let skipped = apply(&state, json!([pay()]), &[], "applied");
        let forced = apply(&state, json!([mandatory()]), &[], "applied");

        assert_eq!(skipped["state"]["stack"], json!([]));
        assert_eq!(skipped["evaluated"][0]["status"]["tapped"], false);
        assert_eq!(forced["evaluated"][0]["status"]["minus"], 0);
        assert_eq!(forced["state"]["stack"].as_array().unwrap().len(), 1);
        assert_eq!(
            forced["state"]["stack"][0]["related"],
            if types[0] == "creature" {
                json!(1)
            } else {
                Value::Null
            }
        );
    }
}

#[test]
fn replaced_payment_keeps_chosen_creature_and_triggers_after_replacement() {
    for rewrite in [json!("prevent"), json!({"redirect":{"object":2}})] {
        let mut state = game();
        state["objects"][0]["front"]["triggers"] = json!([{"event":"blights","controlled":true,"effects":[{"type":"untap","subject":"related"}]}]);
        state["objects"][1]["front"]["triggers"] =
            json!([{"event":"blights","controlled":true,"effects":[]}]);
        state["replacements"] = json!([{"id":13,"kind":"minus","rewrite":rewrite,"once":true}]);

        let out = apply(&state, json!([pay()]), &[1], "applied");

        let names = events(&out);
        let index = |name| names.iter().position(|e| *e == name).unwrap();
        assert!(index("replacement") < index("blight"));
        assert!(index("blight") < index("triggered"));
        assert_eq!(out["state"]["stack"].as_array().unwrap().len(), 1);
        assert_eq!(out["state"]["stack"][0]["related"], 1);
        assert_eq!(out["evaluated"][0]["status"]["tapped"], true);
        assert_eq!(out["evaluated"][0]["status"]["minus"], 0);
        assert_eq!(
            out["evaluated"][1]["status"]["minus"],
            if rewrite == "prevent" { 0 } else { 2 }
        );
    }
}

#[test]
fn mandatory_blight_reference_expires_on_blink_decline_and_new_resolution() {
    let tap = json!({"type":"tap","subject":"blightedCreature"});
    let blink = json!({"type":"blink","subject":"blightedCreature"});

    let first = apply(&game(), json!([mandatory(), tap]), &[], "applied");
    let moved = apply(&game(), json!([mandatory(), blink, tap]), &[], "applied");
    let declined = apply(&game(), json!([mandatory(), pay(), tap]), &[0], "applied");
    let fresh = apply(&game(), json!([tap]), &[], "applied");

    assert_eq!(first["evaluated"][0]["status"]["tapped"], true);
    assert!(moved["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["card"] == 11 && o["id"] != 1 && o["status"]["tapped"] == false));
    assert_eq!(declined["evaluated"][0]["status"]["tapped"], false);
    assert_eq!(fresh["evaluated"][0]["status"]["tapped"], false);
}

fn learn() -> Value {
    json!({"type":"action","instruction":{"kind":"learn","subject":"controller"}})
}

fn collection() -> Value {
    let mut state = game();
    state["outsideCards"] = json!([
        {"owner":1,"card":30,"front":{"name":"Private","types":["sorcery"],"subtypes":["Lesson"]}},
        {"owner":0,"card":31,"front":{"name":"Lesson","types":["sorcery"]}},
        {"owner":0,"card":32,"front":{"name":"False","types":["land"],"subtypes":["Lesson"]}},
        {"owner":0,"card":33,"front":{"name":"Alpha","types":["instant"],"subtypes":["Lesson"]}},
        {"owner":0,"card":34,"front":{"name":"Beta","types":["sorcery"],"subtypes":["Lesson"]}}
    ]);
    state
}

#[test]
fn learn_replays_only_owned_lessons_reveals_then_moves_without_drawing() {
    let state = collection();
    let pending = apply(&state, json!([learn()]), &[1], "choiceRequired");
    let out = apply(&state, json!([learn()]), &[1, 1], "applied");

    assert_eq!(pending["actor"], 0);
    assert_eq!(pending["options"], json!([33, 34]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(
        pending["state"]["outsideCards"].as_array().unwrap().len(),
        5
    );
    assert_eq!(out["state"]["outsideCards"].as_array().unwrap().len(), 4);
    let card = &out["state"]["objects"][0];
    assert_eq!(card["card"], 34);
    assert_eq!(card["id"], 100);
    assert_eq!(card["owner"], 0);
    assert_eq!(card["zone"], "hand");
    assert_eq!(out["state"]["players"][0]["draws"], 0);
    assert!(events(&out)
        .windows(2)
        .any(|w| w == ["reveal", "lessonToHand"]));
    assert!(!view(&state, 1).to_string().contains("Alpha"));
    assert!(!view(&out["state"], 0).to_string().contains("Private"));
    assert!(!view(&out["state"], 1).to_string().contains("Beta"));
    assert!(view(&out["state"], 0).to_string().contains("Beta"));
}

#[test]
fn learn_distinguishes_absent_empty_and_prohibited_collections() {
    let mut empty = game();
    empty["outsideCards"] = json!([]);
    let mut commander = collection();
    commander["variant"] = json!("commander");

    let absent = apply(&game(), json!([learn()]), &[1], "unsupported");
    let none = apply(&empty, json!([learn()]), &[], "applied");
    let prohibited = apply(&commander, json!([learn()]), &[], "applied");

    assert_eq!(absent["reason"], "outsideGameLesson");
    assert_eq!(none["state"]["outsideCards"], json!([]));
    assert!(!events(&prohibited).contains(&"reveal"));
}

#[test]
fn outside_physical_collisions_invalid_owners_and_forged_choices_roll_back() {
    for (key, bad) in [("card", 11), ("card", 33), ("card", 0), ("owner", 2)] {
        let mut state = collection();
        state["outsideCards"][4][key] = json!(bad);

        let out = apply(&state, json!([learn()]), &[1], "invalidState");

        assert!(out.get("state").is_none());
        assert_eq!(
            out["reason"],
            if key == "owner" {
                "seat"
            } else {
                "outsideCardIdentity"
            }
        );
    }
    let forged = apply(&collection(), json!([learn()]), &[1, 2], "illegal");
    assert_eq!(forged["committed"], 0);
    assert_eq!(forged["events"], json!([]));
    assert_eq!(forged["state"]["nextId"], 100);
}

#[test]
fn outside_ids_are_reserved_for_tokens_and_reveal_triggers_see_the_lesson() {
    let mut state = collection();
    state["outsideCards"][4]["card"] = json!(100);
    state["objects"][0]["front"]["triggers"] =
        json!([{"event":"revealed","controlled":true,"effects":[]}]);
    let token =
        json!({"type":"token","subject":"controller","face":{"types":["artifact"]},"count":1});

    let out = apply(&state, json!([token, learn()]), &[1, 1], "applied");

    assert_eq!(out["state"]["objects"][1]["card"], 101);
    assert_eq!(out["state"]["objects"][0]["card"], 100);
    assert_eq!(out["state"]["stack"][0]["related"], 102);
    assert!(view(&out["state"], 1).to_string().contains("Beta"));
}
