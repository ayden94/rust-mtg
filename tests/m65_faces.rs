use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn scenario(label: &str) -> Value {
    let cases: Vec<Value> =
        serde_json::from_slice(include_bytes!("../conformance/v6-conformance.json")).unwrap();
    cases
        .into_iter()
        .find(|case| case["label"] == label)
        .unwrap()["request"]
        .take()
}

fn replay(request: &Value, exit: i32) -> Value {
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
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(exit), "{response}");
    response
}

#[test]
fn returning_to_front_preserves_an_object_id_above_u64() {
    let mut request = scenario("transforming instant preserves field identity");
    let id = json!(1u128 << 96);
    request["faces"][0]["printed"]["id"] = id.clone();
    request["faces"][0]["printed"]["orientation"] = json!("back");
    request["actions"][1]["cast"]["target"] = id.clone();
    request["nextObjectId"] = json!((1u128 << 96) + 1);

    let response = replay(&request, 0);

    let field = response["state"]["battle"]["field"]["printed"]
        .as_array()
        .unwrap();
    assert_eq!(
        field.iter().find(|p| p["object"] == id).unwrap()["characteristics"]["name"],
        "Front"
    );
    assert!(response["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"]["transformed"]["object"] == id));
}

#[test]
fn turn_up_requires_exact_payment_even_above_u64() {
    let mut request = scenario("special action revealed with same ID");
    let id = json!(1u128 << 96);
    let required = json!(1u128 << 80);
    request["faces"][0]["printed"]["id"] = id.clone();
    request["nextObjectId"] = json!((1u128 << 96) + 1);
    request["actions"][1]["turnFaceUp"]["object"] = id.clone();
    request["faces"][0]["turnUpCost"]["required"]["green"] = required.clone();
    request["mana"][0]["available"]["green"] = json!((1u128 << 80) + 3);
    request["actions"][1]["turnFaceUp"]["payment"]["green"] = required;

    let response = replay(&request, 0);

    assert_eq!(response["state"]["mana"][0]["available"]["green"], 3);
    let field = response["state"]["battle"]["field"]["printed"]
        .as_array()
        .unwrap();
    assert_eq!(
        field.iter().find(|p| p["object"] == id).unwrap()["characteristics"]["name"],
        "Hidden creature"
    );
    assert!(response["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"]["turnedUp"]["object"] == id));

    request["actions"][1]["turnFaceUp"]["payment"]["green"] = json!((1u128 << 80) + 1);
    let rejected = replay(&request, 1);
    assert_eq!(rejected["code"], "illegal_action");
    assert_eq!(rejected["message"], "Casting");
}
