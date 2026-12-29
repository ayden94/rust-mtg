mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(input: &Value, expected: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), input).unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = ruling::response(&output.stdout);
    assert_eq!(response["version"], 8);
    assert_eq!(response["status"], expected, "{response}");
    let error = matches!(expected, "illegal" | "invalidState" | "invalidRequest");
    assert_eq!(output.status.code(), Some(i32::from(error)));
    response
}

fn violation(response: &Value, rule: &str) -> bool {
    response["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "violation" && e["rules"].as_array().unwrap().contains(&json!(rule)))
}

fn card(name: &str, count: u64) -> Value {
    json!({"printings":[{"englishName":name,"main":count,"sideboard":0}],
        "types":["creature"],"traditional":true,"legality":"legal","copies":"standard"})
}

fn plains(count: u64) -> Value {
    json!({"printings":[{"englishName":"Snow-Covered Plains","main":count,"sideboard":0}],
        "types":["land"],"basic":true,"snow":true,"traditional":true,"legality":"legal",
        "copies":"standard","identity":[],"basicLandTypes":["Plains"],"produces":[0]})
}

fn deck(format: &str, cards: Vec<Value>) -> Value {
    json!({"version":8,"operation":"deck","format":format,"policy":"legal","cards":cards})
}

fn partner(name: &str, color: u8) -> Value {
    let mut captain = card(name, 1);
    captain["identity"] = json!([color]);
    captain["commander"] = json!({"legendary":true,"vehicle":false,"spacecraft":false,
        "canBeCommander":false,"partner":"partner"});
    captain
}

#[test]
fn constructed_combines_translations_aliases_and_sideboard() {
    let mut spell = card("First Name", 2);
    spell["printings"] = json!([
        {"englishName":"First Name","main":2,"sideboard":0},
        {"englishName":"First Name","printedName":"Premier nom","main":2,"sideboard":0},
        {"englishName":"Equivalent Name","main":0,"sideboard":1}
    ]);
    let input = deck("constructed", vec![plains(56), spell]);

    let output = run(&input, "illegal");

    assert!(violation(&output, "100.2a"));
    assert_eq!(output["main"], 60);
    assert_eq!(output["sideboard"], 1);
}

#[test]
fn constructed_exempts_basic_snow_but_not_snow_with_a_basic_type() {
    let mut land = plains(5);
    land["basic"] = json!(false);
    land["printings"][0]["englishName"] = json!("Glacial Floodplain");
    land["basicLandTypes"] = json!(["Plains", "Island"]);
    land["produces"] = json!([0, 1]);
    let input = deck("constructed", vec![plains(60), land]);

    let output = run(&input, "illegal");

    assert!(violation(&output, "100.2a"));
    assert_eq!(output["events"][1]["details"]["card"], 1);
}

#[test]
fn constructed_checks_sideboard_and_main_independently() {
    let mut land = plains(59);
    land["printings"][0]["sideboard"] = json!(16);

    let output = run(&deck("constructed", vec![land]), "illegal");

    assert!(violation(&output, "100.2a"));
    assert!(violation(&output, "100.4a"));
}

#[test]
fn alternate_limit_does_not_override_format_restrictions() {
    let mut dwarves = card("Seven Dwarves", 7);
    dwarves["copies"] = json!({"atMost":7});
    let mut input = deck("constructed", vec![plains(53), dwarves]);
    run(&input, "applied");
    input["cards"][1]["printings"][0]["main"] = json!(8);
    assert!(violation(&run(&input, "illegal"), "113.6n"));
    input["cards"][1]["copies"] = json!("unlimited");
    input["cards"][1]["legality"] = json!("restricted");

    let output = run(&input, "illegal");

    assert!(violation(&output, "113.6n"));
}

#[test]
fn limited_allocates_the_entire_individual_pool_without_four_copy_cap() {
    let mut land = plains(34);
    land["pool"] = json!(34);
    let mut bears = card("Grizzly Bears", 6);
    bears["pool"] = json!(8);
    bears["printings"][0]["sideboard"] = json!(2);
    let mut input = deck("limited", vec![land, bears]);
    run(&input, "applied");
    input["cards"][1]["pool"] = json!(7);

    let output = run(&input, "illegal");

    assert!(violation(&output, "100.2b"));
}

#[test]
fn commander_partners_count_in_hundred_and_combine_identities() {
    let input = deck(
        "commander",
        vec![plains(98), partner("North", 1), partner("South", 0)],
    );

    let output = run(&input, "applied");

    let zone = output["events"].as_array().unwrap().last().unwrap();
    assert_eq!(zone["event"], "commandZone");
    assert_eq!(zone["details"], json!({"cards":[1,2],"identity":[0,1]}));
}

#[test]
fn commander_rejects_incompatible_partner_variants() {
    let mut second = partner("South", 0);
    second["commander"]["partner"] = json!("friendsForever");
    let input = deck("commander", vec![plains(98), partner("North", 1), second]);

    let output = run(&input, "illegal");

    assert!(violation(&output, "702.124f"));
}

#[test]
fn commander_checks_singleton_identity_production_and_absent_sideboard() {
    let mut bears = card("Grizzly Bears", 2);
    bears["identity"] = json!([4]);
    let mut land = plains(97);
    land["printings"][0]["sideboard"] = json!(1);
    let input = deck("commander", vec![land, bears, partner("Captain", 1)]);

    let output = run(&input, "illegal");

    for rule in ["903.5b", "903.5c", "903.5d", "903.5f"] {
        assert!(violation(&output, rule));
    }
}

#[test]
fn deck_does_not_infer_format_or_card_legality() {
    let mut input = deck("constructed", vec![plains(60)]);
    input["policy"] = Value::Null;
    assert_eq!(run(&input, "indeterminate")["verdict"], "unknown");
    input["policy"] = json!("legal");
    input["cards"][0]["legality"] = json!("external");
    assert_eq!(run(&input, "unsupported")["verdict"], "external");
    input["cards"][0]["legality"] = json!("banned");

    let output = run(&input, "illegal");

    assert!(violation(&output, "100.6"));
}

#[test]
fn deck_rejects_overlapping_classes_unknown_fields_and_unrepresentable_counts() {
    let mut input = deck("constructed", vec![plains(60), plains(1)]);
    run(&input, "invalidState");
    input["cards"][1]["bogus"] = json!(true);
    run(&input, "invalidRequest");
    let overflow = deck("constructed", vec![plains(u64::MAX), card("Extra", 1)]);

    let output = run(&overflow, "suspended");

    assert!(output.get("verdict").is_none());
}
