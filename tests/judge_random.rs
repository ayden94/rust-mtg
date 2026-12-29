mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn request(instruction: Value) -> Value {
    json!({"version":8,"operation":"adjudicate",
    "state":{"players":[{"life":20},{"life":20}],"turn":2,"active":0,
        "priority":0,"objects":[],"nextId":1},
    "actions":[{"actor":0,"action":{"type":"apply","effects":[
        {"type":"random","instruction":instruction}
    ]}}]})
}

fn run(input: &Value, expected: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let out: Value = ruling::response(&output.stdout);
    assert_eq!(out["status"], expected, "{out}");
    let failure = matches!(expected, "illegal" | "invalidState" | "invalidRequest");
    assert_eq!(output.status.code(), Some(i32::from(failure)));
    out
}

fn gain(amount: u64) -> Value {
    json!({"type":"change","subject":"controller","kind":"gainLife","amount":amount})
}

#[test]
fn flip_forced_side_runs_only_that_branch_without_awarding_a_win() {
    let input = request(json!({"type":"flip","result":"heads","forced":"tails",
        "heads":[gain(1)],"tails":[gain(2)]}));

    let out = run(&input, "applied");

    let event = &out["events"][0];
    assert_eq!(event["event"], "coinFlipped");
    assert_eq!(event["details"]["result"], "tails");
    assert!(event["details"].get("won").is_none());
    assert_eq!(out["state"]["players"][0]["life"], 22);
}

#[test]
fn call_missing_decision_replays_with_only_the_flipper_losing() {
    let mut input = request(json!({"type":"call","result":"heads",
        "win":[gain(5)],"lose":[gain(1)]}));

    let checkpoint = run(&input, "choiceRequired");
    input["state"] = checkpoint["state"].clone();
    input["actions"][0]["choices"] = json!([1]);
    let out = run(&input, "applied");

    assert_eq!(checkpoint["actor"], 0);
    assert_eq!(checkpoint["options"], json!(["heads", "tails"]));
    assert_eq!(checkpoint["events"], json!([]));
    assert_eq!(out["events"][1]["details"]["won"], false);
    assert_eq!(out["state"]["players"][0]["life"], 21);
    assert_eq!(out["state"]["players"][1]["life"], 20);
    assert_eq!(run(&input, "applied"), out);
}

#[test]
fn call_forced_win_overrides_mismatched_side() {
    let input = request(json!({"type":"call","call":"heads","result":"tails",
        "forceWin":true,"win":[gain(5)],"lose":[]}));

    let out = run(&input, "applied");

    assert_eq!(out["events"][0]["details"]["won"], true);
    assert_eq!(out["state"]["players"][0]["life"], 25);
}

#[test]
fn roll_tied_minimum_offers_only_lowest_and_excludes_ignored_roll() {
    let mut input = request(json!({"type":"roll","sides":6,"count":3,
        "rounds":[{"rolls":[2,6,2]}],"ignore":"lowest","modifier":-1,
        "table":[{"min":6,"max":6,"effects":[gain(2)]}]}));

    let checkpoint = run(&input, "choiceRequired");
    input["actions"][0]["choices"] = json!([1]);
    let out = run(&input, "applied");

    assert_eq!(checkpoint["rule"], "706.6");
    assert_eq!(
        checkpoint["options"],
        json!([{"index":0,"natural":2},{"index":2,"natural":2}])
    );
    let event = &out["events"][1];
    assert_eq!(event["event"], "diceRolled");
    assert_eq!(event["details"]["natural"], json!([2, 6]));
    assert_eq!(event["details"]["results"], json!([1, 5]));
    assert_eq!(out["state"]["players"][0]["life"], 22);
}

