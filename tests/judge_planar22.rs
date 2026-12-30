mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actor: u8, action: Value, fuel: u64, code: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(
        child.stdin.take().unwrap(),
        &json!({"version":8,"operation":"variant",
        "state":state,"actions":[{"actor":actor,"action":action}],"fuel":fuel}),
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    let report = ruling::response(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{report}");
    report
}

fn card(id: u64, kind: &str) -> Value {
    json!({"id":id,"cardType":kind,"name":format!("card-{id}")})
}

fn state(format: Value) -> Value {
    json!({"format":format,"game":{"players":[{"life":20},{"life":20},{"life":20}],
        "active":0,"priority":0,"turn":2,"nextId":1,"objects":[]}})
}

fn planes() -> Value {
    let mut decks: Vec<Vec<_>> = (0..3)
        .map(|i| (1..=10).map(|n| card(10 * i + n, "plane")).collect())
        .collect();
    let a = decks[0].remove(0);
    let b = decks[1].remove(0);
    let mut c = decks[0].remove(0);
    c["cardType"] = json!("phenomenon");
    decks[0][0]["cardType"] = json!("phenomenon");
    state(json!({"kind":"planechase","communal":false,"decks":decks,
        "exposed":{"deck":0,"card":a},"additionalExposed":[{"deck":1,"card":b},{"deck":0,"card":c}]}))
}

#[test]
fn walk_bottoms_all_origins_before_one_encounter() {
    let s = planes();
    let held = run(
        &s,
        0,
        json!({"kind":"checkPhenomenon","card":2,"sourceTriggerLive":true}),
        1,
        0,
    );
    assert_eq!(held["events"][0]["event"], "phenomenonRemains");
    let result = run(
        &held["state"],
        0,
        json!({"kind":"checkPhenomenon","card":2,"sourceTriggerLive":false}),
        1,
        0,
    );
    let fmt = &result["state"]["format"];
    assert_eq!(result["events"].as_array().unwrap().len(), 2);
    assert_eq!(result["events"][0]["details"]["from"], json!([1, 11, 2]));
    assert_eq!(
        result["events"][0]["details"]["away"][2]["card"]["cardType"],
        "phenomenon"
    );
    assert_eq!(result["events"][1]["event"], "encounter");
    assert_eq!(fmt["exposed"]["card"]["id"], 3);
    assert!(fmt.get("additionalExposed").is_none());
    assert_eq!(fmt["decks"][0][7]["id"], 1);
    assert_eq!(fmt["decks"][0][8]["id"], 2);
    assert_eq!(fmt["decks"][1][9]["id"], 11);
}

#[test]
fn departure_walk_loses_only_departed_cards_and_preserves_other_planes() {
    let mut s = planes();
    s["game"]["players"][0]["lost"] = json!(true);
    s["game"]["priority"] = json!(1);
    s["format"]["walkTrigger"] = json!(1);
    let blocked = run(&s, 1, json!({"kind":"effectWalk"}), 1, 1);
    assert_eq!(blocked["rule"], "901.10");
    let done = run(&s, 1, json!({"kind":"ownerLeft"}), 1, 0);
    let fmt = &done["state"]["format"];
    assert_eq!(fmt["decks"][0], json!([]));
    assert_eq!(fmt["walkTrigger"], Value::Null);
    assert_eq!(fmt["additionalExposed"][0]["card"]["id"], 11);
    assert_eq!(done["events"][0]["details"]["from"], json!([1, 2]));
    assert_eq!(done["events"][0]["details"]["to"], 12);
    let resumed = run(&done["state"], 1, json!({"kind":"resumeExternal"}), 1, 0);
    assert_eq!(resumed["status"], "applied");
}

fn schemes() -> Value {
    let deck: Vec<_> = (1..=19)
        .map(|i| card(i, if i == 3 { "ongoingScheme" } else { "scheme" }))
        .collect();
    state(
        json!({"kind":"archenemy","archenemy":1,"deck":deck,"detached":[card(20,"ongoingScheme")]}),
    )
}

#[test]
fn multiple_motion_rechecks_top_and_orientation_for_every_scheme() {
    let s = schemes();
    let result = run(
        &s,
        1,
        json!({"kind":"setInMotion","cards":[null,3,3,20,20,null,null]}),
        8,
        0,
    );
    let seen: Vec<_> = result["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| {
            assert_eq!(event["event"], "schemeSetInMotion");
            let e = &event["details"];
            (
                e["card"].as_u64().unwrap(),
                e["movedOffTop"].as_bool().unwrap(),
                e["turnedFaceUp"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [
            (1, true, true),
            (3, false, true),
            (3, false, false),
            (20, false, true),
            (20, false, false),
            (2, true, true),
            (3, true, false)
        ]
    );
    assert_eq!(result["state"]["format"]["deck"][0]["id"], 4);
    assert_eq!(result["state"]["externalCheckpoint"], true);
    assert_eq!(result["state"]["format"]["lastEntry"], 0);
}

#[test]
fn scheme_batch_rolls_back_on_late_bad_card_or_short_fuel() {
    let s = schemes();
    for (cards, fuel, code, status) in [
        (json!([null, 99]), 3, 1, "illegal"),
        (json!([null, null]), 2, 0, "suspended"),
    ] {
        let r = run(
            &s,
            1,
            json!({"kind":"setInMotion","cards":cards}),
            fuel,
            code,
        );
        assert_eq!(r["status"], status);
        assert_eq!(r["events"], json!([]));
        assert_eq!(r["state"]["format"]["deck"], s["format"]["deck"]);
        assert_eq!(r["remainingFuel"], 0);
    }
}

#[test]
fn only_face_up_ongoing_scheme_is_abandoned_to_owners_bottom() {
    let s = schemes();
    let set = run(&s, 1, json!({"kind":"setInMotion","cards":[null,3]}), 3, 0);
    let ready = run(&set["state"], 0, json!({"kind":"resumeExternal"}), 1, 0);
    for id in [1, 20] {
        let denied = run(
            &ready["state"],
            0,
            json!({"kind":"abandon","card":id}),
            1,
            1,
        );
        assert_eq!(denied["rule"], "701.33a");
    }
    let done = run(&ready["state"], 0, json!({"kind":"abandon","card":3}), 1, 0);
    assert_eq!(done["state"]["format"]["deck"][17]["id"], 3);
    assert!(done["state"]["format"].get("faceUpInDeck").is_none());
}

#[test]
fn format_and_controller_restrictions_do_not_consume_cards() {
    for (s, actor, action, rule) in [
        (planes(), 1, json!({"kind":"effectWalk"}), "701.31a"),
        (schemes(), 1, json!({"kind":"effectWalk"}), "701.31a"),
        (
            planes(),
            0,
            json!({"kind":"setInMotion","cards":[null]}),
            "701.32a",
        ),
        (
            schemes(),
            0,
            json!({"kind":"setInMotion","cards":[null]}),
            "701.32a",
        ),
        (planes(), 0, json!({"kind":"abandon","card":1}), "701.33a"),
    ] {
        let r = run(&s, actor, action, 2, 1);
        assert_eq!(r["rule"], rule);
        assert_eq!(r["committed"], 0);
        assert_eq!(r["events"], json!([]));
    }
}
