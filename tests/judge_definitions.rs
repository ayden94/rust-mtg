mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn cli(request: Value, expected: &str) -> Value {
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
    let report = ruling::response(&output.stdout);
    assert_eq!(report["status"], expected, "{report}");
    assert_eq!(
        output.status.success(),
        !matches!(expected, "invalidRequest" | "invalidState" | "illegal"),
        "{report}"
    );
    report
}

fn object(id: u64, zone: &str, face: Value) -> Value {
    let mut card = json!({"id":id,"card":id,"owner":0,"zone":zone,"front":face});
    if matches!(zone, "battlefield" | "stack") {
        card["controller"] = json!(0);
    }
    card
}

fn state(objects: Value) -> Value {
    json!({"players":[{"life":17},{"life":12}],"active":0,"priority":0,
           "turn":1,"nextId":100,"objects":objects})
}

fn run(state: Value, actions: Value) -> Value {
    cli(
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
        "applied",
    )
}

fn inspect(state: Value, expected: &str) -> Value {
    cli(
        json!({"version":8,"operation":"characteristics","state":state,"object":1}),
        expected,
    )
}

#[test]
fn inspect_all_zones_uses_owner_or_current_controller_and_unknown_operand_zero() {
    let face = json!({"types":["creature"],"colors":[3],"definitions":[
        {"kind":"colors","colors":[]},{"kind":"changeling"},
        {"kind":"stats","power":{"base":"life"},"toughness":{"base":"unknown","offset":1}}
    ]});
    for zone in [
        "library",
        "hand",
        "graveyard",
        "exile",
        "command",
        "stack",
        "battlefield",
    ] {
        let mut game = state(json!([object(1, zone, face.clone())]));
        if matches!(zone, "battlefield" | "stack") {
            game["objects"][0]["controller"] = json!(1);
        }
        if zone == "stack" {
            game["stack"] =
                json!([{"source":1,"controller":1,"spell":true,"targets":[],"effects":[]}]);
        }

        let report = inspect(game, "applied");

        let current = &report["face"];
        let life = if matches!(zone, "battlefield" | "stack") {
            12
        } else {
            17
        };
        assert_eq!(current["power"], life, "{zone}: {report}");
        assert_eq!(current["toughness"], 1);
        assert_eq!(current["colors"], json!([]));
        assert!(current["subtypes"]
            .as_array()
            .unwrap()
            .contains(&json!("Time Lord")));
    }
}

