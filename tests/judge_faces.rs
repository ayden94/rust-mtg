mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(request: Value, status: &str) -> Value {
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
    let reply: Value = ruling::response(&output.stdout);
    assert_eq!(reply["status"], status, "{reply}");
    assert_eq!(output.status.code(), Some(i32::from(status == "illegal")));
    reply
}

fn judge(state: &Value, actions: Value, status: &str) -> Value {
    run(
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
        status,
    )
}

fn game() -> Value {
    json!({
        "players":[{"life":20,"mana":[3,0,0,0,2,1]},{"life":20}],
        "active":0,"priority":0,"turn":2,"nextId":10,
        "objects":[{"id":1,"card":7,"owner":0,"zone":"hand",
            "front":{"name":"Hidden","types":["creature"],"keywords":["flash"],
                "power":5,"toughness":4,"morph":{"required":[0,0,0,0,1,0],"generic":1},
                "spell":{"effects":[{"type":"win","subject":"controller"}]},
                "triggers":[{"itself":true,"event":"enters",
                    "effects":[{"type":"win","subject":"controller"}]}]}}]
    })
}

fn cast() -> Value {
    json!({"actor":0,"action":{"type":"face","instruction":{
        "kind":"castMorph","card":1,"payment":[3,0,0,0,0,0]}}})
}

fn turn_up() -> Value {
    json!({"actor":0,"action":{"type":"face","instruction":{
        "kind":"turnUp","object":11,"payment":[0,0,0,0,1,1]}}})
}

fn resolved() -> Value {
    judge(
        &game(),
        json!([cast(),{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]),
        "applied",
    )
}

#[test]
fn cast_morph_masks_spell_and_permanent_from_other_viewers() {
    let cast = judge(&game(), json!([cast()]), "applied");
    let resolved = resolved();

    assert_eq!(
        cast["state"]["players"][0]["mana"],
        json!([0, 0, 0, 0, 2, 1])
    );
    assert_eq!(cast["state"]["stack"][0]["source"], 10);
    assert_eq!(cast["state"]["stack"][0]["effects"], json!([]));
    assert!(!cast["state"]["stack"].to_string().contains("Hidden"));
    assert_eq!(resolved["state"]["stack"], json!([]));
    assert_eq!(resolved["state"]["objects"][0]["id"], 11);
    assert_eq!(resolved["state"]["objects"][0]["card"], 7);
    for (reply, zone) in [(cast, "stack"), (resolved, "battlefield")] {
        assert!(!reply["events"].to_string().contains("Hidden"));
        let view = |viewer: u8| {
            run(
                json!({"version":8,"operation":"view","state":reply["state"],"viewer":viewer}),
                "applied",
            )
        };
        let opponent = view(1);
        let object = &opponent["view"]["objects"][0];
        assert_eq!(object["zone"], zone);
        assert_eq!(object["faceDown"], true);
        assert_eq!(object["characteristics"]["power"], 2);
        assert_eq!(object["characteristics"]["toughness"], 2);
        assert_eq!(object["characteristics"]["keywords"], json!([]));
        assert!(!opponent.to_string().contains("Hidden"));
        assert_eq!(view(0)["view"]["objects"][0]["front"]["name"], "Hidden");
    }
}

#[test]
fn turn_up_with_stack_preserves_identity_status_and_priority_without_entering() {
    let mut state = resolved()["state"].take();
    state["objects"][0]["status"]["plus"] = json!(1);
    state["objects"][0]["status"]["tapped"] = json!(true);
    state["step"] = json!("upkeep");
    state["active"] = json!(1);
    state["stack"] = json!([{"source":11,"controller":1,"targets":[],"effects":[],"spell":false}]);

    let reply = judge(&state, json!([turn_up()]), "applied");

    let after = &reply["state"];
    let permanent = &after["objects"][0];
    assert_eq!(permanent["id"], 11);
    assert_eq!(permanent["status"]["timestamp"], 12);
    assert_eq!(permanent["status"]["faceDown"], false);
    assert_eq!(permanent["status"]["tapped"], true);
    assert_eq!(permanent["status"]["sick"], true);
    assert_eq!(reply["evaluated"][0]["front"]["power"], 6);
    assert_eq!(after["nextId"], 12);
    assert_eq!(after["priority"], 0);
    assert_eq!(after["stack"].as_array().unwrap().len(), 1);
    assert_eq!(after["players"][0]["mana"], json!([0, 0, 0, 0, 1, 0]));
}

#[test]
fn cast_morph_rejects_flash_timing_missing_ability_and_wrong_total() {
    for case in ["timing", "ability", "payment", "prohibited"] {
        let mut state = game();
        let mut command = cast();
        match case {
            "timing" => state["step"] = json!("upkeep"),
            "ability" => state["objects"][0]["front"]["morph"] = Value::Null,
            "payment" => command["action"]["instruction"]["payment"] = json!([2, 0, 0, 0, 0, 0]),
            _ => state["players"][0]["cantCast"] = json!(true),
        }

        let reply = judge(&state, json!([command]), "illegal");

        assert_eq!(reply["state"]["objects"][0]["front"]["name"], "Hidden");
        assert_eq!(reply["state"]["objects"][0]["zone"], "hand");
        assert_eq!(reply["state"]["nextId"], 10);
        assert_eq!(
            reply["state"]["players"][0]["mana"],
            state["players"][0]["mana"]
        );
    }
}

#[test]
fn turn_up_rejects_wrong_color_overpayment_and_lost_morph_without_mutation() {
    let original = resolved()["state"].take();
    for case in ["color", "excess", "silenced", "control", "copy", "nonMana"] {
        let mut state = original.clone();
        let mut command = turn_up();
        match case {
            "color" => {
                state["players"][0]["mana"] = json!([0, 0, 0, 0, 0, 2]);
                command["action"]["instruction"]["payment"] = json!([0, 0, 0, 0, 0, 2]);
            }
            "excess" => command["action"]["instruction"]["payment"] = json!([0, 0, 0, 0, 2, 1]),
            "silenced" => {
                state["layers"] =
                    json!([{"id":2,"timestamp":20,"selector":"all","changes":["loseAbilities"]}]);
            }
            "control" => state["objects"][0]["controller"] = json!(1),
            "copy" => {
                state["objects"][0]["status"]["copy"] = json!({"types":["creature"],"toughness":3});
            }
            _ => state["objects"][0]["front"]["morph"]["life"] = json!(1),
        }
        let expected = if case == "nonMana" {
            "unsupported"
        } else {
            "illegal"
        };

        let reply = judge(&state, json!([command]), expected);

        assert_eq!(reply["state"]["objects"], state["objects"]);
        assert_eq!(reply["state"]["players"], state["players"]);
    }
}
