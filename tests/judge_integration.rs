#[path = "ruling/clauses.rs"]
mod clauses;
mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(request: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
    let response: Value = ruling::response(&output.stdout);
    let error = matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    );
    assert_eq!(output.status.success(), !error, "{response}");
    response
}

fn example() -> Value {
    serde_json::from_str(include_str!("../examples/integrated-combat.json")).unwrap()
}

#[test]
fn entry_replacement_precedes_a_delayed_trigger_that_rechecks_after_prevention() {
    for (damage, expected_life, condition_failed) in [(3, 21, false), (4, 18, true)] {
        let mut request: Value =
            serde_json::from_str(include_str!("../examples/entry-and-intervention.json")).unwrap();
        request["state"]["objects"][1]["front"]["spell"]["effects"][0]["amount"] = json!(damage);

        let result = run(&request);

        assert_eq!(result["status"], "applied", "{result}");
        assert_eq!(result["committed"], 13);
        assert_eq!(result["state"]["step"], "endStep");
        assert_eq!(result["state"]["stack"], json!([]));
        assert_eq!(result["state"]["players"][0]["life"], expected_life);
        assert_eq!(result["evaluated"][0]["front"]["toughness"], 3);
        let events: Vec<_> = result["events"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["event"].as_str().unwrap())
            .collect();
        let position = |name: &str| events.iter().position(|e| *e == name).unwrap();
        assert!(position("entryReplacement") < position("triggered"));
        assert!(position("scheduled") < position("damagePrevented"));
        assert!(position("damagePrevented") < position("damage"));
        assert_eq!(events.contains(&"conditionFailed"), condition_failed);
    }
}

#[test]
fn a_permanent_cast_with_land_mana_survives_through_postcombat_main() {
    let request = example();

    let result = run(&request);

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["committed"], 19);
    let state = &result["state"];
    assert_eq!(state["step"], "postcombatMain");
    assert_eq!(state["players"][1]["life"], 17);
    assert_eq!(state["players"][0]["mana"], json!([0, 0, 0, 0, 0, 0]));
    assert_eq!(state["stack"], json!([]));
    let objects = state["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 2);
    let attacker = objects.iter().find(|o| o["card"] == 2).unwrap();
    assert_eq!(attacker["id"], 12);
    assert_eq!(attacker["zone"], "battlefield");
    assert_eq!(attacker["status"]["tapped"], true);
    assert!(result["events"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| { e["rules"].as_array().is_some_and(|rules| !rules.is_empty()) }));
}

#[test]
fn an_unstable_initial_snapshot_settles_before_a_player_can_play_a_land() {
    let mut request = example();
    request["state"]["players"][0]["life"] = json!(0);

    let result = run(&request);

    assert_eq!(result["status"], "gameOver");
    assert_eq!(result["committed"], 0);
    assert_eq!(result["state"]["nextId"], 10);
    assert_eq!(result["state"]["outcome"]["winners"], json!([1]));
    assert!(result["events"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["event"] != "landPlayed"));
}

#[test]
fn failed_or_unresolved_commands_do_not_leak_events_or_erase_the_committed_prefix() {
    let mut request = example();
    let gain = json!({"type":"change","kind":"gainLife","subject":{"player":0},"amount":2});
    let first = json!({"actor":0,"action":{"type":"apply","effects":[gain]}});
    request["actions"] = json!([first]);
    let prefix = run(&request);

    for (instruction, status) in [
        (
            json!({"type":"unsupported","rule":"702.99a"}),
            "unsupported",
        ),
        (
            json!({"type":"optional","effects":[gain]}),
            "choiceRequired",
        ),
    ] {
        request["actions"] = json!([first, {
            "actor":0, "action":{"type":"apply","effects":[gain, instruction]}
        }]);

        let result = run(&request);

        assert_eq!(result["status"], status);
        assert_eq!(result["committed"], 1);
        assert_eq!(result["events"], prefix["events"]);
        assert_eq!(result["state"], prefix["state"]);
    }
    request["actions"][1]["choices"] = json!([1]);
    let accepted = run(&request);
    assert_eq!(accepted["status"], "applied");
    assert_eq!(accepted["state"]["players"][0]["life"], 26);
}

#[test]
fn insufficient_fuel_never_counts_as_a_draw_or_mutates_state() {
    let mut request = example();
    request["fuel"] = json!(0);

    let result = run(&request);

    assert_eq!(result["status"], "suspended");
    assert_eq!(result["committed"], 0);
    assert_eq!(result["events"], json!([]));
    assert_eq!(result["state"]["outcome"], Value::Null);
    assert_eq!(result["state"]["nextId"], 10);
}

#[test]
fn unsupported_input_cannot_invent_or_misattribute_a_rule_identifier() {
    let mut request = example();
    request["actions"] = json!([{"actor":0,"action":{"type":"apply","effects":[
        {"type":"unsupported","rule":"999.99"}
    ]}}]);
    let invalid = run(&request);
    assert_eq!(invalid["status"], "invalidRequest");
    assert!(invalid.get("rule").is_none());

    request["actions"][0]["action"]["effects"][0]["rule"] = json!("400.7a");
    let gap = run(&request);
    assert_eq!(gap["status"], "unsupported");
    assert_eq!(gap["reason"], "declaredUnsupportedEffect");
    assert_eq!(gap["rule"], "400.7a");
}