#[test]
fn live_graveyard_counts_recompute_after_move_then_apply_counters_and_switch() {
    let creature = object(
        1,
        "battlefield",
        json!({"types":["creature"],"definitions":[
            {"kind":"stats","power":{"base":{"cardTypes":{"zone":"graveyard"}}},
             "toughness":{"base":{"cards":{"zone":"graveyard"}},"offset":2}}
        ]}),
    );
    let mut game = state(json!([
        creature,
        object(2, "graveyard", json!({"types":["creature"]})),
        object(3, "hand", json!({"types":["artifact","creature"]}))
    ]));
    game["objects"][0]["status"] = json!({"plus":1});
    game["layers"] = json!([{"id":1,"timestamp":1,"selector":{"object":1},
        "changes":["switch",{"adjust":{"power":2,"toughness":0}}]}]);
    let moved = json!([{"actor":0,"action":{"type":"move","object":3,
        "zone":"graveyard","player":0,"bottom":false}}]);

    let before = run(game.clone(), json!([]));
    let after = run(game.clone(), moved);
    game["layers"][0]["changes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"set":{"power":7,"toughness":8}}));
    let set = run(game, json!([]));

    let stats = |result: &Value| {
        let face = &result["evaluated"][0]["front"];
        json!([face["power"], face["toughness"]])
    };
    assert_eq!(stats(&before), json!([4, 4]));
    assert_eq!(stats(&after), json!([5, 5]));
    assert_eq!(stats(&set), json!([9, 10]));
}

#[test]
fn dependent_definitions_recheck_empty_selectors_before_ordinary_effects() {
    let reader = object(
        1,
        "battlefield",
        json!({"types":["creature"],"definitions":[
            {"kind":"creatureTypesOf","permanents":{"selector":{"subtype":"Cat"}}},
            {"kind":"colorsOf","permanents":{"selector":{"color":4}}},
            {"kind":"stats","power":{"base":{"permanents":{"selector":{"both":[
                {"subtype":"Cat"},{"color":4}]}}}}}
        ]}),
    );
    let mut writer = object(
        2,
        "battlefield",
        json!({"types":["creature"],"definitions":[
            {"kind":"subtypes","subtypes":["Cat"]},{"kind":"colors","colors":[4]}
        ]}),
    );
    writer["status"] = json!({"timestamp":10});
    let mut game = state(json!([reader, writer]));
    game["layers"] = json!([{"id":1,"timestamp":1,"selector":{"object":2},
        "changes":[{"setColors":[2]}]}]);

    let result = run(game, json!([]));

    let read = &result["evaluated"][0]["front"];
    assert_eq!(read["subtypes"], json!(["Cat"]));
    assert_eq!(read["colors"], json!([4]));
    assert_eq!(read["power"], 1);
    assert_eq!(result["evaluated"][1]["front"]["colors"], json!([2]));
}

#[test]
fn ability_loss_suppresses_later_stats_but_preserves_earlier_color_and_subtypes() {
    let card = object(
        1,
        "battlefield",
        json!({"types":["creature"],"protection":["everything"],"enchant":"land","definitions":[
            {"kind":"subtypes","subtypes":["Cat"]},{"kind":"colors","colors":[2]},
            {"kind":"stats","power":{"base":"life"}}
        ]}),
    );
    let mut game = state(json!([card]));
    game["layers"] = json!([{"id":1,"timestamp":1,"selector":"all","changes":["loseAbilities"]}]);

    let result = run(game, json!([]));

    let face = &result["evaluated"][0]["front"];
    assert_eq!(face["subtypes"], json!(["Cat"]));
    assert_eq!(face["colors"], json!([2]));
    assert_eq!(face["power"], 0);
    assert!(face.get("definitions").is_none());
    assert!(face.get("protection").is_none());
    assert!(face.get("enchant").is_none());
}

#[test]
fn copy_preserves_formula_not_original_controller_or_temporary_stat() {
    let original = object(
        1,
        "battlefield",
        json!({"types":["creature"],"toughness":2,
        "definitions":[{"kind":"stats","power":{"base":"life"}}]}),
    );
    let mut recipient = object(2, "battlefield", json!({"types":["artifact"]}));
    recipient["controller"] = json!(1);
    let mut game = state(json!([original, recipient]));
    game["objects"][0]["status"] = json!({"plus":2});
    let copy = json!([{"actor":0,"action":{"type":"apply","effects":[
        {"type":"copy","subject":{"object":2},"from":{"object":1}}
    ]}}]);

    let result = run(game, copy);

    assert_eq!(result["evaluated"][0]["front"]["power"], 19);
    assert_eq!(result["evaluated"][1]["front"]["power"], 12);
    assert_eq!(
        result["state"]["layers"][0]["changes"][0]["copy"]["power"],
        0
    );
}

#[test]
fn fixed_copy_exception_removes_whole_joint_ability_and_preserves_additive_subtypes() {
    let mut game = state(json!([object(1, "battlefield", json!({}))]));
    game["objects"][0]["status"] = json!({"copy":{"types":["creature","artifact"],
        "subtypes":["Food"],"power":7,"toughness":2,"colors":[1],"definitions":[
            {"kind":"stats","power":{"base":"life"},"toughness":{"base":"life"}},
            {"kind":"colors","colors":[]},{"kind":"changeling"},
            {"kind":"copyExcept","fixed":["power","colors"]}]}});

    let result = run(game, json!([]));

    let face = &result["evaluated"][0]["front"];
    assert_eq!(face["power"], 7);
    assert_eq!(face["toughness"], 2);
    assert_eq!(face["colors"], json!([1]));
    assert_eq!(face["definitions"], json!([{"kind":"changeling"}]));
    assert!(face["subtypes"]
        .as_array()
        .unwrap()
        .contains(&json!("Food")));
    assert!(face["subtypes"].as_array().unwrap().contains(&json!("Elf")));
}

#[test]
fn hidden_filters_and_targeted_external_layers_stop_without_public_disclosure() {
    let hidden = object(1, "hand", json!({"name":"Private","types":["creature"]}));
    let reader = object(
        2,
        "battlefield",
        json!({"types":["creature"],"definitions":[
            {"kind":"stats","power":{"base":{"cards":{"zone":"hand","type":"creature"}}}}
        ]}),
    );
    let mut game = state(json!([hidden, reader]));

    let view = cli(
        json!({"version":8,"operation":"view","viewer":1,"state":game}),
        "unsupported",
    );
    game["layers"] = json!([{"id":1,"timestamp":1,"selector":{"object":1},"changes":["switch"]}]);
    let targeted = inspect(game, "unsupported");

    assert!(!view.to_string().contains("Private"));
    assert_eq!(targeted["reason"], "nonbattlefieldLayer");
}

#[test]
fn malformed_conditional_definition_cannot_be_treated_as_unconditional() {
    let card = object(
        1,
        "hand",
        json!({"definitions":[
            {"kind":"colors","colors":[1],"condition":false}
        ]}),
    );

    let result = inspect(state(json!([card])), "invalidRequest");

    assert!(result.get("face").is_none());
}