#[test]
fn roll_again_reuses_modifier_and_checks_doubles_after_reroll() {
    let input = request(json!({"type":"roll","sides":6,"count":2,"modifier":2,
        "rounds":[{"rolls":[1,2]},{"rolls":[6,1],"reroll":{"index":1,"result":6}}],
        "table":[{"min":7,"max":7,"effects":[gain(1)],"again":true},
            {"min":16,"effects":[gain(2)]}],"doubles":[gain(4)]}));

    let out = run(&input, "applied");

    assert_eq!(out["state"]["players"][0]["life"], 27);
    let events: Vec<_> = out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["event"] == "diceRolled")
        .collect();
    assert_eq!(events.len(), 2);
    assert_eq!(events[1]["details"]["results"], json!([8, 8]));
    assert_eq!(events[1]["details"]["doubles"], true);
}

#[test]
fn roll_bad_second_round_restores_only_failing_action() {
    let mut input = request(json!({"type":"roll","sides":6,"count":1,
        "rounds":[{"rolls":[4]},{"rolls":[7]}],
        "table":[{"min":4,"effects":[gain(9)],"again":true}]}));
    let first = json!({"actor":0,"action":{"type":"apply","effects":[gain(2)]}});
    input["actions"].as_array_mut().unwrap().insert(0, first);

    let out = run(&input, "illegal");

    assert_eq!(out["rule"], "706.1a");
    assert_eq!(out["committed"], 1);
    assert_eq!(out["state"]["players"][0]["life"], 22);
    assert!(out["events"]
        .as_array()
        .unwrap()
        .iter()
        .all(|event| event["event"] != "diceRolled"));
}

#[test]
fn roll_overlapping_ranges_reject_before_effects() {
    let input = request(json!({"type":"roll","sides":6,"count":1,
        "rounds":[{"rolls":[4]}],"table":[{"min":1,"max":4,"effects":[gain(1)]},
            {"min":4,"effects":[gain(2)]}]}));

    let out = run(&input, "illegal");

    assert_eq!(out["rule"], "706.3a");
    assert_eq!(out["events"], json!([]));
}

#[test]
fn planar_die_does_not_produce_numerical_results() {
    let input = request(json!({"type":"planar"}));

    let out = run(&input, "unsupported");

    assert_eq!(out["rule"], "706.7");
    assert_eq!(out["events"], json!([]));
}

#[test]
fn roll_again_exhausted_fuel_rolls_back_entire_sequence() {
    let mut input = request(json!({"type":"roll","sides":1,"count":1,
        "rounds":vec![json!({"rolls":[1]});1000],
        "table":[{"min":1,"effects":[gain(1)],"again":true}]}));
    input["fuel"] = json!(50);

    let out = run(&input, "suspended");

    assert_eq!(out["remainingFuel"], 0);
    assert_eq!(out["events"], json!([]));
    assert_eq!(out["state"]["players"][0]["life"], 20);
}

#[test]
fn nested_flips_depth_limit_restores_checkpoint() {
    let mut effect = gain(1);
    for _ in 0..9 {
        effect = json!({"type":"random","instruction":{"type":"flip",
            "result":"heads","heads":[effect],"tails":[]}});
    }
    let input = request(effect["instruction"].clone());

    let out = run(&input, "suspended");

    assert_eq!(out["events"], json!([]));
    assert_eq!(out["state"]["players"][0]["life"], 20);
}

#[test]
fn flip_targeted_branch_does_not_recheck_or_silently_drop_targets() {
    let mut input = request(json!({"type":"flip","result":"heads","heads":[gain(3)],"tails":[]}));
    input["state"]["stack"] = json!([{"source":1,"controller":0,"spell":false,
        "targets":[{"player":1}],"effects":input["actions"][0]["action"]["effects"]}]);
    input["state"]["nextId"] = json!(2);
    input["actions"] = json!([{"actor":0,"action":{"type":"pass"}},
        {"actor":1,"action":{"type":"pass"}}]);

    let out = run(&input, "unsupported");

    assert_eq!(out["rule"], "608.2b");
    assert_eq!(out["committed"], 1);
    assert_eq!(out["state"]["stack"].as_array().unwrap().len(), 1);
}

#[test]
fn flip_unknown_field_is_not_silently_ignored() {
    let input = request(json!({"type":"flip","result":"heads","heads":[],"tails":[],"win":[]}));

    let out = run(&input, "invalidRequest");

    assert_eq!(out["version"], 8);
}
