mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn judge(state: &Value, commands: &[Value], status: &str) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":commands});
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
    let out = ruling::response(&output.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(
        output.status.success(),
        !matches!(status, "illegal" | "invalidRequest" | "invalidState")
    );
    out
}

fn game(cost: Value) -> Value {
    json!({
        "players":[{"life":20},{"life":20}],"active":1,"priority":0,"turn":2,"nextId":100,
        "objects":[
            {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
                "status":{"faceDown":true,"timestamp":5},"front":{"types":["creature"],
                "power":5,"toughness":4,"morph":cost}},
            {"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
                "front":{"types":["land"],"manaLane":2}},
            {"id":3,"card":3,"owner":1,"controller":0,"zone":"battlefield",
                "front":{"name":"Base","types":["creature"],"colors":[4],
                "power":3,"toughness":2,"keywords":["reach"],"morph":{"life":3}}},
            {"id":4,"card":4,"owner":0,"zone":"hand","front":{}},
            {"id":5,"card":5,"owner":0,"zone":"library","front":{}},
            {"id":6,"card":6,"owner":0,"zone":"library","front":{}},
            {"id":7,"card":7,"owner":0,"controller":0,"zone":"battlefield",
                "front":{"name":"Keep","types":["artifact"],"colors":[1]}}
        ]
    })
}

fn turn() -> Value {
    json!({"actor":0,"action":{"type":"face","instruction":{
        "kind":"turnUpPaid","object":1,"payment":[0,0,0,0,0,0]}}})
}

fn copy(exceptions: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"copy","subject":{"object":7},"from":{"object":3},"exceptions":exceptions}
    ]}})
}

fn card(out: &Value, physical: u64) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == physical)
        .unwrap()
}

fn front(out: &Value, id: u64) -> &Value {
    &out["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap()["front"]
}

#[test]
fn morph_costs_replay_in_canonical_order_before_turning_up() {
    let state = game(
        json!({"generic":1,"life":2,"tap":true,"discard":1,"special":[
        {"type":"mill","count":2},{"type":"tap","kind":"creature"},
        {"type":"sacrifice","kind":"creature"}]}),
    );
    let mut command = turn();
    let p = &mut command["action"]["instruction"];
    p["payment"] = json!([0, 0, 1, 0, 0, 0]);
    p["manaSources"] = json!([2]);
    p["specialObjects"] = json!([3, 3]);
    p["discard"] = json!([4]);

    let pending = judge(&state, &[command.clone()], "choiceRequired");

    assert_eq!(pending["options"], json!([5, 6]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(pending["state"]["players"][0]["life"], 20);
    assert_eq!(pending["state"]["nextId"], 100);
    assert_eq!(card(&pending, 1)["status"]["tapped"], false);
    command["choices"] = json!([1]);
    let out = judge(&pending["state"], &[command], "applied");
    assert_eq!(out["state"]["players"][0]["life"], 18);
    assert_eq!(out["state"]["players"][0]["mana"][2], 0);
    assert_eq!(out["state"]["stack"], json!([]));
    assert_eq!(out["state"]["priority"], 0);
    assert_eq!(card(&out, 1)["id"], 1);
    assert_eq!(card(&out, 1)["status"]["faceDown"], false);
    assert_eq!(card(&out, 1)["status"]["tapped"], true);
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
    for id in 3..=6 {
        assert_eq!(card(&out, id)["zone"], "graveyard");
        assert!(
            card(&out, id)["status"]["timestamp"].as_u64().unwrap()
                < card(&out, 1)["status"]["timestamp"].as_u64().unwrap()
        );
    }
    let events = out["events"].as_array().unwrap();
    assert_eq!(events[0]["event"], "morphCostShown");
    assert_eq!(events[1]["details"]["order"], json!([3, 4, 5, 6, 1, 2, 0]));
    assert_eq!(events.last().unwrap()["event"], "turnedUp");
}

#[test]
fn morph_explicit_order_taps_before_sacrificing_the_same_permanent() {
    let state = game(json!({"special":[{"type":"sacrifice"},{"type":"tap"}]}));
    let mut command = turn();
    let p = &mut command["action"]["instruction"];
    p["specialObjects"] = json!([3, 3]);
    p["paymentOrder"] = json!([1, 0, 2]);

    let out = judge(&state, &[command], "applied");

    assert_eq!(card(&out, 1)["status"]["faceDown"], false);
    assert_eq!(card(&out, 3)["zone"], "graveyard");
    assert_eq!(out["events"][1]["details"]["order"], json!([1, 0, 2]));
}

#[test]
fn morph_invalid_order_self_sacrifice_and_late_failure_restore_checkpoint() {
    let state = game(json!({"life":3,"discard":1,"special":[
        {"type":"sacrifice"},{"type":"tap"},{"type":"mill","count":1}]}));
    for (ids, order, reason) in [
        (json!([3, 3]), json!([3, 4, 5, 0, 1, 2]), "notControlled"),
        (json!([3, 2]), json!([2, 0, 1, 3, 4, 5]), "paymentOrder"),
        (json!([3, 2]), json!([0, 1, 3, 4, 4, 2]), "paymentOrder"),
        (
            json!([1, 2]),
            json!([0, 1, 3, 4, 5, 2]),
            "sacrificedMorphSource",
        ),
    ] {
        let mut command = turn();
        let p = &mut command["action"]["instruction"];
        p["specialObjects"] = ids;
        p["discard"] = json!([4]);
        p["paymentOrder"] = order;

        let out = judge(&state, &[command], "illegal");

        assert_eq!(out["reason"], reason);
        assert_eq!(out["state"]["players"][0]["life"], 20);
        assert_eq!(out["state"]["nextId"], 100);
        assert_eq!(card(&out, 1)["status"]["faceDown"], true);
        assert_eq!(card(&out, 3)["zone"], "battlefield");
        assert_eq!(card(&out, 4)["zone"], "hand");
        assert_eq!(out["events"], json!([]));
    }
}

#[test]
fn morph_later_shortfall_retains_only_completed_mill_and_requested_mana() {
    let state = game(json!({"generic":1,"life":2,"special":[
        {"type":"mill","count":1},{"type":"mill","count":2}]}));
    let mut command = turn();
    command["keepMana"] = json!([2]);
    let p = &mut command["action"]["instruction"];
    p["manaSources"] = json!([2]);
    p["payment"] = json!([0, 0, 1, 0, 0, 0]);

    let out = judge(&state, &[command], "illegal");

    assert_eq!(out["reason"], "millCostShortfall");
    assert_eq!(out["committed"], 0);
    assert_eq!(card(&out, 1)["status"]["faceDown"], true);
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
    assert_eq!(card(&out, 5)["zone"], "graveyard");
    assert_eq!(card(&out, 6)["zone"], "library");
    assert_eq!(out["state"]["players"][0]["life"], 20);
    assert_eq!(out["state"]["players"][0]["mana"][2], 1);
}

#[test]
fn copy_exceptions_survive_recopy_but_not_temporary_layers() {
    let mut state = game(json!({}));
    state["objects"][2]["front"]["definitions"] = json!([
        {"kind":"stats","power":{"base":"life"},"toughness":{"base":"life"}},
        {"kind":"colors","colors":[2]},{"kind":"changeling"}]);
    state["layers"] = json!([{"id":9,"timestamp":9,"selector":{"object":7},
        "changes":[{"adjust":{"power":2,"toughness":1}},{"grant":"trample"}]}]);
    let command = copy(json!({"retainName":true,"retainColors":true,"power":7,
        "addTypes":["enchantment"],"addSubtypes":["Rogue"],"grant":["flying"]}));
    let recopy = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"copy","subject":{"object":2},"from":{"object":7}}]}});

    let out = judge(&state, &[command, recopy], "applied");

    assert_eq!(front(&out, 7)["power"], 9);
    assert_eq!(front(&out, 7)["toughness"], 3);
    let face = front(&out, 2);
    assert_eq!(face["power"], 7);
    assert_eq!(face["toughness"], 2);
    assert_eq!(face["name"], "Keep");
    assert_eq!(face["colors"], json!([1]));
    assert_eq!(face["types"], json!(["creature", "enchantment"]));
    assert_eq!(face["keywords"], json!(["reach", "flying"]));
    assert!(face["subtypes"].as_array().unwrap().contains(&json!("Cat")));
}

