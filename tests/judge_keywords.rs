mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn game() -> Value {
    json!({"players":[{"life":20,"mana":[2,0,0,0,0,0]},{"life":20}],
    "active":0,"priority":0,"turn":2,"nextId":100,"objects":[
        {"id":1,"card":11,"owner":0,"zone":"library",
            "front":{"types":["instant"]},"back":{"types":["land"]}},
        {"id":2,"card":12,"owner":1,"zone":"library","front":{"types":["land"]}},
        {"id":3,"card":13,"owner":0,"zone":"library","front":{"types":["land"]}},
        {"id":4,"card":14,"owner":0,"zone":"library","front":{"types":["artifact"]}}
    ]})
}

fn apply(instruction: Value, choices: &[usize]) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"apply",
        "effects":[{"type":"special","instruction":instruction}]}})
}

fn run(state: Value, actions: Vec<Value>, expected: &str) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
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
    let result = child.wait_with_output().unwrap();
    let out: Value = ruling::response(&result.stdout);
    assert_eq!(out["status"], expected, "{out}");
    assert_eq!(result.status.code(), Some(i32::from(expected == "illegal")));
    out
}

fn ids(out: &Value) -> Vec<u64> {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_u64().unwrap())
        .collect()
}

fn event<'a>(out: &'a Value, name: &str) -> &'a Value {
    out["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["event"] == name)
        .unwrap()
}

#[test]
fn top_exposure_limits_cards_to_the_specified_library_without_moving_them() {
    let look = json!({"kind":"lookTop","subject":{"player":1},"count":8});
    let reveal = json!({"kind":"revealTop","subject":"controller","count":2});

    let out = run(
        game(),
        vec![apply(look, &[]), apply(reveal, &[])],
        "applied",
    );

    assert_eq!(
        event(&out, "lookTop")["details"],
        json!({"viewer":1,"objects":[2]})
    );
    assert_eq!(event(&out, "reveal")["details"]["objects"], json!([1, 3]));
    assert_eq!(ids(&out), [1, 2, 3, 4]);
}

#[test]
fn reorder_replays_partial_choices_and_leaves_foreign_slots_untouched() {
    let order = json!({"kind":"reorderTop","subject":"controller","count":3});

    let pending = run(game(), vec![apply(order.clone(), &[2])], "choiceRequired");
    let out = run(game(), vec![apply(order, &[2, 1])], "applied");

    assert_eq!(pending["options"], json!([1, 3]));
    assert_eq!(ids(&pending), [1, 2, 3, 4]);
    assert_eq!(pending["events"], json!([]));
    assert_eq!(ids(&out), [4, 2, 3, 1]);
    assert_eq!(out["state"]["nextId"], 100);
}

#[test]
fn typed_search_uses_front_faces_and_projects_shuffle_after_moving_the_card() {
    let search = json!({"kind":"search","subject":"controller","filter":{"type":"land"},
        "permutation":[2,1,0],"reveal":true});

    let pending = run(game(), vec![apply(search.clone(), &[])], "choiceRequired");
    let out = run(game(), vec![apply(search, &[1])], "applied");

    assert_eq!(pending["options"], json!([null, 3]));
    assert_eq!(event(&out, "reveal")["details"]["objects"], json!([3]));
    assert_eq!(ids(&out), [100, 4, 2, 1]);
    assert_eq!(out["state"]["objects"][0]["zone"], "hand");
    assert_eq!(out["state"]["objects"][0]["card"], 13);
    assert_eq!(out["state"]["players"][0]["draws"], 0);
}

#[test]
fn search_failure_still_shuffles_but_unrestricted_search_cannot_decline() {
    let mut search = json!({"kind":"search","subject":"controller","filter":{"type":"land"},
        "permutation":[1,2,0]});
    let decline = apply(search.clone(), &[0]);
    search["filter"] = json!("any");

    let out = run(game(), vec![decline], "applied");
    let pending = run(game(), vec![apply(search, &[])], "choiceRequired");

    assert_eq!(ids(&out), [3, 2, 4, 1]);
    assert_eq!(event(&out, "search")["details"]["found"], false);
    assert_eq!(pending["options"], json!([1, 3, 4]));
}

#[test]
fn malformed_shuffle_preserves_only_the_previously_committed_order() {
    for invalid in [json!([0, 0, 2]), json!([0, 1]), json!([0, 1, 3])] {
        let first = json!({"kind":"shuffle","subject":"controller","permutation":[2,0,1]});
        let second = json!({"kind":"shuffle","subject":"controller","permutation":invalid});

        let out = run(
            game(),
            vec![apply(first, &[]), apply(second, &[])],
            "illegal",
        );

        assert_eq!(ids(&out), [4, 2, 1, 3]);
        assert_eq!(out["committed"], 1);
        assert_eq!(out["rule"], "701.24a");
    }
}

#[test]
fn empty_and_singleton_libraries_still_record_shuffles() {
    for permutation in [json!([]), json!([0])] {
        let mut state = game();
        let count = permutation.as_array().unwrap().len();
        state["objects"].as_array_mut().unwrap().truncate(count);
        let shuffle = json!({"kind":"shuffle","subject":"controller","permutation":permutation});

        let out = run(state, vec![apply(shuffle, &[])], "applied");

        assert_eq!(event(&out, "shuffle")["details"]["count"], count);
    }
}

#[test]
fn investigate_and_food_create_activatable_tokens_that_pay_costs_and_resolve() {
    for (instruction, life, draws) in [
        (json!({"kind":"investigate","subject":"controller"}), 20, 1),
        (
            json!({"kind":"create","subject":"controller","token":"food"}),
            23,
            0,
        ),
    ] {
        let actions = vec![
            apply(instruction, &[]),
            json!({"actor":0,"action":{"type":"activate","source":100,"ability":0,
                "proposal":{"payment":[2,0,0,0,0,0]}}}),
            json!({"actor":0,"action":{"type":"pass"}}),
            json!({"actor":1,"action":{"type":"pass"}}),
        ];

        let out = run(game(), actions, "applied");

        let player = &out["state"]["players"][0];
        assert_eq!(player["life"], life);
        assert_eq!(player["draws"], draws);
        assert_eq!(player["mana"][0], 0);
        assert!(out["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["token"] == false));
    }
}

#[test]
fn treasure_without_an_immediate_sacrifice_mana_path_does_not_create_a_stub() {
    let create = json!({"kind":"create","subject":"controller","token":"treasure"});

    let out = run(game(), vec![apply(create, &[])], "unsupported");

    assert_eq!(out["rule"], "111.10a");
    assert_eq!(out["state"]["nextId"], 100);
}
