use serde_json::{json, Value};
use std::process::{Command, Stdio};

const MANA: &str = include_str!("../conformance/v4-mana-differential.json");
const TRIGGERS: &str = include_str!("../conformance/v4-trigger-differential.json");
const EXTRA: u128 = 1 << 96;

fn fixture(cases: &str, label: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(cases)
        .unwrap()
        .into_iter()
        .find(|case| case["label"] == label)
        .unwrap()["request"]
        .take()
}

fn run(request: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), request).unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(output.status.success(), "{response}");
    response
}

#[test]
fn affordable_activation_preserves_both_players_surplus_and_full_trace() {
    let mut request = fixture(MANA, "pay three to put untap on stack");
    let mut expected = run(&request);
    request["state"]["mana"]["p1"]["colorless"] = json!(EXTRA + 6);
    request["state"]["mana"]["p2"]["blue"] = json!(EXTRA);
    expected["state"]["mana"]["p1"]["colorless"] = json!(EXTRA + 3);
    expected["state"]["mana"]["p2"]["blue"] = json!(EXTRA);

    assert_eq!(run(&request), expected);
}

#[test]
fn second_empty_pass_clears_even_unbounded_surplus() {
    let mut request = fixture(MANA, "pass empty second step ends");
    let expected = run(&request);
    request["state"]["mana"]["p1"]["green"] = json!(EXTRA);
    request["state"]["mana"]["p2"]["red"] = json!(EXTRA);

    let ended = run(&request);

    assert_eq!(ended["status"], "stepEnded");
    assert_eq!(ended, expected);
}

#[test]
fn redirected_damage_adds_only_to_the_protected_mark() {
    let mut request = fixture(TRIGGERS, "Doll/Pariah 4");
    let mut expected = run(&request);
    request["state"]["damage"][0]["amount"] = json!(EXTRA + 1);
    expected["state"]["damage"][0]["amount"] = json!(EXTRA + 2);

    assert_eq!(run(&request), expected);
}

#[test]
fn sacrifice_does_not_restore_a_retired_object_mark() {
    let mut request = fixture(TRIGGERS, "Doll/Pariah 4");
    request["state"]["catalog"][0]["triggered"][0]["effects"][0]["effect"] =
        json!({"sacrifice":{"object":"source"}});
    let expected = run(&request);
    request["state"]["damage"][0]["amount"] = json!(EXTRA);

    let result = run(&request);

    assert_eq!(result["state"]["damage"], json!([]));
    assert_eq!(result, expected);
}

#[test]
fn split_automatic_budget_preserves_the_state_and_ordered_event_prefix() {
    let activation = fixture(MANA, "official zero-fuel activation");
    let start = run(&activation);
    let mut request = json!({
        "version":4, "operation":"advance", "state":start["state"], "fuel":EXTRA
    });
    let all = run(&request);
    request["fuel"] = json!(2);
    let mut first = run(&request);
    assert_eq!(first["status"], "suspended");
    request["state"] = first["state"].take();
    request["fuel"] = json!(EXTRA - 2);

    let mut resumed = run(&request);

    let prefix = first["events"].as_array_mut().unwrap();
    prefix.append(resumed["events"].as_array_mut().unwrap());
    resumed["events"] = first["events"].take();
    assert_eq!(all["status"], "inputRequired");
    assert_eq!(resumed, all);
}
