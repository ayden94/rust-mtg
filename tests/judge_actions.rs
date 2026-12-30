mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn state() -> Value {
    json!({"players":[{"life":11},{"life":20}],"objects":[],"active":0,
        "priority":0,"nextId":100,"turn":1})
}

fn apply(game: &Value, action: Value, choices: &[usize]) -> Value {
    let effect = json!({"type":"action","instruction":action});
    let input = json!({"version":8,"operation":"adjudicate","state":game,"actions":[
        {"actor":0,"choices":choices,"action":{"type":"apply","effects":[effect]}}
    ]});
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
    let report = ruling::response(&output.stdout);
    assert!(output.status.success(), "{report}");
    report
}

fn swap_life() -> Value {
    json!({"kind":"exchangeLife","first":{"player":1},"second":"controller"})
}

#[test]
fn prohibited_life_gain_blocks_both_legs_but_a_replacement_only_modifies_one() {
    let mut game = state();
    game["players"][0]["cantGainLife"] = json!(true);
    game["replacements"] =
        json!([{"id":10,"kind":"gainLife","rewrite":{"multiply":2},"once":true}]);

    let blocked = apply(&game, swap_life(), &[]);
    game["players"][0]["cantGainLife"] = json!(false);
    let swapped = apply(&game, swap_life(), &[]);

    assert_eq!(blocked["state"]["players"][0]["life"], 11);
    assert_eq!(blocked["state"]["players"][1]["life"], 20);
    assert_eq!(blocked["state"]["replacements"][0]["id"], 10);
    assert_eq!(swapped["state"]["players"][0]["life"], 29);
    assert_eq!(swapped["state"]["players"][1]["life"], 11);
}

fn creature(id: u64, seat: u8) -> Value {
    json!({"id":id,"card":id,"owner":seat,"controller":seat,"zone":"battlefield",
        "front":{"types":["creature"],"power":3,"toughness":4}})
}

#[test]
fn opposing_controllers_exchange_using_layers_friendly_and_absent_partners_do_not() {
    let mut game = state();
    game["objects"] = json!([creature(1, 0), creature(2, 1)]);
    let swap = json!({"kind":"exchangeControl","first":{"object":1},"second":{"object":2}});

    let changed = apply(&game, swap.clone(), &[]);
    game["layers"] =
        json!([{"id":7,"timestamp":1,"selector":{"object":2},"changes":[{"control":0}]}]);
    let friendly = apply(&game, swap.clone(), &[]);
    game["objects"] = json!([creature(1, 0)]);
    game["layers"] = json!([]);
    let absent = apply(&game, swap, &[]);

    assert_eq!(changed["evaluated"][0]["controller"], 1);
    assert_eq!(changed["evaluated"][1]["controller"], 0);
    assert_eq!(changed["state"]["objects"][0]["controller"], 0);
    assert_eq!(changed["state"]["objects"][0]["status"]["sick"], true);
    assert_eq!(
        changed["state"]["layers"][0]["timestamp"],
        changed["state"]["layers"][1]["timestamp"]
    );
    assert_eq!(friendly["state"]["layers"].as_array().unwrap().len(), 1);
    assert_eq!(absent["state"]["layers"], json!([]));
}

fn card(id: u64, owner: u8, mv: u64) -> Value {
    json!({"id":id,"card":id,"owner":owner,"zone":"library","front":{"manaValue":mv}})
}

fn library(report: &Value, owner: u8) -> Vec<u64> {
    report["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["zone"] == "library" && o["owner"] == owner)
        .map(|o| o["id"].as_u64().unwrap())
        .collect()
}

fn event<'a>(report: &'a Value, name: &str) -> &'a Value {
    &report["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["event"] == name)
        .unwrap()["details"]
}

