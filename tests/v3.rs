use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(state: &Value, action: Option<Value>, fuel: u64) -> (i32, Value) {
    let mut request = json!({"version":3,"state":state,"fuel":fuel,"operation":"advance"});
    if let Some(action) = action {
        request["operation"] = json!("act");
        request["action"] = action;
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch v3 CLI");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(request.to_string().as_bytes())
        .expect("send request");
    let output = child.wait_with_output().expect("response");
    assert!(output.stderr.is_empty());
    (
        output.status.code().expect("exit code"),
        serde_json::from_slice(&output.stdout).expect("JSON response"),
    )
}

fn apply(state: &Value, action: Option<Value>, fuel: u64) -> Value {
    let (exit, response) = run(state, action, fuel);
    assert_eq!(exit, 0, "{response}");
    response
}

fn pool(black: u64, green: u64) -> Value {
    json!({"white":0,"blue":0,"black":black,"red":0,"green":green,"colorless":0})
}

fn object(id: u64, definition: &str, card_type: &str, zone: Value, controller: Value) -> Value {
    json!({"id":id,"card":{"id":100 + id,"definitionId":definition,"owner":"p1",
        "characteristics":{"name":definition,"colors":[],"colorIndicator":[],"supertypes":[],
            "cardTypes":[card_type],"subtypes":[],"abilityRefs":[]}},
        "zone":zone,"controller":controller,"counters":[]})
}

fn table() -> Value {
    json!({
        "game":{"life":{"playerOneLife":20,"playerTwoLife":3},"nextObjectId":3,"objects":[
            object(1,"test-spell","Sorcery",json!({"type":"hand","player":"p1"}),Value::Null),
            object(2,"test-land","Land",json!({"type":"battlefield"}),json!("p1"))
        ]},
        "turn":{"number":2,"active":"p1","step":"precombatMain","landPlayed":false},
        "cursor":{"type":"priority","player":"p1","passed":false},
        "catalog":[
            {"definitionId":"test-spell","profile":{"type":"lifeSpell","spell":{
                "speed":"sorcery","target":"opponent","cost":{"generic":1,"required":pool(1,0)},
                "instructions":[{"recipient":"target","effect":{"kind":"loseLife","amount":4}}]
            }}},
            {"definitionId":"test-land","profile":{"type":"basicLand","mana":"black"}}
        ],
        "mana":{"p1":pool(0,1),"p2":pool(0,0)},
        "tapped":[],"stack":[],"failedDraw":null
    })
}

#[test]
fn resolved_spell_suspends_before_a_separate_lethal_check() {
    let choice = apply(
        &table(),
        Some(json!({"type":"requestCast","player":"p1","source":1})),
        1,
    );
    assert_eq!(choice["status"], "choiceRequired");
    assert_eq!(
        choice["state"]["game"]["objects"][0]["zone"]["type"],
        "hand"
    );
    let tapped = apply(
        &choice["state"],
        Some(json!({"type":"activateMana","player":"p1","source":2})),
        1,
    );
    let cast = apply(
        &tapped["state"],
        Some(json!({"type":"commitCast","player":"p1","target":"p2",
        "payment":pool(1,1)})),
        1,
    );
    assert_eq!(cast["state"]["mana"]["p1"], pool(0, 0));
    let handoff = apply(
        &cast["state"],
        Some(json!({"type":"pass","player":"p1"})),
        1,
    );
    let pending = apply(
        &handoff["state"],
        Some(json!({"type":"pass","player":"p2"})),
        0,
    );
    assert_eq!(pending["status"], "suspended");
    assert_eq!(pending["state"]["cursor"]["type"], "resolveTop");
    let resolved = apply(&pending["state"], None, 1);
    assert_eq!(resolved["status"], "suspended");
    assert_eq!(resolved["state"]["game"]["life"]["playerTwoLife"], -1);
    assert_eq!(
        resolved["state"]["game"]["objects"][0]["zone"],
        json!({"type":"graveyard","player":"p1"})
    );
    let terminal = apply(&resolved["state"], None, 1);
    assert_eq!(
        terminal["state"]["cursor"],
        json!({"type":"gameOver","outcome":{"type":"winner","player":"p1"}})
    );
}

#[test]
fn rejects_payment_that_does_not_cover_colored_requirement() {
    let mut state = table();
    state["mana"]["p1"] = pool(0, 2);
    state["cursor"] = json!({"type":"chooseCast","player":"p1","source":1,"passed":false});
    let (exit, response) = run(
        &state,
        Some(json!({"type":"commitCast","player":"p1","target":"p2",
        "payment":pool(0,2)})),
        1,
    );
    assert_eq!(exit, 1);
    assert_eq!(response["code"], "illegal_payment");
    assert!(response.get("state").is_none());
}

#[test]
fn same_sba_tick_observes_both_losses() {
    let mut state = table();
    state["game"]["life"] = json!({"playerOneLife":0,"playerTwoLife":-1});
    state["cursor"] = json!({"type":"checkSba","player":"p1","passed":false});
    let terminal = apply(&state, None, 1);
    assert_eq!(
        terminal["state"]["cursor"],
        json!({"type":"gameOver","outcome":{"type":"draw"}})
    );
    assert_eq!(terminal["events"].as_array().expect("events").len(), 2);
}
