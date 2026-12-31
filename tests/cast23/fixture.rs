use serde_json::{json, Value};
use std::process::{Command, Stdio};

pub(super) fn board(objects: Vec<Value>) -> Value {
    json!({"turn":3,"active":0,"priority":0,"players":[{"life":20},{"life":20}],"nextId":20,"objects":objects})
}
pub(super) fn spell(id: u64, keywords: Value) -> Value {
    json!({"id":id,"card":id,"owner":0,"zone":"hand","front":{"name":format!("Spell{id}"),"types":["instant"],"cast23":keywords,"spell":{"cost":{},"effects":[{"type":"change","subject":"controller","kind":"gainLife","amount":2}]}}})
}
pub(super) fn creature(id: u64, keywords: Value) -> Value {
    json!({"id":id,"card":id,"owner":0,"controller":0,"zone":"battlefield","front":{"types":["creature"],"cast23":keywords,"colors":[4],"power":2,"toughness":2}})
}
pub(super) fn request(state: &Value, actions: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(
        child.stdin.take().unwrap(),
        &json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
    )
    .unwrap();
    let result = child.wait_with_output().unwrap();
    let out = super::ruling::response(&result.stdout);
    assert_eq!(
        result.status.success(),
        !matches!(
            out["status"].as_str(),
            Some("illegal" | "invalidState" | "invalidRequest")
        ),
        "{out}"
    );
    out
}
pub(super) fn run(state: &Value, actions: Value) -> Value {
    let out = request(state, actions);
    assert_eq!(out["status"], "applied", "{out}");
    out["state"].clone()
}
pub(super) fn cast(id: u64, p: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":id,"proposal":p}})
}
pub(super) fn pass(actor: u8, choices: Value) -> Value {
    json!({"actor":actor,"choices":choices,"action":{"type":"pass"}})
}
pub(super) fn resolve(s: &Value, choices: Value) -> Value {
    run(s, json!([pass(0, json!([])), pass(1, choices)]))
}
pub(super) fn start(k: Value) -> Value {
    run(&board(vec![spell(1, k)]), json!([cast(1, json!({}))]))
}
pub(super) fn by_card(s: &Value, id: u64) -> &Value {
    s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == id)
        .unwrap()
}
