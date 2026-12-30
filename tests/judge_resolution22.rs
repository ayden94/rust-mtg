mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn play(state: &Value, actions: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let req = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    serde_json::to_writer(child.stdin.take().unwrap(), &req).unwrap();
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert!(output.status.success(), "{out}");
    out
}

fn game(objects: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,
        "turn":2,"nextId":10,"objects":objects})
}

fn apply(effects: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects}})
}

fn flip(effect: Value) -> Value {
    json!({"type":"random","instruction":{"type":"flip","result":"heads","heads":[effect],"tails":[]}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn body(id: u64) -> Value {
    json!({"id":id,"card":id,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"types":["creature"],"power":2,"toughness":2}})
}

#[test]
fn selected_coin_branch_shares_results_both_ways_but_not_with_later_commands() {
    for (kind, reference, id) in [
        ("blight", "blightedCreature", 1),
        ("amass", "amassedArmy", 10),
    ] {
        let state = game(json!([body(1)]));
        let produce =
            json!({"type":"perform","instruction":{"kind":kind,"subject":"controller","count":1}});
        let consume = json!({"type":"tap","subject":reference});
        for steps in [
            json!([produce, flip(consume.clone())]),
            json!([flip(produce.clone()), consume]),
        ] {
            let out = play(&state, json!([apply(steps)]));

            let object = out["state"]["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["id"] == id)
                .unwrap();
            assert_eq!(object["status"]["tapped"], true, "{out}");
        }
        let separate = play(
            &state,
            json!([apply(json!([produce])), apply(json!([consume]))]),
        );
        assert!(!separate["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["event"] == "tapStatus"));
    }
    let top = |id, seat, mv| json!({"id":id,"card":id,"owner":seat,"zone":"library","front":{"manaValue":mv}});
    let state = game(json!([top(1, 0, 4), top(2, 1, 1)]));
    let clash = json!({"type":"action","instruction":{"kind":"clashPlayers","players":[0,1]}});
    let gain = json!({"type":"change","kind":"gainLife","subject":"clashWinner","amount":2});
    for steps in [
        json!([flip(clash.clone()), gain]),
        json!([clash, flip(gain.clone())]),
    ] {
        let mut action = apply(steps);
        action["choices"] = json!([0, 0]);
        let out = play(&state, json!([action]));
        assert_eq!(out["state"]["players"][0]["life"], 22, "{out}");
        assert_eq!(out["state"]["players"][1]["life"], 20);
    }
}

#[test]
fn forced_reveals_trigger_once_without_turning_the_instant_face_up() {
    for kind in ["manifest", "cloak"] {
        for depart in [false, true] {
            let state = game(json!([
                {"id":1,"card":1,"owner":0,"zone":"library","front":{"types":["instant"]}},
                {"id":2,"card":2,"owner":0,"zone":"battlefield","controller":0,"front":{
                    "types":["artifact"],"triggers":[{"event":"revealed","effects":[
                        {"type":"change","subject":"controller","kind":"gainLife","amount":2}]}]}}
            ]));
            let conceal = apply(
                json!([{"type":"hidden22","instruction":{"kind":kind,"subject":"controller","cards":{"top":1}}}]),
            );
            let reveal = if depart {
                json!({"type":"destroy","subject":{"object":10}})
            } else {
                json!({"type":"hidden22","instruction":{"kind":"turnFaceUp","subject":{"object":10}}})
            };
            let result = play(&state, json!([conceal, apply(json!([reveal]))]));

            assert_eq!(
                result["state"]["stack"].as_array().unwrap().len(),
                1,
                "{result}"
            );
            assert!(!result["events"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["event"] == "turnedFaceUp"));
            if !depart {
                assert_eq!(result["state"]["stack"][0]["revealed"], json!([10]));
                assert_eq!(result["state"]["objects"][0]["status"]["faceDown"], true);
            }
            let out = play(&result["state"], json!([pass(0), pass(1)]));
            assert_eq!(out["state"]["players"][0]["life"], 22);
            assert_eq!(out["state"]["stack"], json!([]));
        }
    }
}

#[test]
fn deciding_opponent_sees_only_disclosed_faces_before_ordering_and_targeting() {
    let hand = |id, name| json!({"id":id,"card":id,"owner":0,"zone":"hand","front":{"name":name,"types":["instant"]}});
    let trigger = json!({"event":"revealed","target":"creature","effects":[{"type":"tap","subject":{"target":0}}]});
    let mut listener = json!({"id":2,"card":2,"owner":1,"zone":"battlefield","controller":1,
        "front":{"types":["artifact"],"triggers":[trigger]}});
    let reveal =
        apply(json!([{"type":"choices22","instruction":{"kind":"reveal","card":{"object":1}}}]));
    for twice in [false, true] {
        if twice {
            listener["front"]["triggers"] = json!([trigger, trigger]);
        }
        let state = game(json!([
            hand(1, "Named"),
            listener,
            body(3),
            body(4),
            hand(5, "Private")
        ]));
        let mut command = reveal.clone();
        let mut choices = Vec::new();
        for rule in if twice {
            vec!["603.3b", "603.3d", "603.3d"]
        } else {
            vec!["603.3d"]
        } {
            let prompt = play(&state, json!([command]));
            assert_eq!(prompt["actor"], 1, "{prompt}");
            assert_eq!(prompt["rule"], rule);
            assert_eq!(prompt["shown"].as_array().map(Vec::len), Some(1));
            assert_eq!(prompt["shown"][0]["front"]["name"], "Named");
            assert_eq!(prompt["events"], json!([]));
            choices.push(0);
            command["choices"] = json!(choices);
        }
        let pending = play(&state, json!([command]));
        assert_eq!(pending["status"], "applied", "{pending}");
        let mut actions = vec![pass(0), pass(1)];
        if twice {
            actions.extend([pass(0), pass(1)]);
        }
        let out = play(&pending["state"], json!(actions));
        assert_eq!(out["state"]["stack"], json!([]));
        assert_eq!(out["state"]["objects"][2]["status"]["tapped"], true);
    }
}
