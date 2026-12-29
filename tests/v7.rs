use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

const REVISION: &str = "oracle-2026-12-11-m6.1";

fn run(input: &Value) -> (i32, Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start rust-mtg");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.to_string().as_bytes())
        .expect("send request");
    let response = child.wait_with_output().expect("response");
    assert!(response.stderr.is_empty());
    (
        response.status.code().expect("exit status"),
        serde_json::from_slice(&response.stdout).expect("JSON"),
    )
}

#[test]
fn catalog_distinguishes_unregistered_identity_from_partial_card() {
    for (id, code) in [
        ("unregistered", "unknown_identity"),
        ("cb814e16-acf7-41d5-a357-1323dcc369f3", "unsupported_card"),
    ] {
        let request =
            json!({"version":7,"operation":"resolveCard","revision":REVISION,"oracleId":id});

        let response = run(&request);

        assert_eq!(
            response,
            (
                1,
                json!({"version":7,"status":"error","revision":REVISION,"code":code})
            )
        );
    }
}

#[test]
fn resolved_basic_lands_add_only_their_expected_color_in_v3() {
    let cases = [
        ("bc71ebf6-2056-41f7-be35-b2e5c34afa99", "Plains", "white"),
        ("b2c6aa39-2d2a-459c-a555-fb48ba993373", "Island", "blue"),
        ("56719f6a-1a6c-4c0a-8d21-18f7d7350b68", "Swamp", "black"),
        ("a3fb7228-e76b-4e96-a40e-20b5fed75685", "Mountain", "red"),
        ("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6", "Forest", "green"),
    ];
    let empty = json!({"white":0,"blue":0,"black":0,"red":0,"green":0,"colorless":0});
    for (id, subtype, color) in cases {
        let request =
            json!({"version":7,"operation":"resolveCard","revision":REVISION,"oracleId":id});
        let (code, catalog) = run(&request);
        assert_eq!(code, 0, "{subtype}: {catalog}");
        let play = json!({"version":3,"operation":"act","fuel":1,"state":{
            "game":{"life":{"playerOneLife":20,"playerTwoLife":20},"nextObjectId":2,"objects":[{
                "id":1,"card":{"id":101,"definitionId":id,"owner":"p1","characteristics":{
                    "name":subtype,"colors":[],"colorIndicator":[],"supertypes":["Basic"],
                    "cardTypes":["Land"],"subtypes":[subtype],"abilityRefs":[]}},
                "zone":{"type":"battlefield"},"controller":"p1","counters":[]}]},
            "turn":{"number":2,"active":"p1","step":"precombatMain","landPlayed":false},
            "cursor":{"type":"priority","player":"p1","passed":false},
            "catalog":[catalog["entry"]],"mana":{"p1":empty,"p2":empty},
            "tapped":[],"stack":[],"failedDraw":null},
            "action":{"type":"activateMana","player":"p1","source":1}});
        let mut expected = empty.clone();
        expected[color] = json!(1);

        let (code, resolved) = run(&play);

        assert_eq!(code, 0, "{subtype}: {resolved}");
        assert_eq!(
            resolved["state"]["mana"],
            json!({"p1":expected,"p2":empty}),
            "{subtype}"
        );
    }
}
