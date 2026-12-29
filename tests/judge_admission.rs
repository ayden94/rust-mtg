mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn base() -> Value {
    json!({
        "players":[{"life":20},{"life":20},{"life":20}],
        "active":0,"priority":0,"turn":2,"nextId":10,"objects":[]
    })
}

fn run(state: Value, commands: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":commands});
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
    ruling::response(&output.stdout)
}

#[test]
fn unknown_fields_cannot_trigger_concession_or_a_pass() {
    for action in ["concede", "pass", "check"] {
        let result = run(
            base(),
            json!([{"actor":0,"action":{"type":action,"card":1}}]),
        );

        assert_eq!(result["status"], "invalidRequest", "{result}");
        assert!(result.get("state").is_none());
    }
}

#[test]
fn pass_history_is_an_ordered_suffix_of_live_seats() {
    for passed in [json!([2, 1]), json!([1])] {
        let mut game = base();
        game["passed"] = passed;

        let out = run(game, json!([{"actor":0,"action":{"type":"pass"}}]));
        assert_eq!(out["status"], "invalidState", "{out}");
        assert_eq!(out["reason"], "passHistory");
    }
    let mut legal = base();
    legal["passed"] = json!([1, 2]);
    let result = run(legal, json!([{"actor":0,"action":{"type":"pass"}}]));
    assert_eq!(result["state"]["step"], "beginningCombat");
}

#[test]
fn active_concession_during_declaration_does_not_strand_the_turn() {
    let mut state = base();
    state["step"] = json!("declareAttackers");

    let result = run(
        state,
        json!([
            {"actor":0,"action":{"type":"concede"}},
            {"actor":1,"action":{"type":"pass"}},
            {"actor":2,"action":{"type":"pass"}}
        ]),
    );

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][0]["lost"], true);
    assert_eq!(result["state"]["step"], "endCombat");
    assert_eq!(result["state"]["priority"], 1);
}

#[test]
fn untap_check_performs_the_automatic_action_before_granting_priority() {
    let mut state = base();
    state["step"] = json!("untap");
    state["objects"] = json!([{
        "id":1,"card":1,"zone":"battlefield","owner":0,"controller":0,
        "front":{"types":["land"]},"status":{"tapped":true}
    }]);

    let result = run(state, json!([{"actor":0,"action":{"type":"check"}}]));

    assert_eq!(result["state"]["step"], "upkeep");
    assert_eq!(result["state"]["objects"][0]["status"]["tapped"], false);
}

#[test]
fn rejected_extra_choice_cannot_convert_a_legal_cast_into_free_mana() {
    let mut state = base();
    state["objects"] = json!([
        {"id":1,"card":1,"zone":"hand","owner":0,
         "front":{"types":["instant"],"spell":{"cost":{"generic":1}}}},
        {"id":2,"card":2,"zone":"battlefield","owner":0,"controller":0,
         "front":{"types":["land"],"manaLane":0}}
    ]);
    let command = json!({"actor":0,"choices":[0],"keepMana":[2],"action":{
        "type":"cast","card":1,"proposal":{"manaSources":[2],"payment":[1,0,0,0,0,0]}
    }});

    let result = run(state, json!([command]));

    assert_eq!(result["status"], "illegal", "{result}");
    assert_eq!(result["reason"], "unusedChoices");
    assert_eq!(result["state"]["objects"][1]["status"]["tapped"], false);
    assert_eq!(
        result["state"]["players"][0]["mana"],
        json!([0, 0, 0, 0, 0, 0])
    );
    assert_eq!(result["events"], json!([]));
}

#[test]
fn departed_damage_source_grants_life_to_its_last_controller() {
    let mut state = base();
    state["objects"] = json!([{
        "id":1,"card":1,"zone":"battlefield","owner":1,"controller":0,
        "front":{"types":["creature"],"power":2,"toughness":2,"keywords":["lifelink"],
                 "abilities":[{"cost":{},"effects":[
                    {"type":"change","kind":"damage","amount":2,"subject":{"player":1}}
                 ]}]}
    }]);

    let out = run(
        state,
        json!([
            {"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}},
            {"actor":0,"action":{"type":"apply","effects":[
                {"type":"modify","subject":{"object":1},"change":{"control":1}}
            ]}},
            {"actor":0,"action":{"type":"move","object":1,"zone":"graveyard","player":1,"bottom":false}},
            {"actor":0,"action":{"type":"pass"}},
            {"actor":1,"action":{"type":"pass"}},
            {"actor":2,"action":{"type":"pass"}}
        ]),
    );

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["state"]["players"][0]["life"], 20);
    assert_eq!(out["state"]["players"][1]["life"], 20);
    assert_eq!(out["state"]["stack"], json!([]));
}