#[test]
fn clash_defers_both_moves_until_apnap_choices_and_compares_original_cards() {
    let mut game = state();
    game["objects"] = json!([card(1, 0, 0), card(2, 1, 5), card(3, 0, 8), card(4, 1, 0)]);
    let clash = json!({"kind":"clash","subject":{"player":1}});

    let pending = apply(&game, clash.clone(), &[1]);
    let result = apply(&game, clash.clone(), &[1, 1]);
    game["objects"][1]["front"]["manaValue"] = json!(0);
    let tied = apply(&game, clash.clone(), &[0, 0]);
    game["objects"] = json!([card(1, 0, 0)]);
    let single = apply(&game, clash, &[0]);

    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["committed"], 0);
    assert_eq!(library(&pending, 0), [1, 3]);
    assert_eq!(event(&result, "clashReveal")["objects"], json!([1, 2]));
    assert_eq!(library(&result, 0), [3, 1]);
    assert_eq!(library(&result, 1), [4, 2]);
    assert_eq!(event(&result, "clash")["winner"], 1);
    assert_eq!(event(&tied, "clash")["winner"], Value::Null);
    assert_eq!(event(&single, "clash")["winner"], 0);
}

#[test]
fn clash_reveals_only_the_selected_opponents_card_and_the_actors() {
    let mut game = state();
    game["players"]
        .as_array_mut()
        .unwrap()
        .push(json!({"life":20}));
    game["objects"] = json!([card(1, 0, 0), card(2, 1, 5), card(3, 2, 2)]);
    let clash = json!({"kind":"clash","subject":"controller"});

    let out = apply(&game, clash, &[1, 0, 0]);

    assert_eq!(event(&out, "clashReveal")["objects"], json!([1, 3]));
    assert_eq!(event(&out, "clash")["winner"], 2);
}

#[test]
fn fateseal_reorders_opponents_library_without_moving_zone_identities() {
    let mut game = state();
    game["objects"] = json!([card(1, 1, 0), card(2, 1, 0), card(3, 1, 0), card(4, 1, 0)]);

    let result = apply(
        &game,
        json!({"kind":"fateseal","opponent":{"player":1},"count":3}),
        &[1, 1, 0, 1],
    );

    assert_eq!(library(&result, 1), [3, 4, 2, 1]);
    assert_eq!(event(&result, "lookTop")["viewer"], 0);
    assert_eq!(result["state"]["nextId"], 100);
}

#[test]
fn recruit_uses_card_actually_discarded_even_when_draw_was_prohibited() {
    let mut game = state();
    game["players"][0]["cantDraw"] = json!(true);
    let mut in_hand = card(1, 0, 0);
    in_hand["zone"] = json!("hand");
    game["objects"] = json!([in_hand]);
    let recruit = json!({"kind":"recruit","subject":"controller"});

    let spell = apply(&game, recruit.clone(), &[]);
    game["objects"][0]["front"]["types"] = json!(["land"]);
    let land = apply(&game, recruit, &[]);

    assert_eq!(
        spell["evaluated"][0]["front"]["subtypes"],
        json!(["Human", "Soldier"])
    );
    assert_eq!(spell["evaluated"][0]["front"]["colors"], json!([0]));
    assert_eq!(spell["evaluated"][0]["front"]["toughness"], 1);
    assert_eq!(land["evaluated"], json!([]));
}

#[test]
fn learning_discards_before_drawing_and_outside_requests_stop_at_checkpoint() {
    let mut game = state();
    game["objects"] = json!([card(1, 0, 0), card(2, 0, 0)]);
    game["objects"][1]["zone"] = json!("hand");
    let learn = json!({"kind":"learn","subject":"controller"});

    let rummage = apply(&game, learn.clone(), &[2]);
    let outside = apply(&game, learn, &[1]);

    assert_eq!(rummage["state"]["players"][0]["draws"], 1);
    assert_eq!(rummage["state"]["objects"][0]["card"], 1);
    assert_eq!(rummage["state"]["objects"][0]["zone"], "hand");
    assert_eq!(rummage["state"]["objects"][1]["zone"], "graveyard");
    assert_eq!(outside["status"], "unsupported");
    assert_eq!(outside["committed"], 0);
    assert_eq!(library(&outside, 0), [1]);
}

#[test]
fn healing_removes_only_damage_and_keeps_permanent_identity() {
    let mut game = state();
    game["objects"] = json!([creature(1, 0)]);
    game["objects"][0]["status"] = json!({"damage":3,"plus":2,"tapped":true});

    let result = apply(&game, json!({"kind":"heal","subject":{"object":1}}), &[]);

    let o = &result["evaluated"][0];
    assert_eq!(o["id"], 1);
    assert_eq!(o["status"]["damage"], 0);
    assert_eq!(o["status"]["tapped"], true);
    assert_eq!(o["status"]["plus"], 2);
}
