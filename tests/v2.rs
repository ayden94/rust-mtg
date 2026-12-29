use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(request: &Value) -> (i32, Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch v2 CLI");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(request.to_string().as_bytes())
        .expect("write request");
    let output = child.wait_with_output().expect("read response");
    assert!(output.stderr.is_empty());
    (
        output.status.code().expect("exit code"),
        serde_json::from_slice(&output.stdout).expect("JSON response"),
    )
}

fn object(id: u64, owner: &str, zone: Value, controller: Value) -> Value {
    json!({"id":id,"card":{
        "id":100 + id,"definitionId":"fixture","owner":owner,
        "characteristics":{"name":"Piece","colors":[],"colorIndicator":[],"supertypes":[],
            "cardTypes":["Creature"],"subtypes":[],"abilityRefs":[], "power":2,"toughness":2}},
        "zone":zone,"controller":controller,"counters":[{"kind":"mark","amount":2}]})
}

fn state() -> Value {
    json!({"life":{"playerOneLife":20,"playerTwoLife":19},"nextObjectId":9,"objects":[
        object(1,"p1",json!({"type":"library","player":"p1"}),Value::Null),
        object(2,"p2",json!({"type":"hand","player":"p2"}),Value::Null),
        object(3,"p1",json!({"type":"library","player":"p1"}),Value::Null),
        object(4,"p2",json!({"type":"battlefield"}),json!("p1"))
    ]})
}

fn move_card() -> Value {
    json!({"type":"move","source":4,"destination":{"type":"graveyard","player":"p2"},
        "placement":"top","controller":null})
}

#[test]
fn move_changes_current_identity_but_preserves_the_physical_card() {
    let (exit, response) =
        run(&json!({"version":2,"operation":"step","state":state(),"action":move_card()}));
    assert_eq!(exit, 0);
    assert_eq!(response["state"]["nextObjectId"], 10);
    let moved = &response["state"]["objects"][0];
    assert_eq!(moved["id"], 9);
    assert_eq!(moved["card"]["id"], 104);
    assert_eq!(moved["counters"], json!([]));
    assert!(moved["controller"].is_null());
    assert_eq!(response["events"][0]["oldId"], 4);
}

#[test]
fn move_reuses_the_returned_snapshot_across_the_u64_boundary() {
    let mut initial = state();
    initial["nextObjectId"] = json!(u64::MAX);
    let (exit, first) =
        run(&json!({"version":2,"operation":"step","state":initial,"action":move_card()}));
    assert_eq!(exit, 0);
    let next = json!({"version":2,"operation":"step","state":first["state"],
        "action":{"type":"move","source":u64::MAX,"destination":{"type":"hand","player":"p2"},
        "placement":"top","controller":null}});

    let (exit, second) = run(&next);

    assert_eq!(exit, 0, "{second}");
    assert_eq!(second["events"][0]["newId"], json!(1_u128 << 64));
    assert_eq!(second["state"]["nextObjectId"], json!((1_u128 << 64) + 1));
    assert_eq!(second["state"]["objects"][0]["card"]["id"], 104);
}

#[test]
fn replay_rejects_a_stale_id_without_a_partial_state() {
    let (exit, response) = run(&json!({"version":2,"operation":"replay","state":state(),
        "actions":[move_card(),move_card()]}));
    assert_eq!(exit, 1);
    assert_eq!(response["code"], "object_not_found");
    assert_eq!(response["actionIndex"], 1);
    assert!(response.get("state").is_none());
}

#[test]
fn recorded_shuffle_checks_membership_and_preserves_the_other_zones() {
    let request = |order| {
        json!({"version":2,"operation":"step","state":state(),
        "action":{"type":"shuffle","player":"p1","order":order}})
    };
    let (exit, response) = run(&request([3, 1]));
    assert_eq!(exit, 0);
    let ids: Vec<_> = response["state"]["objects"]
        .as_array()
        .expect("objects")
        .iter()
        .map(|object| object["id"].clone())
        .collect();
    assert_eq!(ids, [json!(3), json!(1), json!(2), json!(4)]);
    let (exit, response) = run(&request([3, 2]));
    assert_eq!(exit, 1);
    assert_eq!(response["code"], "invalid_shuffle");
}

#[test]
fn view_omits_hidden_objects_and_physical_ids() {
    let (exit, response) =
        run(&json!({"version":2,"operation":"view","state":state(),"viewer":"p1"}));
    assert_eq!(exit, 0);
    let view = &response["view"];
    assert_eq!(view["playerOneLibrarySize"], 2);
    assert_eq!(view["playerTwoHandSize"], 1);
    let [object] = view["visibleObjects"]
        .as_array()
        .expect("objects")
        .as_slice()
    else {
        panic!("only the battlefield object is public to p1");
    };
    assert_eq!(object["id"], 4);
    assert!(object.get("card").is_none());
    assert!(object.get("cardId").is_none());
}
