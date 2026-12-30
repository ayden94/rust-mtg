mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn cli(request: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let result = ruling::response(&output.stdout);
    assert_eq!(result["status"], status, "{result}");
    assert_eq!(output.status.success(), status != "illegal", "{result}");
    result
}

fn state() -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":1,"nextId":10,
    "objects":[
        {"id":1,"card":1,"owner":0,"zone":"battlefield","controller":0,
            "front":{"name":"Reader","types":["creature"],"toughness":3,"definitions":[
                {"kind":"stats","power":{"base":{"greatestOtherPower":{"selector":{"subtype":"Cat"}}}}}]}},
        {"id":2,"card":2,"owner":1,"zone":"battlefield","controller":1,
            "status":{"timestamp":7,"plus":1},"front":{"types":["creature"],"toughness":2,
            "definitions":[{"kind":"subtypes","subtypes":["Cat"]},
                {"kind":"stats","power":{"base":{"constant":4}}}]}},
        {"id":3,"card":3,"owner":0,"zone":"hand","front":{"types":["instant"],
            "spell":{"cost":{},"minTargets":1,"maxTargets":1,
                "targetKind":{"creaturePowerAtMost":4},"effects":[{"type":"tap","subject":{"target":0}}]}}}
    ]})
}

fn run(game: &Value, actions: Value, status: &str) -> Value {
    cli(
        json!({"version":8,"operation":"adjudicate","state":game,"actions":actions}),
        status,
    )
}

fn cast() -> Value {
    json!({"actor":0,"action":{"type":"cast","card":3,"proposal":{"targets":[{"object":1}]}}})
}

fn object(objects: &Value, id: u64) -> &Value {
    objects
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap()
}

#[test]
fn later_definition_enables_reader_without_importing_counters_or_setters() {
    let mut game = state();
    game["layers"] = json!([
        {"id":8,"timestamp":8,"selector":{"object":2},"changes":[{"setPower":8}]},
        {"id":9,"timestamp":9,"selector":{"object":1},"changes":[{"setToughness":7}]}
    ]);

    let report = run(&game, json!([]), "applied");

    let field = &report["evaluated"];
    assert_eq!(field[0]["front"]["power"], 4);
    assert_eq!(field[0]["front"]["toughness"], 7);
    assert_eq!(field[1]["front"]["power"], 9);
    assert_eq!(field[1]["front"]["toughness"], 3);
}

#[test]
fn exiled_reader_preserves_negative_maximum_and_uses_zero_only_for_empty_selection() {
    let mut game = state();
    game["objects"][0]["zone"] = json!("exile");
    game["objects"][0]["controller"] = Value::Null;
    game["objects"][0]["front"]["definitions"][0]["toughness"] =
        json!({"base":{"greatestOtherToughness":{"scope":"you"}},"offset":1});
    game["objects"][1]["front"]["definitions"][1]["power"]["base"] = json!({"constant":-3});

    let report = cli(
        json!({"version":8,"operation":"characteristics","state":game,"object":1}),
        "applied",
    );

    assert_eq!(report["face"]["power"], -3);
    assert_eq!(report["face"]["toughness"], 1);
}

#[test]
fn mutual_stat_readers_apply_once_in_timestamp_order_not_to_a_fixed_point() {
    let mut game = state();
    for (i, object) in game["objects"].as_array_mut().unwrap()[..2]
        .iter_mut()
        .enumerate()
    {
        object["status"] = json!({"timestamp":2-i});
        object["front"]["definitions"] =
            json!([{"kind":"stats","power":{"base":{"greatestOtherPower":{}},"offset":1}}]);
    }

    let report = run(&game, json!([]), "applied");

    assert_eq!(report["evaluated"][1]["front"]["power"], 1);
    assert_eq!(report["evaluated"][0]["front"]["power"], 2);
}

#[test]
fn layered_formula_selects_only_tapped_nontoken_creatures() {
    let mut game = state();
    game["objects"][0]["front"]["definitions"][0]["power"]["base"] =
        json!({"greatestOtherPower":{"selector":{"both":[{"tapped":true},{"token":false}]}}});
    for (tapped, token, expected) in [(true, false, 4), (true, true, 0), (false, false, 0)] {
        game["objects"][1]["status"]["tapped"] = json!(tapped);
        game["objects"][1]["token"] = json!(token);
        let report = run(&game, json!([]), "applied");
        assert_eq!(object(&report["evaluated"], 1)["front"]["power"], expected);
    }
}

#[test]
fn entry_copy_recomputes_other_creature_formula_instead_of_copying_final_power() {
    let mut game = state();
    game["objects"][0]["front"]["power"] = json!(1);
    game["objects"][0]["status"] = json!({"plus":3});
    game["objects"][2]["front"] = json!({"name":"Blank","types":["artifact"]});
    game["entry"] =
        json!([{"id":8,"ownFace":"Blank","effect":{"kind":"copyCreature","controlled":true}}]);
    let enter = json!([{"actor":0,"action":{"type":"move","object":3,"zone":"battlefield",
        "player":0,"bottom":false}}]);

    let report = run(&game, enter, "applied");

    assert_eq!(object(&report["evaluated"], 1)["front"]["power"], 7);
    assert_eq!(object(&report["evaluated"], 10)["front"]["power"], 4);
    assert_eq!(
        object(&report["state"]["objects"], 10)["status"]["copy"]["power"],
        1
    );
}

#[test]
fn power_limited_target_rechecks_current_characteristics_and_rolls_back_illegal_cast() {
    let mut game = state();
    let report = run(
        &game,
        json!([cast(),{"actor":0,"action":{"type":"apply","effects":[
            {"type":"modify","subject":{"object":1},"change":{"setPower":6}}
        ]}},{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]),
        "applied",
    );
    assert_eq!(
        object(&report["state"]["objects"], 1)["status"]["tapped"],
        false
    );
    assert!(report["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "resolveStack" && e["details"]["resolved"] == false));

    game["objects"][0]["status"] = json!({"plus":1});
    let denied = run(&game, json!([cast()]), "illegal");

    assert_eq!(denied["rule"], "601.2c");
    assert_eq!(denied["state"]["nextId"], 10);
    assert_eq!(denied["state"]["objects"][2]["zone"], "hand");
    assert_eq!(denied["events"], json!([]));
}
