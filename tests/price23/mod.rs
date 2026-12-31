use super::*;
use std::io::Write;
use std::process::{Command, Stdio};

pub fn run(state: Value, actions: Vec<Value>) -> Value {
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
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert_eq!(
        output.status.success(),
        !matches!(
            out["status"].as_str(),
            Some("invalidState" | "invalidRequest" | "illegal")
        ),
        "{out}"
    );
    out
}

pub fn game(power: Value) -> Value {
    json!({
        "players":[{"life":20,"mana":[4,2,0,0,0,0]},{"life":20}],
        "active":0,"priority":0,"turn":1,"nextId":100,
        "objects":[
            {"id":1,"card":1,"owner":0,"zone":"hand","front":{"types":["instant"],
                "spell":{"cost":{},"price23":[power]}}},
            {"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield","front":{
                "types":["creature","artifact"],"subtypes":["Assassin"],"colors":[1],
                "power":2,"toughness":2,"manaValue":3,"manaCost":{"generic":1,"required":[0,2,0,0,0,0]}}},
            {"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield",
                "front":{"types":["creature"],"keywords":["shroud"],"toughness":1}},
            {"id":4,"card":4,"owner":0,"zone":"graveyard","front":{}},
            {"id":5,"card":5,"owner":0,"controller":0,"zone":"battlefield","front":{"types":["land"]}}
        ]
    })
}

pub fn spell(g: &mut Value) -> &mut Value {
    &mut g["objects"][0]["front"]["spell"]
}
pub fn cast(p: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":p}})
}
pub fn pick() -> Value {
    json!({"price23":{"take":[{"index":0}]}})
}
pub fn sacrifice() -> Value {
    json!({"price23":{"take":[{"index":0,"object":2}]}})
}
pub fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

pub fn applied(g: Value, commands: Vec<Value>) -> Value {
    let out = run(g, commands);
    assert_eq!(
        out["status"], "applied",
        "{} {}",
        out["status"], out["reason"]
    );
    out
}

pub fn resolve(g: Value, proposal: Value) -> Value {
    applied(g, vec![cast(proposal), pass(0), pass(1)])
}

pub fn card(out: &Value, id: u64) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == id)
        .unwrap()
}

pub fn life(out: &Value) -> &Value {
    &out["state"]["players"][0]["life"]
}
pub fn mana(out: &Value) -> &Value {
    &out["state"]["players"][0]["mana"]
}

pub fn modes(power: Value, max: u8) -> Value {
    let mut g = game(power);
    spell(&mut g)["selection"] = json!({"minModes":1,"maxModes":max,"modes":[
        {"cost":{"life":1},"effects":[{"type":"change","kind":"gainLife","subject":"controller","amount":5}]},
        {"cost":{"life":2},"effects":[{"type":"change","kind":"loseLife","subject":"controller","amount":1}]}
    ]});
    g
}

pub fn combat(kind: &str) -> Value {
    let mut g = game(json!({"kind":kind,"cost":{"life":1}}));
    g["step"] = json!("combatDamage");
    g["combat"] = json!({"attacks":[{"attacker":2,"defender":{"player":1}}]});
    g["objects"][0]["front"]["types"] = json!(["kindred", "instant"]);
    g["objects"][0]["front"]["subtypes"] = json!(["Assassin"]);
    spell(&mut g)["cost"] = json!({"generic":10});
    g
}

pub fn hit() -> Value {
    json!({"actor":0,"action":{"type":"assign","hits":[{"source":2,"victim":{"player":1},"amount":2}]}})
}
