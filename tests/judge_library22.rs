mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn cli(input: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let output = child.wait_with_output().unwrap();
    let report = ruling::response(&output.stdout);
    assert_eq!(report["status"], status, "{report}");
    assert_eq!(output.status.code(), Some(i32::from(status == "illegal")));
    report
}

fn run(state: &Value, actions: Value, status: &str) -> Value {
    cli(
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
        status,
    )
}

fn game() -> Value {
    json!({"active":0,"priority":0,"turn":2,"nextId":100,
        "players":[{"life":20,"mana":[0,0,0,0,0,2]},{"life":20}],
        "objects":[{"id":1,"card":11,"owner":0,"zone":"library","modal":true,
        "front":{"name":"Private spell","types":["sorcery"],"spell":{"cost":{}}},
        "back":{"name":"Shore","types":["land"]}}]})
}

fn apply(effects: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects}})
}

fn mill() -> Value {
    json!({"type":"lib22","instruction":{"kind":"mill","subject":"controller",
        "count":1,"destination":"exile","follow":"permitCast"}})
}

#[test]
fn milled_modal_card_allows_front_cast_but_not_land_without_play_grant() {
    let out = run(&game(), json!([apply(json!([mill()]))]), "applied");
    let state = &out["state"];
    let play = json!({"actor":0,"action":{"type":"play","card":100,"proposal":{"backFace":true}}});
    let cast = json!({"actor":0,"action":{"type":"play","card":100}});

    let denied = run(state, json!([play]), "illegal");
    let spell = run(state, json!([cast]), "applied");
    let mut allowed = state.clone();
    allowed["permissions"][0]["play"] = json!(true);
    let land = run(&allowed, json!([play]), "applied");

    assert_eq!(denied["reason"], "landWindow");
    assert_eq!(denied["state"], *state);
    assert_eq!(denied["events"], json!([]));
    assert_eq!(spell["state"]["stack"][0]["spell"], true);
    assert_eq!(land["evaluated"][0]["front"]["name"], "Shore");
    assert_eq!(land["state"]["players"][0]["landsPlayed"], 1);
}

#[test]
fn simultaneous_shuffle_retires_reveal_once_and_hides_the_new_identity() {
    let mut state = game();
    state["objects"].as_array_mut().unwrap().push(json!({
        "id":2,"card":12,"owner":0,"zone":"library","front":{"name":"Other"}}));
    let shuffle = json!({"type":"lib22","instruction":{"kind":"shuffle",
        "subject":"controller","permutations":[[1,0],[0,1]]}});
    let reveal = json!({"type":"choices22","instruction":{"kind":"reveal",
        "card":{"object":1},"during":[shuffle]}});

    let out = run(&state, json!([apply(json!([reveal]))]), "applied");

    let events = out["events"].as_array().unwrap();
    let count = |name: &str| events.iter().filter(|e| e["event"] == name).count();
    assert_eq!(count("shuffle"), 2);
    assert_eq!(count("revealEndedByReorder"), 1);
    assert_eq!(out["state"]["objects"][1]["card"], 11);
    assert_eq!(out["state"]["objects"][1]["id"], 100);
    for viewer in [0, 1] {
        let view = cli(
            json!({"version":8,"operation":"view","state":out["state"],"viewer":viewer}),
            "applied",
        );
        assert!(!view.to_string().contains("Private spell"));
        assert!(!view.to_string().contains("Shore"));
    }
}

#[test]
fn selective_counter_keeps_cost_and_only_surviving_activation_mills() {
    let mut state = game();
    state["objects"].as_array_mut().unwrap().extend([
        json!({"id":2,"card":12,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"types":["artifact"],"abilities":[{"cost":{"life":2},
            "minTargets":1,"maxTargets":1,"targetKind":"creature","effects":[mill()]}]}}),
        json!({"id":3,"card":13,"owner":1,"controller":1,"zone":"battlefield",
            "front":{"types":["creature"],"power":2,"toughness":2,"keywords":["wardTwo"]}}),
    ]);
    let activate = json!({"actor":0,"action":{"type":"activate","source":2,"ability":0,
        "proposal":{"targets":[{"object":3}]}}});
    let pending = run(&state, json!([activate]), "applied");
    let counter = |index, source| json!({"type":"counterAbility","index":index,"source":source});
    let pass = |actor| json!({"actor":actor,"action":{"type":"pass"}});
    let before = &pending["state"];

    let stale = run(
        before,
        json!([apply(json!([counter(0, 3), counter(1, 2)]))]),
        "illegal",
    );
    assert_eq!(stale["reason"], "missingAbility");
    assert_eq!(stale["events"], json!([]));
    assert_eq!(stale["state"], *before);
    for (index, source, zone) in [(0, 3, "exile"), (1, 2, "library")] {
        let out = run(
            before,
            json!([apply(json!([counter(index, source)])), pass(0), pass(1)]),
            "applied",
        );

        let after = &out["state"];
        assert_eq!(after["stack"], json!([]));
        assert_eq!(after["players"][0]["life"], 18);
        assert_eq!(after["players"][0]["mana"][5], 2);
        let cards = after["objects"].as_array().unwrap();
        assert_eq!(
            cards.iter().find(|o| o["card"] == 11).unwrap()["zone"],
            zone
        );
    }
}
