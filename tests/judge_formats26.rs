mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

#[path = "formats26/draft.rs"]
mod draft;
#[path = "formats26/stack.rs"]
mod stack;

fn cli(input: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let out = child.wait_with_output().unwrap();
    let r = ruling::response(&out.stdout);
    assert_eq!(r["status"], status, "{}: {}", r["reason"], r["rule"]);
    assert_eq!(
        out.status.code(),
        Some(i32::from(matches!(
            status,
            "illegal" | "invalidState" | "invalidRequest"
        )))
    );
    r
}

fn run(game: &Value, actions: Value, status: &str) -> Value {
    cli(
        json!({"version":8,"operation":"adjudicate","state":game,"actions":actions}),
        status,
    )
}

fn view(game: &Value, seat: u8) -> Value {
    cli(
        json!({"version":8,"operation":"view","state":game,"viewer":seat}),
        "applied",
    )["view"]["formats26"]
        .take()
}

fn effect(instruction: Value) -> Value {
    json!({"type":"formats26","instruction":instruction})
}
fn apply(effects: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects}})
}
fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}
fn roll(result: &str) -> Value {
    json!({"actor":0,"action":{"type":"planarRoll","result":result}})
}
fn gain(n: u8) -> Value {
    json!({"type":"change","kind":"gainLife","subject":"controller","amount":n})
}

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,"nextId":11,
        "objects":[{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
          "front":{"name":"Bearer","types":["creature"],"power":2,"toughness":2}}]})
}

fn cards(kind: &str) -> Vec<Value> {
    (1..=20)
        .map(|id| json!({"id":id,"name":format!("{kind}-{id}"),"cardType":kind}))
        .collect()
}

fn planar() -> Value {
    let mut s = game();
    let mut deck = cards("plane");
    let top = deck.remove(0);
    deck[0]["cardType"] = json!("phenomenon");
    s["formats26"] = json!({"supplement":{
        "format":{"kind":"planechase","communal":true,"decks":[deck],"exposed":{"deck":0,"card":top}},
        "active":[{"card":1,"source":10,"timestamp":1}],
        "scripts":[{"card":1,"event":[effect(json!({"kind":"untilWalk","selector":{"type":"creature"},"power":3,"toughness":1}))],
          "text":{"continuous":[{"selector":{"type":"creature"},"changes":[{"grant":"flying"}]}]}},
          {"card":2,"event":[gain(4)]}]
    }});
    s
}

