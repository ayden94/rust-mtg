use super::*;
use std::io::Write;
use std::process::{Command, Stdio};

pub fn run(input: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let reply = ruling::response(&output.stdout);
    assert_eq!(
        reply["status"], status,
        "{}: {} at {}: {}",
        reply["status"], reply["reason"], reply["committed"], input["actions"]
    );
    assert_eq!(
        output.status.code(),
        Some(i32::from(matches!(
            status,
            "illegal" | "invalidState" | "invalidRequest"
        )))
    );
    reply
}

pub fn judge(s: &Value, actions: Value, status: &str) -> Value {
    run(
        json!({"version":8,"operation":"adjudicate","state":s,"actions":actions}),
        status,
    )
}
pub fn play(s: &Value, actions: Value) -> Value {
    judge(s, actions, "applied")
}
pub fn object(s: &Value, card: u64) -> &Value {
    s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == card)
        .unwrap()
}
pub fn zone(out: &Value) -> &Value {
    &object(&out["state"], 1)["zone"]
}
pub fn state(kind: &str, zone: &str, profile: Value) -> Value {
    json!({"players":[{"life":20,"mana":[8,0,0,0,0,0]},{"life":20}],
        "priority":0,"active":0,"turn":1,"nextId":10,"step":"postcombatMain",
        "objects":[{"card":1,"owner":0,"id":1,"zone":zone,"front":{"name":"Original",
            "types":[kind],"power":5,"toughness":5,"manaValue":4,
            "spell":{"cost":{"generic":4}},"origin23":profile}}]})
}
pub fn creature(name: &str, from: &str) -> Value {
    state("creature", from, json!({"kind":name,"cost":{"generic":1}}))
}
pub fn add(s: &mut Value, kind: &str, zone: &str) {
    let id = s["objects"].as_array().unwrap().len() + 1;
    let mut o = json!({"card":id,"id":id,"zone":zone,"owner":0,"front":{"types":[kind],"power":2,"toughness":2}});
    if zone == "battlefield" {
        o["controller"] = json!(0);
    }
    s["objects"].as_array_mut().unwrap().push(o);
}
pub fn cmd(action: Value) -> Value {
    json!({"actor":0,"action":action})
}
pub fn effect(e: Value) -> Value {
    cmd(json!({"type":"apply","effects":[e]}))
}
pub fn discard() -> Value {
    effect(json!({"type":"discard","subject":"controller","count":1}))
}
pub fn draw() -> Value {
    effect(json!({"type":"change","subject":"controller","kind":"draw","amount":1}))
}
pub fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}
pub fn accept() -> Value {
    json!({"actor":1,"action":{"type":"pass"},"choices":[1]})
}
pub fn prepare(n: u8) -> Value {
    cmd(json!({"type":"origin23","card":1,"proposal":{"payment":[n,0,0,0,0,0]}}))
}
pub fn cast(id: u64, n: u8) -> Value {
    cmd(json!({"type":"cast","card":id,"proposal":{"origin23":"cast","payment":[n,0,0,0,0,0]}}))
}
pub fn normal(id: u64) -> Value {
    cmd(json!({"type":"cast","card":id,"proposal":{"payment":[4,0,0,0,0,0]}}))
}
pub fn enter(s: &Value) -> Value {
    play(s, json!([cast(1, 1), pass(0), pass(1)]))
}
pub fn end(s: &Value) -> Value {
    play(s, json!([pass(0), pass(1), pass(0), pass(1)]))
}
pub fn haste(out: &Value) {
    assert!(out["evaluated"][0]["front"]["keywords"]
        .as_array()
        .unwrap()
        .contains(&json!("haste")));
}
pub fn next_main(mut s: Value) -> Value {
    if s["step"] == "postcombatMain" {
        s = resolve(&s)["state"].clone();
    }
    s["extraTurns"] = json!([0]);
    s["skipSteps"] = json!(["draw"]);
    let next = end(&s);
    assert_eq!(next["state"]["step"], "precombatMain");
    next["state"].clone()
}
pub fn transform(name: &str, from: &str) -> Value {
    let mut s = creature(name, from);
    s["objects"][0]["back"] = json!({"name":"Rear","types":["artifact"]});
    let out = enter(&s);
    assert_eq!(out["evaluated"][0]["front"]["name"], "Rear");
    out
}
pub fn instant(name: &str, from: &str) -> Value {
    state("instant", from, json!({"kind":name,"cost":{"generic":1}}))
}
pub fn decline() -> Value {
    json!({"actor":1,"choices":[0],"action":{"type":"pass"}})
}
pub fn counter() -> Value {
    effect(json!({"type":"counter","subject":{"object":10}}))
}
pub fn resolve(s: &Value) -> Value {
    play(s, json!([pass(0), pass(1)]))
}
pub fn pay_trigger(n: u8) -> Value {
    json!({"actor":1,"choices":[1],"action":{"type":"passWithCast","proposal":{"payment":[n,0,0,0,0,0]}}})
}
pub fn mana() -> Value {
    effect(json!({"type":"mana","subject":"controller","amount":4,"lane":0}))
}
pub fn rollback(s: &Value, command: Value, status: &str) {
    let out = judge(s, json!([command]), status);
    assert_eq!(out["state"], *s);
    assert_eq!(out["events"], json!([]));
}
pub fn private(s: &Value) {
    for viewer in [0, 1] {
        let view = run(
            json!({"version":8,"operation":"view","state":s,"viewer":viewer}),
            "applied",
        );
        assert_eq!(view.to_string().contains("Original"), viewer == 0);
    }
}
pub fn stats(face: &Value) -> Value {
    json!([
        face["power"],
        face["toughness"],
        face["manaValue"],
        face["colors"]
    ])
}
