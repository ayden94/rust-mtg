mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn permanent(id: u64, face: Value) -> Value {
    json!({"id":id,"card":id,"owner":0,"controller":0,"zone":"battlefield","front":face})
}

fn effect(id: u64, time: u64, selector: Value, changes: Value) -> Value {
    json!({"id":id,"timestamp":time,"source":null,"selector":selector,"changes":changes})
}

fn check(objects: Value, layers: Value) -> Value {
    let request = json!({
        "version":8,"operation":"adjudicate",
        "state":{"players":[{"life":20},{"life":20}],"turn":1,"active":0,"priority":0,
                 "objects":objects,"layers":layers,"nextId":100},
        "actions":[{"actor":0,"action":{"type":"check"}}]
    });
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
    let output = child.wait_with_output().unwrap();
    let reply: Value = ruling::response(&output.stdout);
    assert!(output.status.success(), "{reply}");
    assert_eq!(reply["status"], "applied", "{reply}");
    reply
}

#[test]
fn later_type_grant_precedes_dependent_effect_and_locks_targets() {
    let a = permanent(1, json!({"types":["creature"],"power":1,"toughness":2}));
    let b = permanent(2, json!({"types":["enchantment"]}));
    let dependent = effect(
        10,
        1,
        json!({"type":"artifact"}),
        json!([{"removeType":"artifact"},{"grant":"flying"}]),
    );
    let prerequisite = effect(
        11,
        2,
        json!({"type":"creature"}),
        json!([{"addType":"artifact"}]),
    );

    let result = check(json!([a, b]), json!([dependent, prerequisite]));

    assert_eq!(
        result["evaluated"][0]["front"]["types"],
        json!(["creature"])
    );
    assert_eq!(
        result["evaluated"][0]["front"]["keywords"],
        json!(["flying"])
    );
    assert_eq!(result["evaluated"][1]["front"]["keywords"], json!([]));
    assert_eq!(
        result["state"]["objects"][0]["front"]["keywords"],
        json!([])
    );
}

#[test]
fn mutual_type_dependencies_use_timestamp_not_input_order() {
    let a = permanent(1, json!({"types":["creature"],"power":2,"toughness":2}));
    let b = permanent(2, json!({"types":["artifact"],"power":1,"toughness":1}));
    let animate = effect(
        10,
        2,
        json!({"type":"artifact"}),
        json!([{"addType":"creature"},{"grant":"haste"}]),
    );
    let metal = effect(
        11,
        1,
        json!({"type":"creature"}),
        json!([{"addType":"artifact"},{"grant":"flying"}]),
    );

    let result = check(json!([a, b]), json!([animate, metal]));

    assert_eq!(
        result["evaluated"][0]["front"]["keywords"],
        json!(["flying", "haste"])
    );
    assert_eq!(
        result["evaluated"][1]["front"]["keywords"],
        json!(["haste"])
    );
}

#[test]
fn losing_source_abilities_preserves_started_but_not_unstarted_effects() {
    let source = permanent(
        1,
        json!({"types":["enchantment"],"abilities":[{}],"manaLane":4}),
    );
    let creature = permanent(2, json!({"types":["creature"],"power":2,"toughness":3}));
    let mut started = effect(
        10,
        3,
        json!({"object":2}),
        json!([{"addSubtype":"Cat"},{"adjust":{"power":2,"toughness":0}}]),
    );
    started["source"] = json!(1);
    let mut late = effect(11, 1, json!({"object":2}), json!([{"grant":"flying"}]));
    late["source"] = json!(1);
    let silence = effect(12, 2, json!({"object":1}), json!(["loseAbilities"]));

    let result = check(json!([source, creature]), json!([started, late, silence]));

    assert_eq!(result["evaluated"][0]["front"]["abilities"], json!([]));
    assert_eq!(result["evaluated"][0]["front"]["manaLane"], Value::Null);
    assert_eq!(result["evaluated"][1]["front"]["power"], 4);
    assert_eq!(result["evaluated"][1]["front"]["keywords"], json!([]));
}

#[test]
fn text_replacement_dependencies_rewrite_subtypes_but_not_names() {
    let a = permanent(
        1,
        json!({"name":"Bear","types":["creature"],"subtypes":["Bear"],"power":1,"toughness":1}),
    );
    let cat_to_elf = effect(
        10,
        1,
        json!({"object":1}),
        json!([{"replaceSubtype":{"from":"Cat","to":"Elf"}}]),
    );
    let bear_to_cat = effect(
        11,
        2,
        json!({"object":1}),
        json!([{"replaceSubtype":{"from":"Bear","to":"Cat"}}]),
    );

    let result = check(json!([a]), json!([cat_to_elf, bear_to_cat]));

    assert_eq!(result["evaluated"][0]["front"]["subtypes"], json!(["Elf"]));
    assert_eq!(result["evaluated"][0]["front"]["name"], "Bear");
}

#[test]
fn adding_land_enables_dependent_forest_subtype_and_intrinsic_mana() {
    let card = permanent(1, json!({"types":["artifact"],"subtypes":["Treasure"]}));
    let forest = effect(10, 1, json!({"object":1}), json!([{"addSubtype":"Forest"}]));
    let land = effect(
        11,
        2,
        json!({"object":1}),
        json!([{"addType":"land"},{"removeType":"artifact"}]),
    );

    let result = check(json!([card]), json!([forest, land]));

    let face = &result["evaluated"][0]["front"];
    assert_eq!(face["types"], json!(["land"]));
    assert_eq!(face["subtypes"], json!(["Forest"]));
    assert_eq!(face["manaLane"], 4);
}

#[test]
fn face_down_overrides_copy_before_modifiers_counters_and_switch() {
    let mut o = permanent(1, json!({"types":["artifact"]}));
    o["back"] = json!({"name":"back","types":["land"]});
    o["status"] = json!({"transformed":true,"faceDown":true,"plus":2,"copy":{"name":"copied"}});
    let stats = effect(
        12,
        1,
        json!({"object":1}),
        json!(["switch",{"adjust":{"power":2,"toughness":0}},{"set":{"power":3,"toughness":4}},
               {"define":{"power":10,"toughness":11}}]),
    );

    let result = check(json!([o]), json!([stats]));

    let face = &result["evaluated"][0]["front"];
    assert_eq!(face["name"], "");
    assert_eq!(face["types"], json!(["creature"]));
    assert_eq!((&face["power"], &face["toughness"]), (&json!(6), &json!(7)));
}
