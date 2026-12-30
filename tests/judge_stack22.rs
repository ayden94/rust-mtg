mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let req = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    serde_json::to_writer(child.stdin.take().unwrap(), &req).unwrap();
    let result = child.wait_with_output().unwrap();
    let out = ruling::response(&result.stdout);
    assert_eq!(
        result.status.success(),
        !matches!(
            out["status"].as_str(),
            Some("illegal" | "invalidRequest" | "invalidState")
        ),
        "{out}"
    );
    out
}

fn fixture() -> Value {
    json!({"turn":2,"active":0,"priority":0,"players":[{"life":20},{"life":20}],"nextId":9,
        "objects":[{"id":1,"owner":0,"controller":0,"card":1,"zone":"battlefield","front":{
            "types":["artifact"],"abilities":[{"cost":{"life":2},"targetKind":"player","minTargets":1,"maxTargets":1,
            "effects":[{"type":"change","subject":{"target":0},"kind":"gainLife","amount":3}]}]}}]})
}

fn counter(index: usize, source: u64) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[{"type":"counterAbility","index":index,"source":source}]}})
}

#[test]
fn cancelling_one_activation_never_refunds_either_cost_or_moves_the_source() {
    let activate = |seat| json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{"targets":[{"player":seat}]}}});
    let before = run(&fixture(), json!([activate(0), activate(1)]));
    assert_eq!(before["state"]["players"][0]["life"], 16, "{before}");
    for i in [0, 1] {
        let pending = run(&before["state"], json!([counter(i, 1)]));
        assert_eq!(
            pending["state"]["stack"].as_array().unwrap().len(),
            1,
            "{pending}"
        );
        assert_eq!(pending["state"]["players"][0]["life"], 16);
        assert_eq!(pending["state"]["objects"][0]["id"], 1);
        assert_eq!(pending["events"][0]["event"], "counteredAbility");
        let pass = |seat| json!({"actor":seat,"action":{"type":"pass"}});

        let out = run(&pending["state"], json!([pass(0), pass(1)]));

        assert_eq!(
            out["state"]["players"][0]["life"],
            if i == 0 { 19 } else { 16 }
        );
        assert_eq!(
            out["state"]["players"][1]["life"],
            if i == 0 { 20 } else { 23 }
        );
    }
}

#[test]
fn a_stale_index_or_source_and_a_spell_slot_do_not_remove_any_frame() {
    let mut state = fixture();
    state["objects"].as_array_mut().unwrap().push(json!({"id":2,"card":2,"owner":0,"zone":"hand","front":{"types":["instant"],"spell":{"cost":{}}}}));
    let pending = run(
        &state,
        json!([{"actor":0,"action":{"type":"cast","card":2,"proposal":{}}}]),
    );
    assert_eq!(pending["status"], "applied");
    for (index, source) in [(0, 9), (0, 1), (1, 9), (usize::MAX, 1)] {
        let out = run(&pending["state"], json!([counter(index, source)]));
        assert_eq!(out["reason"], "missingAbility", "{out}");
        assert_eq!(out["committed"], 0);
        assert_eq!(out["state"], pending["state"]);
        assert_eq!(out["events"], json!([]));
    }
}
