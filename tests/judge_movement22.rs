mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, status: &str) -> Value {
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
    let out = child.wait_with_output().unwrap();
    let r = ruling::response(&out.stdout);
    assert_eq!(r["status"], status, "{r}");
    assert!(out.status.success(), "{r}");
    r
}
fn game(objects: Value) -> Value {
    json!({"batchChoices":true,"nextId":30,"turn":1,"active":0,"priority":0,
        "objects":objects,"players":[{"life":20},{"life":20}]})
}
fn kw(i: Value, choices: &[usize]) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"apply","effects":[{"type":"identity22","instruction":i}]}})
}
fn card(s: &Value, n: u64) -> &Value {
    s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == n)
        .unwrap()
}
fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn melded(primary: bool, event: &str) -> Value {
    let mut state = game(json!([
        {"id":1,"card":51,"zone":"exile","owner":0,"commander":primary,"front":{"types":["artifact"]},
         "meld":{"pair":4,"combined":{"types":["creature"],"toughness":4,"power":3,
         "triggers":[{"event":event,"itself":true,"effects":[{"type":"move","subject":"related","zone":"battlefield"}]}]}}},
        {"id":2,"card":52,"zone":"exile","owner":0,"commander":!primary,"front":{"types":["land"]},"meld":{"pair":4}},
        {"id":3,"card":53,"zone":"battlefield","owner":0,"controller":0,
         "front":{"types":["battle"],"subtypes":["Siege"],"defense":4},"status":{"defense":4,"protector":1}},
        {"id":4,"card":54,"zone":"battlefield","owner":0,"controller":0,
         "front":{"types":["creature"],"toughness":2,"power":2}}
    ]));
    state["variant"] = json!("commander");
    let meld = kw(
        json!({"kind":"meld","first":{"object":1},"second":{"object":2}}),
        &[],
    );
    run(&state, json!([meld]), "applied")["state"].clone()
}

fn airbend(choices: &[usize]) -> Value {
    json!([kw(
        json!({"kind":"airbend","subjects":[{"object":30},{"object":3}]}),
        choices
    )])
}

#[test]
fn airbend_exiles_each_half_once_and_keeps_the_departed_sieges_defender() {
    for primary in [true, false] {
        let mut state = melded(primary, "leaves");
        state["step"] = json!("declareBlockers");
        state["combat"] = json!({"declared":true,"hadAttackers":true,
            "attacks":[{"attacker":4,"defender":{"object":3}}]});

        let out = run(&state, airbend(&[1, 1]), "applied");

        let details = &out["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["event"] == "airbent")
            .unwrap()["details"];
        assert_eq!(details["objects"], json!([30, 3]));
        assert_eq!(details["exiled"], json!([31, 32, 33]));
        assert_eq!(details["spells"], 0);
        let split = &out["state"];
        assert_eq!(split["combat"]["defenders"]["4"], 1);
        assert_eq!(split["combat"]["attackingNothing"], json!([4]));
        assert_eq!(split["stack"][0]["related"], 31);
        assert_eq!(split["stack"][0]["relatedComponents"], json!([32]));
        let (commander, survivor) = if primary { (51, 52) } else { (52, 51) };
        assert_eq!(card(split, commander)["zone"], "command");
        assert_ne!(card(split, commander)["status"]["airbent"], true);
        assert_eq!(card(split, survivor)["status"]["airbent"], true);
        let resolved = run(split, json!([pass(0), pass(1)]), "applied");
        assert_eq!(card(&resolved["state"], commander)["zone"], "command");
        assert_eq!(card(&resolved["state"], survivor)["zone"], "battlefield");
        assert_eq!(card(&resolved["state"], 53)["zone"], "exile");
    }
}

#[test]
fn replaced_airbend_orders_three_distinct_graveyard_cards_before_commander_choice() {
    let mut state = melded(false, "dies");
    state["airbendReplacements"] =
        json!([{"id":7,"target":30,"zone":"graveyard"},{"id":8,"target":3,"zone":"graveyard"}]);

    let pending = run(&state, airbend(&[0]), "choiceRequired");

    assert_eq!(pending["rule"], "404.3");
    assert_eq!(pending["options"], json!([31, 32, 33]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(pending["state"]["nextId"], 31);
    let out = run(&state, airbend(&[0, 1, 1, 0]), "applied");
    let order: Vec<_> = out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["zone"] == "graveyard")
        .map(|o| &o["card"])
        .collect();
    assert_eq!(json!(order), json!([52, 53, 51]));
    assert_eq!(out["state"]["stack"][0]["relatedComponents"], json!([32]));
    assert!(!out["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "airbent"));
}

#[test]
fn hand_replacement_hides_split_links_even_when_primary_enters_command() {
    for primary in [true, false] {
        let mut state = melded(primary, "leaves");
        state["airbendReplacements"] = json!([{"id":7,"target":30,"zone":"hand"}]);

        let out = run(&state, airbend(&[1]), "applied");

        let frame = &out["state"]["stack"][0];
        assert_eq!(frame["source"], 30);
        assert!(frame["related"].is_null());
        assert!(frame["relatedComponents"].is_null());
        for n in [51, 52] {
            assert_eq!(
                card(&out["state"], n)["zone"],
                if (n == 51) == primary {
                    "command"
                } else {
                    "hand"
                }
            );
        }
    }
}