#[test]
fn copy_without_abilities_strips_cdas_and_morph_before_granting() {
    let mut state = game(json!({}));
    let base = &mut state["objects"][2]["front"];
    base["definitions"] = json!([{"kind":"stats","power":{"base":"life"}}]);
    base["manaLane"] = json!(4);
    base["abilities"] = json!([{"cost":{}}]);
    base["triggers"] = json!([{"event":"dies","effects":[]}]);
    let command = copy(
        json!({"withoutAbilities":true,"grant":["haste"],"name":"New",
        "types":["artifact","creature"],"subtypes":["Golem"],"toughness":8,
        "addAbilities":[{"cost":{"life":1}}]}),
    );

    let out = judge(&state, &[command], "applied");

    let face = front(&out, 7);
    assert_eq!(face["power"], 3);
    assert_eq!(face["toughness"], 8);
    assert_eq!(face["name"], "New");
    assert_eq!(face["subtypes"], json!(["Golem"]));
    assert_eq!(face["keywords"], json!(["haste"]));
    assert!(face["morph"].is_null());
    assert!(face["manaLane"].is_null());
    assert_eq!(face["triggers"], json!([]));
    assert_eq!(face["abilities"].as_array().unwrap().len(), 1);
    assert_eq!(face["abilities"][0]["cost"]["life"], 1);
}

#[test]
fn face_down_copy_uses_projected_morph_or_rejects_missing_ability() {
    for strip in [false, true] {
        let mut command = copy(json!({"withoutAbilities":strip,"toughness":9}));
        command["action"]["effects"][0]["subject"] = json!({"object":1});
        let hidden = judge(&game(json!({"life":1})), &[command], "applied");
        assert_eq!(front(&hidden, 1)["toughness"], 2);

        let out = judge(
            &hidden["state"],
            &[turn()],
            if strip { "illegal" } else { "applied" },
        );

        if strip {
            assert_eq!(out["reason"], "noMorph");
            assert_eq!(out["state"], hidden["state"]);
        } else {
            assert_eq!(front(&out, 1)["toughness"], 9);
            assert_eq!(out["state"]["players"][0]["life"], 17);
        }
    }
}

#[test]
fn conflicting_or_invalid_copy_exceptions_do_not_install_a_layer() {
    for exception in [
        json!({"power":4,"retainPower":true}),
        json!({"retainColors":true,"colors":[1]}),
        json!({"types":["instant"]}),
        json!({"addSubtypes":["Forest"]}),
    ] {
        let out = judge(&game(json!({})), &[copy(exception)], "illegal");

        assert_eq!(out["state"]["layers"], json!([]));
        assert_eq!(out["state"]["nextId"], 100);
        assert_eq!(front(&out, 7)["name"], "Keep");
        assert_eq!(out["events"], json!([]));
    }
}
