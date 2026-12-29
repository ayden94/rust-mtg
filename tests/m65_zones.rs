use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(request: Value, expected_exit: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch CLI");
    serde_json::to_writer(child.stdin.take().expect("stdin"), &request).expect("write request");
    let output = child.wait_with_output().expect("response");
    assert!(output.stderr.is_empty());
    let response = serde_json::from_slice(&output.stdout).expect("JSON response");
    assert_eq!(output.status.code(), Some(expected_exit), "{response}");
    response
}

fn mixed_zones() -> Value {
    let cases: Vec<Value> =
        serde_json::from_str(include_str!("../conformance/m1-differential.json"))
            .expect("zone fixtures");
    let mut state = cases
        .into_iter()
        .find(|case| case["label"] == "view p1")
        .expect("mixed zones")["request"]["state"]
        .take();
    state["nextObjectId"] = json!(u128::MAX);
    state["objects"][3]["card"]["id"] = json!(u128::MAX);
    state
}

fn bottom() -> Value {
    json!({"type":"move","source":4,"placement":"bottom","controller":null,
        "destination":{"type":"library","player":"p1"}})
}

fn shuffle(order: Value) -> Value {
    json!({"type":"shuffle","player":"p1","order":order})
}

#[test]
fn replay_bottom_then_shuffle_then_draw_preserves_card_across_an_unbounded_carry() {
    let state = mixed_zones();
    let draw = json!({"type":"move","source":u128::MAX,"placement":"top","controller":null,
        "destination":{"type":"hand","player":"p1"}});
    let request = json!({"version":2,"operation":"replay","state":state,
        "actions":[bottom(),shuffle(json!([3,u128::MAX,1])),draw]});

    let response = run(request, 0);

    let after = &response["state"];
    let objects = &after["objects"];
    assert_eq!(after["life"], state["life"]);
    assert_eq!(
        after["nextObjectId"].to_string(),
        "340282366920938463463374607431768211457"
    );
    assert_eq!(
        objects[0]["id"].to_string(),
        "340282366920938463463374607431768211456"
    );
    assert_eq!(objects[0]["card"], state["objects"][3]["card"]);
    assert_eq!(objects[0]["counters"], json!([]));
    for (dest, src) in [(1, 2), (2, 0), (3, 1), (4, 4)] {
        assert_eq!(objects[dest], state["objects"][src]);
    }
    assert_eq!(response["events"][0]["newId"], json!(u128::MAX));
    assert_eq!(
        response["events"][1],
        json!({"type":"shuffled","player":"p1","order":[3,u128::MAX,1]})
    );
    assert_eq!(response["events"][2]["newId"], objects[0]["id"]);
}

#[test]
fn replay_bad_recorded_order_returns_only_the_first_failure() {
    for order in [
        json!([1, 3]),
        json!([3, 1, 3]),
        json!([1, 3, 2]),
        json!([3, 1, 4]),
    ] {
        let request = json!({"version":2,"operation":"replay","state":mixed_zones(),
            "actions":[bottom(),shuffle(json!([3,1,u128::MAX])),shuffle(order),bottom()]});

        let response = run(request, 1);

        assert_eq!(response["code"], "invalid_shuffle");
        assert_eq!(response["actionIndex"], 2);
        assert!(response.get("state").is_none() && response.get("events").is_none());
    }
}

#[test]
fn view_after_bottom_move_hides_both_libraries_and_the_other_hand() {
    let mut initial = mixed_zones();
    let objects = initial["objects"].as_array_mut().expect("objects");
    let mut library = objects[1].clone();
    library["id"] = json!(6);
    library["card"]["id"] = json!(106);
    library["zone"]["type"] = json!("library");
    let mut hand = objects[3].clone();
    hand["id"] = json!(7);
    hand["card"]["id"] = json!(107);
    objects.extend([library, hand]);
    let state = run(
        json!({"version":2,"operation":"step","state":initial,"action":bottom()}),
        0,
    );
    assert_eq!(state["state"]["objects"][6]["id"], json!(u128::MAX));

    let response = run(
        json!({"version":2,"operation":"view","viewer":"p2","state":state["state"]}),
        0,
    );

    let view = &response["view"];
    assert_eq!(view["playerOneLibrarySize"], 3);
    assert_eq!(view["playerTwoLibrarySize"], 1);
    assert_eq!(view["playerOneHandSize"], 1);
    assert_eq!(view["playerTwoHandSize"], 1);
    let visible = view["visibleObjects"].as_array().expect("visible objects");
    assert_eq!(visible.len(), 2);
    assert_eq!(visible[0]["id"], 2);
    assert_eq!(visible[1]["id"], 5);
    assert!(visible
        .iter()
        .all(|o| o.get("cardId").is_none() && o.get("card").is_none()));
}