#[test]
fn chaos_locks_recipients_but_static_tracks_newcomers_until_walk_resolves() {
    let token = json!({"type":"token","subject":"controller","count":1,"face":{"types":["creature"],"power":1,"toughness":1}});
    let mut s = planar();
    s["players"][0]["mana"] = json!([1, 0, 0, 0, 0, 0]);
    let rolled = run(
        &s,
        json!([
            roll("chaos"),
            pass(0),
            pass(1),
            apply(json!([token])),
            roll("planeswalker")
        ]),
        "applied",
    );
    assert_eq!(rolled["state"]["stack"][0]["source"], 0);
    let mut powers = rolled["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| {
            assert_eq!(o["front"]["keywords"], json!(["flying"]));
            o["front"]["power"].as_i64().unwrap()
        })
        .collect::<Vec<_>>();
    powers.sort();
    assert_eq!(powers, [1, 5]);
    let walked = run(&rolled["state"], json!([pass(0), pass(1)]), "applied");
    assert_eq!(walked["state"]["layers"], json!([]));
    assert_eq!(
        walked["state"]["formats26"]["supplement"]["format"]["exposed"]["card"]["id"],
        2
    );
    assert!(walked["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .all(|o| o["front"]["keywords"] == json!([])));
    let source = &walked["state"]["stack"][0]["source"];
    for (actions, life) in [
        (json!([pass(0), pass(1)]), 24),
        (
            json!([apply(
                json!([{"type":"counterAbility","index":0,"source":source}])
            )]),
            20,
        ),
    ] {
        let done = run(&walked["state"], actions, "applied");
        assert_eq!(done["state"]["players"][0]["life"], life);
        assert_eq!(
            done["state"]["formats26"]["supplement"]["format"]["exposed"]["card"]["id"],
            3
        );
    }
}

#[test]
fn rejected_roll_and_missing_encounter_restore_decks_priority_and_fuel_boundary() {
    let mut s = planar();
    s["formats26"]["supplement"]["scripts"]
        .as_array_mut()
        .unwrap()
        .pop();
    let r = run(
        &s,
        json!([roll("planeswalker"), pass(0), pass(1)]),
        "unsupported",
    );
    assert_eq!(r["committed"], 2);
    assert_eq!(r["state"]["stack"][0]["source"], 0);
    assert_eq!(r["state"]["passed"], json!([0]));
    assert_eq!(
        r["state"]["formats26"]["supplement"]["format"]["decks"][0][0]["id"],
        2
    );
    let denied = run(&r["state"], json!([roll("blank")]), "illegal");
    assert_eq!(denied["state"], r["state"]);
    let exhausted = cli(
        json!({"version":8,"operation":"adjudicate","state":s,"actions":[roll("chaos")],"fuel":1}),
        "suspended",
    );
    assert_eq!(exhausted["events"], json!([]));
    assert_eq!(exhausted["state"]["stack"], json!([]));
}

#[test]
fn command_and_field_listeners_share_apnap_and_atomic_controller_order() {
    let mut s = planar();
    let trigger = json!({"event":"gainLife","effects":[]});
    s["formats26"]["supplement"]["scripts"][0]["text"]["triggers"] = json!([trigger]);
    s["objects"][0]["front"]["triggers"] = json!([trigger]);
    let mut other = s["objects"][0].clone();
    for key in ["id", "card"] {
        other[key] = json!(2);
    }
    other["controller"] = json!(1);
    s["objects"].as_array_mut().unwrap().push(other);
    let mut command = apply(json!([gain(2)]));
    let pending = run(&s, json!([command]), "choiceRequired");
    assert_eq!(pending["actor"], 0);
    assert_eq!(pending["rule"], "603.3b");
    assert_eq!(pending["state"]["players"][0]["life"], 20);
    assert_eq!(pending["events"], json!([]));
    command["choices"] = json!([1]);
    let done = run(&pending["state"], json!([command]), "applied");
    let order = done["state"]["stack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["source"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(order, [2, 1, 10]);
}

#[test]
fn generated_scheme_duration_counters_and_damage_match_lethal_thresholds() {
    for ongoing in [false, true] {
        for plus in 0..=2 {
            for damage in 0..=5 {
                let mut s = game();
                s["objects"][0]["status"] = json!({"plus":plus,"damage":damage});
                let mut deck = cards("scheme");
                if ongoing {
                    deck[0]["cardType"] = json!("ongoingScheme");
                }
                s["formats26"] = json!({"supplement":{"format":{"kind":"archenemy","archenemy":0,"deck":deck},
                  "scripts":[{"card":1,"event":[gain(2)],"text":{"continuous":[{"selector":{"type":"creature"},
                  "changes":[{"adjust":{"power":0,"toughness":2}}]}]}}]}});
                let held = run(
                    &s,
                    json!([apply(json!([effect(json!({"kind":"motion"}))]))]),
                    "applied",
                );
                assert_eq!(
                    held["state"]["objects"][0]["zone"] == "graveyard",
                    damage >= 4 + plus
                );
                let done = run(&held["state"], json!([pass(0), pass(1)]), "applied");
                assert_eq!(
                    done["state"]["objects"][0]["zone"] == "graveyard",
                    damage >= 2 + plus + if ongoing { 2 } else { 0 }
                );
                if ongoing {
                    let end = run(
                        &done["state"],
                        json!([apply(json!([effect(json!({"kind":"abandon","card":1}))]))]),
                        "applied",
                    );
                    assert_eq!(
                        end["state"]["objects"][0]["zone"] == "graveyard",
                        damage >= 2 + plus
                    );
                }
            }
        }
    }
}
