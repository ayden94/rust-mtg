mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(
        child.stdin.take().unwrap(),
        &json!({
            "version":8,"operation":"adjudicate","state":state,"actions":actions
        }),
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    let result = ruling::response(&output.stdout);
    assert_eq!(
        output.status.success(),
        !matches!(
            result["status"].as_str(),
            Some("illegal" | "invalidState" | "invalidRequest")
        ),
        "{result}"
    );
    result
}

fn state() -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,
        "nextId":100,"objects":[],"step":"postcombatMain"})
}

fn creature(id: u64, owner: u8) -> Value {
    json!({"id":id,"card":id,"owner":owner,"controller":owner,"zone":"battlefield",
        "front":{"types":["creature"],"toughness":2}})
}

fn apply(effects: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn ability(source: u64, effects: Value) -> Value {
    json!({"source":source,"controller":0,"spell":false,"targets":[],"effects":effects})
}

#[test]
fn one_shot_death_batches_after_layers_and_replays_before_apnap_placement() {
    let mut s = state();
    let mut observer = creature(3, 1);
    observer["front"]["triggers"] = json!([{"event":"dies","controlled":true,"effects":[]}]);
    s["objects"] = json!([creature(1, 0), creature(2, 1), observer]);
    let schedule = json!({"type":"schedule","instruction":{"kind":"nextDeath","trigger":{
        "event":"dies","target":"player","effects":[{"type":"move","subject":"related","zone":"exile"}]}}});
    let setup = run(&s, json!([apply(json!([schedule]))]));
    let mut effect = apply(json!([1, 2]
        .map(|id| json!({"type":"modify","subject":{"object":id},
        "change":{"adjust":{"power":0,"toughness":-2}}}))));
    let checkpoint = &setup["state"];
    let prompt = run(checkpoint, json!([effect]));
    assert_eq!(prompt["rule"], "603.7b", "{prompt}");
    assert_eq!(prompt["options"], json!([1, 2]));
    assert_eq!(&prompt["state"], checkpoint);
    effect["choices"] = json!([1]);
    let target = run(checkpoint, json!([effect]));
    assert_eq!(target["rule"], "603.3d");
    assert_eq!(&target["state"], checkpoint);
    effect["choices"] = json!([1, 5]);
    let illegal = run(checkpoint, json!([effect]));
    assert_eq!(illegal["status"], "illegal");
    assert_eq!(&illegal["state"], checkpoint);
    effect["choices"] = json!([1, 0]);
    let placed = run(checkpoint, json!([effect]));
    assert_eq!(placed["status"], "applied", "{placed}");
    assert_eq!(placed["state"]["stack"][0]["source"], 3);
    assert_eq!(placed["state"]["stack"][1]["controller"], 0);
    assert!(placed["state"]["delayed"].is_null());
    let resolved = run(
        &placed["state"],
        json!([pass(0), pass(1), pass(0), pass(1)]),
    );
    assert_eq!(resolved["state"]["objects"][0]["card"], 2);
    assert_eq!(resolved["state"]["objects"][0]["zone"], "exile");
}

#[test]
fn optional_reflexive_sacrifice_captures_lki_and_chooses_targets_after_resolution() {
    let mut s = state();
    let mut source = creature(1, 0);
    source["front"]["keywords"] = json!(["lifelink"]);
    s["objects"] = json!([source]);
    s["stack"] = json!([ability(
        1,
        json!([{"type":"reflexiveSacrifice","subject":"source",
        "target":"player","effects":[{"type":"change","subject":{"target":0},"kind":"damage","amount":3}]}])
    )]);
    let before = run(&s, json!([pass(0)]));
    let mut resolve = pass(1);
    let prompt = run(&before["state"], json!([resolve]));
    assert_eq!(prompt["rule"], "608.2d");
    resolve["choices"] = json!([0]);
    let no = run(&before["state"], json!([resolve]));
    assert_eq!(no["state"]["objects"][0]["zone"], "battlefield");
    assert_eq!(no["state"]["stack"], json!([]));
    resolve["choices"] = json!([1]);
    let targets = run(&before["state"], json!([resolve]));
    assert_eq!(targets["rule"], "603.3d");
    assert_eq!(targets["actor"], 0);
    assert_eq!(targets["state"], before["state"]);
    resolve["choices"] = json!([1, 1]);
    let yes = run(&before["state"], json!([resolve, pass(0), pass(1)]));
    assert_eq!(yes["status"], "applied", "{yes}");
    assert_eq!(yes["state"]["players"][0]["life"], 23);
    assert_eq!(yes["state"]["players"][1]["life"], 17);
}

#[test]
fn delayed_target_with_no_legal_choice_is_removed_and_changed_identity_fizzles() {
    let mut s = state();
    let listener = apply(
        json!([{"type":"schedule","instruction":{"kind":"next","trigger":{
        "event":"endStep","target":"creature","effects":[{"type":"win","subject":"controller"}]}}}]),
    );
    let none = run(&s, json!([listener, pass(0), pass(1)]));
    assert_eq!(none["status"], "applied");
    assert_eq!(none["state"]["stack"], json!([]));
    assert!(none["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "triggerRemoved"));
    s["objects"] = json!([creature(1, 0)]);
    let one = run(&s, json!([listener, pass(0), pass(1)]));
    assert_eq!(one["state"]["stack"][0]["targets"], json!([{"object":1}]));
    let blink = apply(
        json!([{"type":"move","subject":{"object":1},"zone":"exile"},
        {"type":"move","subject":{"object":100},"zone":"battlefield"}]),
    );
    let missed = run(&one["state"], json!([blink, pass(0), pass(1)]));
    assert_eq!(missed["status"], "applied", "{missed}");
    assert!(missed["state"]["outcome"].is_null());
    assert_eq!(missed["state"]["stack"], json!([]));
}

#[test]
fn linked_exile_groups_follow_neither_another_sources_slot_nor_a_reexiled_card() {
    let mut s = state();
    s["objects"] = json!([1, 2, 3, 4, 5].map(|id| creature(id, 0)));
    let exile = |id, slot| json!({"type":"linkedExile","subject":{"object":id},"slot":slot});
    let retrieve = json!({"type":"linkedReturnToHand","slot":1});
    s["stack"] = json!([
        ability(1, json!([exile(3, 1), exile(4, 2)])),
        ability(2, json!([exile(5, 1)])),
        ability(1, json!([retrieve]))
    ]);
    let setup = run(&s, json!([pass(0), pass(1), pass(0), pass(1)]));
    assert_eq!(setup["status"], "applied", "{setup}");
    let returned = run(&setup["state"], json!([pass(0), pass(1)]));
    let cards = returned["state"]["objects"].as_array().unwrap();
    assert_eq!(
        cards.iter().find(|o| o["card"] == 3).unwrap()["zone"],
        "hand"
    );
    assert!(cards
        .iter()
        .filter(|o| o["card"] == 4 || o["card"] == 5)
        .all(|o| o["zone"] == "exile"));
    let reexile = apply(json!([{"type":"move","subject":{"object":100},"zone":"exile"}]));
    let missed = run(&setup["state"], json!([reexile, pass(0), pass(1)]));
    assert_eq!(missed["status"], "applied");
    assert!(missed["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .all(|o| o["zone"] != "hand"));
}

#[test]
fn typed_death_opt_in_rejects_wrong_signal_and_missing_range_participants() {
    let mut s = state();
    let listener = |kind, event| {
        apply(json!([{"type":"schedule","instruction":{
        "kind":kind,"trigger":{"event":event,"effects":[]}}}]))
    };
    for (kind, event) in [("next", "dies"), ("nextDeath", "enters")] {
        let denied = run(&s, json!([listener(kind, event)]));
        assert_eq!(denied["status"], "unsupported");
        assert_eq!(denied["rule"], "603.7b");
        assert_eq!(denied["committed"], 0);
        assert!(denied["state"]["delayed"].is_null());
    }
    s["players"]
        .as_array_mut()
        .unwrap()
        .push(json!({"life":20}));
    s["range"] = json!(1);
    let denied = run(&s, json!([listener("nextDeath", "dies")]));
    assert_eq!(denied["status"], "unsupported");
    assert_eq!(denied["rule"], "801.7");
    assert_eq!(denied["committed"], 0);
}

#[test]
fn a_reflexive_ability_checks_transform_history_from_its_own_creation() {
    let mut s = state();
    let mut source = creature(1, 0);
    source["back"] = json!({"types":["creature"],"toughness":4,"name":"back"});
    s["objects"] = json!([source, creature(2, 0)]);
    let transform = json!({"type":"transform","subject":"source"});
    let mut frame = ability(
        1,
        json!([transform,{"type":"reflexiveSacrifice","subject":{"object":2},"effects":[transform]}]),
    );
    frame["transformEpoch"] = json!(0);
    s["stack"] = json!([frame]);
    let mut accept = pass(1);
    accept["choices"] = json!([1]);
    let pending = run(&s, json!([pass(0), accept]));
    assert_eq!(
        pending["state"]["stack"][0]["transformEpoch"], 1,
        "{pending}"
    );

    let resolved = run(&pending["state"], json!([pass(0), pass(1)]));

    let card = resolved["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == 1)
        .unwrap();
    assert_eq!(card["status"]["transforms"], 2);
    assert_eq!(card["status"]["transformed"], false);
}
