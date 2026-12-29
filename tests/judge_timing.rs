mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: Value, actions: Vec<Value>) -> Value {
    let input = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let output = child.wait_with_output().unwrap();
    let result = ruling::response(&output.stdout);
    assert!(output.status.success(), "{result}");
    result
}

fn base() -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
          "nextId":10,"objects":[]})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn cast() -> Value {
    json!({"actor":0,"action":{"type":"cast","card":2,"proposal":{}}})
}

#[test]
fn a_beginning_of_draw_step_condition_sees_only_prior_draws() {
    for previous in [0, 1] {
        let mut game = base();
        game["step"] = json!("upkeep");
        game["players"][0]["draws"] = json!(previous);
        game["objects"] = json!([
          {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"types":["enchantment"],"triggers":[{"event":"drawStep","controlled":true,
              "condition":{"kind":"drawsAtLeast","count":1},
              "effects":[{"type":"win","subject":"controller"}]}]}},
          {"id":2,"card":2,"owner":0,"zone":"library","front":{"types":["land"]}}
        ]);

        let out = run(game, vec![pass(0), pass(1), pass(0), pass(1)]);

        assert_eq!(out["state"]["players"][0]["draws"], previous + 1);
        if previous == 0 {
            assert_eq!(out["status"], "applied", "{out}");
            assert_eq!(out["state"]["step"], "precombatMain");
        } else {
            assert_eq!(out["state"]["outcome"]["winners"], json!([0]));
        }
    }
}

#[test]
fn protection_uses_the_characteristic_defined_on_the_stack() {
    for color in [3, 4] {
        let mut game = base();
        game["objects"] = json!([
          {"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
           "front":{"types":["creature"],"power":2,"toughness":2,"protection":[{"color":3}],
             "triggers":[{"event":"dies","itself":true,"effects":[{"type":"win","subject":"controller"}]}]}},
          {"id":2,"card":2,"owner":0,"zone":"hand","front":{"types":["sorcery"],
           "definitions":[{"kind":"colors","colors":[color]}],
           "spell":{"cost":{},"effects":[{"type":"change","kind":"damage","amount":2,"subject":{"object":1}}]}}}
        ]);
        let out = run(game, vec![cast(), pass(0), pass(1), pass(0), pass(1)]);

        if color == 3 {
            assert_eq!(out["status"], "applied", "{out}");
            let creature = out["state"]["objects"]
                .as_array()
                .unwrap()
                .iter()
                .find(|o| o["card"] == 1)
                .unwrap();
            assert_eq!(creature["zone"], "battlefield");
            assert_eq!(creature["status"]["damage"], 0);
        } else {
            assert_eq!(out["state"]["outcome"]["winners"], json!([1]));
        }
    }
}

#[test]
fn both_exchange_legs_are_visible_to_an_intervening_condition_in_either_seat_order() {
    for active in [0, 1] {
        let mut game = base();
        game["active"] = json!(active);
        game["priority"] = json!(active);
        game["players"][0]["life"] = json!(1);
        game["objects"] = json!([{"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
           "front":{"types":["enchantment"],"triggers":[{"event":"gainLife",
             "condition":{"kind":"lifeAtMost","amount":1},"effects":[{"type":"win","subject":"controller"}]}]}}]);
        let exchange = json!({"actor":active,"action":{"type":"apply","effects":[
            {"type":"action","instruction":{"kind":"exchangeLife","first":{"player":0},"second":{"player":1}}}
        ]}});

        let out = run(game, vec![exchange, pass(active), pass(1 - active)]);

        assert_eq!(out["state"]["players"][0]["life"], 20);
        assert_eq!(out["state"]["players"][1]["life"], 1);
        assert_eq!(out["state"]["outcome"]["winners"], json!([1]), "{out}");
    }
}

#[test]
fn the_opposite_seat_survives_a_limited_range_win_instruction() {
    let mut game = base();
    game["players"] = json!([{"life":20},{"life":20},{"life":20},{"life":20}]);
    game["range"] = json!(1);
    game["objects"] = json!([{"id":2,"card":2,"owner":0,"zone":"hand","front":{
        "types":["sorcery"],"spell":{"cost":{},"effects":[{"type":"win","subject":"controller"}]}
    }}]);

    let out = run(game, vec![cast(), pass(0), pass(1), pass(2), pass(3)]);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["state"]["outcome"], Value::Null);
    let lost: Vec<_> = out["state"]["players"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["lost"].clone())
        .collect();
    assert_eq!(
        lost,
        vec![json!(false), json!(true), json!(false), json!(true)]
    );
}
