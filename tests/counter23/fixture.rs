use super::ruling;
use serde_json::{json, Value};
use std::process::{Command, Stdio};

pub fn run(state: &Value, actions: Value) -> Value {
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
    let output = child.wait_with_output().unwrap();
    let r = ruling::response(&output.stdout);
    assert_eq!(
        output.status.success(),
        !matches!(
            r["status"].as_str(),
            Some("illegal" | "invalidState" | "invalidRequest")
        ),
        "{r}"
    );
    r
}

pub fn ok(state: &Value, actions: Value) -> Value {
    let r = run(state, actions);
    assert_eq!(r["status"], "applied", "{r}");
    r
}

pub fn game(objects: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,"nextId":100,"objects":objects})
}

pub fn hand(id: u64, profiles: Value) -> Value {
    json!({"id":id,"card":id,"owner":0,"zone":"hand","front":{"types":["creature"],"power":1,"toughness":2,"counter23":profiles}})
}

pub fn permanent(id: u64, profiles: Value) -> Value {
    let mut o = hand(id, profiles);
    o["zone"] = json!("battlefield");
    o["controller"] = json!(0);
    o
}

pub fn card(r: &Value, id: u64) -> &Value {
    r["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == id)
        .unwrap()
}

pub fn enter(choices: &[usize]) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"move","object":1,"player":0,"zone":"battlefield"}})
}

pub fn apply(effects: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects}})
}

pub fn cast(proposal: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":proposal}})
}

pub fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

pub fn answer(choices: &[usize]) -> Value {
    json!({"actor":1,"choices":choices,"action":{"type":"pass"}})
}

pub fn upkeep() -> Value {
    json!({"actor":0,"action":{"type":"check"}})
}

pub fn kill(id: u64) -> Value {
    apply(json!([{"type":"destroy","subject":{"object":id}}]))
}

pub fn next_upkeep(r: &Value) -> Value {
    let mut s = r["state"].clone();
    s["step"] = json!("untap");
    s
}
