use num_bigint::BigUint;
use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn recipe(label: &str) -> Value {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../conformance/v6-conformance.json")).unwrap();
    cases
        .into_iter()
        .find(|case| case["label"] == label)
        .unwrap()["request"]
        .take()
}

fn replay(request: &Value) -> Value {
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
    assert_eq!(
        output.status.code(),
        Some(i32::from(response["status"] == "error"))
    );
    response
}

fn number(n: BigUint) -> Value {
    serde_json::from_str(&n.to_string()).unwrap()
}

fn wide() -> BigUint {
    BigUint::from(1u8) << 192usize
}

#[test]
fn face_up_borrows_across_six_words_and_preserves_other_lanes() {
    let mut request = recipe("special action revealed with same ID");
    let available = &mut request["mana"][0]["available"];
    available["green"] = number(wide());
    available["colorless"] = number(wide() + 9u8);

    let response = replay(&request);

    let left = &response["state"]["mana"][0]["available"];
    assert_eq!(left["green"], number(wide() - 1u8), "{response}");
    assert_eq!(left["colorless"], number(wide() + 9u8));
}

fn alternate_cast() -> Value {
    let mut request = recipe("alternate cast, snapshot on stack");
    let costs = &mut request["hands"][0]["costs"];
    let id = number(wide());
    costs["alternatives"][0]["id"] = id.clone();
    costs["alternatives"][0]["mana"]["generic"] = number(wide() - 1u8);
    let mut extra = costs["requiredAdditional"][0].clone();
    extra["required"]["green"] = json!(0);
    extra["required"]["black"] = json!(2);
    extra["generic"] = json!(3);
    costs["optionalAdditional"] = json!([{"id":id, "mana":extra}]);
    extra["required"]["black"] = json!(0);
    extra["required"]["red"] = json!(1);
    extra["generic"] = json!(2);
    costs["increases"] = json!([extra]);
    costs["genericReduction"] = json!(1);
    let cast = &mut request["actions"][1]["cast"];
    cast["selection"] = json!({"alternative":id, "additional":[id]});
    cast["payment"]["black"] = json!(2);
    cast["payment"]["red"] = json!(1);
    cast["payment"]["white"] = number(wide() + 3u8);
    request["mana"][0]["available"] = cast["payment"].clone();
    request["mana"][0]["available"]["white"] = number(wide() + 10u8);
    request
}

#[test]
fn alternate_additions_and_increase_carry_before_reduction() {
    let request = alternate_cast();

    let response = replay(&request);

    assert_eq!(
        response["state"]["mana"][0]["available"],
        json!({"white":7,"blue":0,"black":0,"red":0,"green":0,"colorless":0}),
        "{response}"
    );
}

#[test]
fn minimum_total_counts_required_lanes_after_saturating_reduction() {
    let mut request = alternate_cast();
    request["hands"][0]["costs"]["genericReduction"] = number(wide() + 20u8);
    request["hands"][0]["costs"]["minimumTotal"] = number(wide() + 10u8);
    request["actions"][1]["cast"]["payment"]["white"] = number(wide() + 6u8);

    let response = replay(&request);

    assert_eq!(
        response["state"]["mana"][0]["available"]["white"], 4,
        "{response}"
    );
}

#[test]
fn fully_funded_additions_require_distinct_selections() {
    let mut request = alternate_cast();
    let options = &mut request["hands"][0]["costs"]["optionalAdditional"];
    let mut second = options[0].clone();
    second["id"] = number(wide() + 1u8);
    *options = json!([options[0], second]);
    let cast = &mut request["actions"][1]["cast"];
    cast["selection"]["additional"] = json!([number(wide()), number(wide() + 1u8)]);
    cast["payment"]["black"] = json!(4);
    cast["payment"]["white"] = number(wide() + 6u8);
    request["mana"][0]["available"] = cast["payment"].clone();

    let accepted = replay(&request);
    assert_eq!(
        accepted["state"]["mana"][0]["available"],
        json!({"white":0,"blue":0,"black":0,"red":0,"green":0,"colorless":0}),
        "{accepted}"
    );

    request["actions"][1]["cast"]["selection"]["additional"][1] = number(wide());
    let rejected = replay(&request);
    assert_eq!(rejected["code"], "illegal_action", "{rejected}");
    assert_eq!(rejected["message"], "Casting");
}

#[test]
fn alternate_cast_rejects_wrong_total_wrong_lane_and_invalid_ids() {
    let mut wrong_lane = alternate_cast();
    wrong_lane["actions"][1]["cast"]["payment"]["red"] = json!(0);
    wrong_lane["actions"][1]["cast"]["payment"]["white"] = number(wide() + 4u8);
    let mut overpaid = alternate_cast();
    overpaid["actions"][1]["cast"]["payment"]["white"] = number(wide() + 4u8);
    let mut unavailable = alternate_cast();
    unavailable["mana"][0]["available"]["white"] = number(wide() - 1u8);
    let mut duplicate = alternate_cast();
    duplicate["actions"][1]["cast"]["selection"]["additional"] =
        json!([number(wide()), number(wide())]);
    let mut missing = alternate_cast();
    missing["actions"][1]["cast"]["selection"]["alternative"] = json!(0);
    let mut ambiguous = alternate_cast();
    let options = &mut ambiguous["hands"][0]["costs"]["alternatives"];
    *options = json!([options[0], options[0]]);

    for request in [
        wrong_lane,
        overpaid,
        unavailable,
        duplicate,
        missing,
        ambiguous,
    ] {
        let response = replay(&request);

        assert_eq!(response["code"], "illegal_action", "{response}");
        assert_eq!(response["message"], "Casting");
    }
}
