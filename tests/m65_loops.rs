use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const ADDITIVE: &str = include_str!("../conformance/v5-additive-differential.json");
const EXACT: &str = include_str!("../conformance/v5-exact-differential.json");
const GUARD: &str = include_str!("../conformance/v5-guard-differential.json");

fn request(fixtures: &str, label: &str) -> Value {
    serde_json::from_str::<Vec<Value>>(fixtures)
        .unwrap()
        .into_iter()
        .find(|f| f["label"] == label)
        .unwrap()["request"]
        .clone()
}

fn run(request: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(request).unwrap())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stdout)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn prefix(mut state: Value, actions: &[Value], fuel: &Value) -> Value {
    for action in actions {
        let result = run(
            &json!({"version":4, "operation":"act", "state":state, "action":action, "fuel":fuel}),
        );
        assert_eq!(result["status"], "inputRequired");
        state = result["state"].clone();
    }
    state
}

#[test]
fn growing_shortcut_above_u64_returns_full_state_and_actual_priority_checkpoint() {
    let mut req = request(ADDITIVE, "M4 million additive mana rounds");
    let actions = req["proposal"]["actions"].as_array().unwrap().clone();
    let fuel = req["budget"]["automatic"].clone();
    let mut expected = prefix(req["state"].clone(), &actions, &fuel);
    let reserve = expected["mana"]["p1"]["colorless"].as_u64().unwrap();
    assert!(reserve > 0);
    let rounds = 1_u128 << 85;
    expected["mana"]["p1"]["colorless"] = json!(rounds * u128::from(reserve));
    req["proposal"]["rounds"] = json!(rounds);

    let taken = run(&req);
    assert_eq!(taken["rounds"], json!(rounds));
    assert_eq!(taken["state"], expected);

    req["proposal"]["rounds"] = json!(rounds + 1);
    req["response"] = json!({"shorten":{"actor":"p2","round":rounds,"actionIndex":3}});
    let checkpoint = run(&req);
    assert_eq!(checkpoint["status"], "interventionRequired");
    assert_eq!(checkpoint["state"], prefix(expected, &actions[..3], &fuel));
    assert_eq!(checkpoint["decision"]["action"], actions[3]);
}

#[test]
fn analysis_never_draws_on_timeout_unknown_voluntary_or_pending_intervention() {
    for (fixtures, label, class) in [
        (EXACT, "M4 automatic budget", "suspended"),
        (EXACT, "M4 action budget", "suspended"),
        (
            GUARD,
            "non-indestructible mark cannot be certified",
            "unknown",
        ),
        (EXACT, "M4 exact analyze", "voluntary"),
        (
            ADDITIVE,
            "M4 potential intervention defers draw",
            "mandatory",
        ),
    ] {
        let analysis = &run(&request(fixtures, label))["analysis"];
        assert_eq!(analysis["classification"], class, "{label}");
        assert_eq!(
            analysis["interventionPending"],
            class == "mandatory",
            "{label}"
        );
        assert_eq!(analysis["outcome"], Value::Null, "{label}");
    }
}
