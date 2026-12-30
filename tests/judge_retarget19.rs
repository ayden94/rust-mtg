mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let report = ruling::response(&output.stdout);
    let failed = matches!(
        report["status"].as_str(),
        Some("illegal" | "invalidRequest" | "invalidState")
    );
    assert_eq!(output.status.code(), Some(i32::from(failed)), "{report}");
    report
}

fn state(targets: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":1,"nextId":20,
        "objects":[{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":4}},
            {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":4}},
            {"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":4,"keywords":["hexproof"]}}],
        "stack":[{"source":1,"controller":0,"spell":false,"targetKind":"any",
            "targets":targets,"effects":[]}]})
}

fn order(kind: &str, targets: Value) -> Value {
    json!({"type":"retarget","instruction":{"kind":kind,
        "subject":{"ability":{"index":0,"source":1}},"targets":targets}})
}

fn apply(effect: Value) -> Value {
    json!({"actor":1,"action":{"type":"apply","effects":[effect]}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

#[test]
fn change_all_swaps_final_positions_without_redistributing_damage() {
    let mut game = state(json!([{"player":0},{"player":1}]));
    game["stack"][0]["distribution"] = json!([3, 1]);
    game["stack"][0]["effects"] = json!([{"type":"distribute","kind":"damage"}]);
    let swap = order("changeAll", json!([{"player":1},{"player":0}]));

    let report = run(&game, json!([apply(swap.clone()), pass(0), pass(1)]));

    assert_eq!(report["status"], "applied", "{report}");
    assert_eq!(report["state"]["players"][0]["life"], 19);
    assert_eq!(report["state"]["players"][1]["life"], 17);
    for extra in ["distribution", "modes"] {
        let mut bad = swap.clone();
        bad["instruction"][extra] = json!([2, 2]);
        assert_eq!(run(&game, json!([apply(bad)]))["status"], "invalidRequest");
    }
}

#[test]
fn impossible_all_keeps_even_stale_targets_and_continues_resolution() {
    let mut game = state(json!([{"object":10},{"object":11}]));
    game["stack"][0]["targetKind"] = json!("creature");
    game["objects"][0]["front"]["keywords"] = json!(["shroud"]);
    let change = order("changeAll", json!([{"object":2},{"object":11}]));
    let actions = json!([{"actor":0,"action":{"type":"apply","effects":[change,
        {"type":"change","subject":"controller","kind":"gainLife","amount":1}]}}]);

    let report = run(&game, actions);

    assert_eq!(report["status"], "applied", "{report}");
    assert_eq!(report["state"]["players"][0]["life"], 21);
    assert_eq!(
        report["state"]["stack"][0]["targets"],
        game["stack"][0]["targets"]
    );
}

#[test]
fn one_any_and_new_enforce_cardinality_and_keep_stale_slots() {
    let game = state(json!([{"object":9},{"player":0},{"player":1}]));
    let one = json!([{"object":9},{"object":1},{"player":1}]);
    let two = json!([{"object":9},{"object":1},{"object":2}]);
    for (kind, targets) in [
        ("changeOne", &one),
        ("changeAny", &two),
        ("chooseNew", &two),
        ("chooseNew", &game["stack"][0]["targets"]),
    ] {
        let report = run(&game, json!([apply(order(kind, targets.clone()))]));

        assert_eq!(report["status"], "applied", "{report}");
        assert_eq!(&report["state"]["stack"][0]["targets"], targets);
    }
    for (kind, targets, rule) in [
        ("changeOne", two, "115.7b"),
        ("changeAll", one, "115.7a"),
        ("changeAny", json!([]), "115.7c"),
        (
            "chooseNew",
            json!([{"object":9},{"player":1},{"player":1}]),
            "115.3",
        ),
    ] {
        let report = run(&game, json!([apply(order(kind, targets))]));
        assert_eq!(report["rule"], rule, "{report}");
        assert_eq!(report["committed"], 0);
    }
}

#[test]
fn illegal_late_replacement_rolls_back_prior_changes_and_events() {
    let game = state(json!([{"player":0},{"player":1}]));
    let first = order("changeOne", json!([{"object":1},{"player":1}]));
    let second = order("chooseNew", json!([{"object":2},{"object":3}]));
    let actions = json!([{"actor":1,"action":{"type":"apply","effects":[first,second]}}]);

    let report = run(&game, actions);

    assert_eq!(report["rule"], "115.7d", "{report}");
    assert_eq!(report["reason"], "illegalNewTarget");
    assert_eq!(report["state"], run(&game, json!([]))["state"]);
    assert_eq!(report["events"], json!([]));
}

#[test]
fn resolving_spell_preserves_selected_creature_mode_and_group_boundaries() {
    let mut game = state(json!([]));
    game["stack"] = json!([]);
    let mut redirect = order("changeOne", json!([{"object":2},{"object":2}]));
    redirect["instruction"]["subject"] = json!({"spell":{"target":0}});
    game["objects"].as_array_mut().unwrap().extend([
        json!({"id":4,"card":4,"owner":0,"zone":"hand","front":{"types":["instant"],
            "spell":{"cost":{},"selection":{"minModes":1,"maxModes":1,"modes":[
                {"groups":[{"kind":"creature","min":1,"max":1},{"kind":"creature","min":1,"max":1}],
                 "effects":[{"type":"tap","subject":{"target":0}}]},
                {"groups":[{"kind":"player","min":1,"max":1}]}]}}}}),
        json!({"id":5,"card":5,"owner":0,"zone":"hand","front":{"types":["instant"],
            "spell":{"cost":{},"targetKind":"spell","minTargets":1,"maxTargets":1,
                "effects":[redirect]}}}),
    ]);
    let actions = json!([{"actor":0,"action":{"type":"cast","card":4,"proposal":{
        "selection":{"modes":[0]},"targets":[{"object":1},{"object":2}]}}},
        {"actor":0,"action":{"type":"cast","card":5,"proposal":{"targets":[{"object":20}]}}},
        pass(0),pass(1)]);

    let report = run(&game, actions);

    assert_eq!(report["status"], "applied", "{report}");
    let frame = &report["state"]["stack"][0];
    assert_eq!(frame["targetGroupIds"], json!([0, 1]));
    assert_eq!(frame["targets"], json!([{"object":2},{"object":2}]));
    let mut bad = order("chooseNew", json!([{"player":0},{"object":2}]));
    bad["instruction"]["subject"] = json!({"spell":{"object":20}});
    let denied = run(&report["state"], json!([apply(bad)]));
    assert_eq!(denied["reason"], "illegalNewTarget");
    let resolved = run(&report["state"], json!([pass(0), pass(1)]));
    assert_eq!(resolved["status"], "applied", "{resolved}");
    let objects = resolved["state"]["objects"].as_array().unwrap();
    for (id, tapped) in [(1, false), (2, true)] {
        let creature = objects.iter().find(|o| o["id"] == id).unwrap();
        assert_eq!(creature["status"]["tapped"], tapped);
    }
}

#[test]
fn repeated_activations_select_only_the_specified_stack_entry() {
    let mut game = state(json!([]));
    game["stack"] = json!([]);
    game["objects"][0]["front"]["abilities"] = json!([{"cost":{},"targetKind":"player",
        "minTargets":1,"maxTargets":1,
        "effects":[{"type":"change","subject":{"target":0},"kind":"gainLife","amount":2}]}]);
    let activate = json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,
        "proposal":{"targets":[{"player":0}]}}});
    let mut change = order("changeOne", json!([{"player":1}]));
    change["instruction"]["subject"]["ability"]["index"] = json!(1);

    let report = run(&game, json!([activate, activate, apply(change.clone())]));

    assert_eq!(report["status"], "applied", "{report}");
    assert_eq!(
        report["state"]["stack"][0]["targets"],
        json!([{"player":0}])
    );
    assert_eq!(
        report["state"]["stack"][1]["targets"],
        json!([{"player":1}])
    );
    change["instruction"]["subject"]["ability"]["source"] = json!(2);
    let missing = run(&report["state"], json!([apply(change)]));
    assert_eq!(missing["reason"], "missingAbility");
    let resolved = run(
        &report["state"],
        json!([pass(0), pass(1), pass(0), pass(1)]),
    );
    assert_eq!(resolved["state"]["players"][0]["life"], 22);
    assert_eq!(resolved["state"]["players"][1]["life"], 22);
}

#[test]
fn imported_groups_reject_misaligned_ids_and_ambiguous_reselection() {
    let mut game = state(json!([{"player":0},{"player":1}]));
    game["stack"][0]["targetGroups"] = json!(["player", "opponent"]);
    let change = order("changeOne", json!([{"player":1},{"player":1}]));
    let report = run(&game, json!([apply(change)]));
    assert_eq!(report["status"], "unsupported", "{report}");
    for ids in [json!([0]), json!([1, 2]), json!([0, 2]), json!([0, 0])] {
        game["stack"][0]["targetGroupIds"] = ids;
        let report = run(&game, json!([]));
        assert_eq!(report["status"], "invalidState", "{report}");
        assert_eq!(report["reason"], "targetGroupIds");
    }
    game["stack"][0]["targetGroupIds"] = json!([0, 1]);
    game["stack"][0]["distribution"] = json!([1]);
    assert_eq!(run(&game, json!([]))["reason"], "distribution");
}
