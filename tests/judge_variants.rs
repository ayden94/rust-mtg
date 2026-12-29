mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn state(players: Value) -> Value {
    json!({"players":players,"active":0,"priority":0,"turn":1,"nextId":100,"objects":[]})
}

fn run(game: &Value, actor: u8, action: Value, choices: &[usize]) -> Value {
    let input = json!({"version":8,"operation":"adjudicate","state":game,
        "actions":[{"actor":actor,"action":action,"choices":choices}]});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = ruling::response(&output.stdout);
    assert!(output.status.success(), "{response}");
    response
}

#[test]
fn concede_without_priority_overrides_both_loss_and_last_survivor_win_prohibitions() {
    let game = state(json!([{"life":20,"cantWin":true},{"life":20,"cantLose":true}]));

    let result = run(&game, 1, json!({"type":"concede"}), &[]);

    assert_eq!(result["status"], "gameOver");
    assert_eq!(result["state"]["outcome"], json!({"winners":[0]}));
    assert_eq!(result["state"]["players"][1]["lost"], true);
}

#[test]
fn check_simultaneous_losses_wrap_priority_and_preserve_turn_anchor_and_apnap() {
    let mut game = state(json!([{"life":0},{"life":20},{"life":20},{"life":0}]));
    game["active"] = json!(3);
    game["priority"] = json!(3);
    game["extraTurns"] = json!([3, 1, 0, 2]);
    game["waiting"] = json!([
        {"source":8,"controller":2,"spell":false,"targets":[],"effects":[]},
        {"source":9,"controller":0,"spell":false,"targets":[],"effects":[]},
        {"source":7,"controller":1,"spell":false,"targets":[],"effects":[]}
    ]);

    let result = run(&game, 3, json!({"type":"check"}), &[]);

    assert_eq!(result["status"], "applied");
    let after = &result["state"];
    assert_eq!(after["active"], 3);
    assert_eq!(after["priority"], 1);
    assert_eq!(after["extraTurns"], json!([1, 2]));
    assert_eq!(after["stack"].as_array().unwrap().len(), 2);
    assert_eq!(after["stack"][0]["controller"], 2);
    assert_eq!(after["stack"][1]["controller"], 1);
}

#[test]
fn concede_removes_owned_objects_reverts_layered_control_and_exiles_other_cards() {
    let mut game = state(json!([{"life":20},{"life":20},{"life":20}]));
    game["objects"] = json!([
        {"id":1,"card":1,"owner":0,"zone":"hand","front":{}},
        {"id":2,"card":2,"owner":0,"controller":1,"zone":"battlefield",
         "front":{"triggers":[{"event":"leaves","itself":true,"effects":[]}]}},
        {"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield","front":{}},
        {"id":4,"card":4,"owner":2,"controller":0,"zone":"battlefield","front":{}},
        {"id":5,"card":5,"owner":2,"controller":0,"zone":"stack","front":{}},
        {"id":6,"card":6,"owner":0,"controller":2,"zone":"stack","front":{}}
    ]);
    game["stack"] = json!([
        {"source":5,"controller":0,"spell":true,"targets":[],"effects":[]},
        {"source":6,"controller":2,"spell":true,"targets":[],"effects":[]},
        {"source":2,"controller":0,"spell":false,"targets":[],"effects":[]},
        {"source":2,"controller":2,"spell":false,"targets":[],"effects":[]}
    ]);
    game["layers"] = json!([
        {"id":7,"timestamp":1,"source":null,"selector":{"object":3},"changes":[{"control":2}]},
        {"id":8,"timestamp":2,"source":null,"selector":{"object":3},"changes":[{"control":0}]}
    ]);

    let result = run(&game, 0, json!({"type":"concede"}), &[]);

    assert_eq!(result["status"], "applied", "{result}");
    let objects = result["state"]["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 3);
    for card in [4, 5] {
        assert!(objects.iter().any(|o| o["card"] == card
            && o["zone"] == "exile"
            && o["id"].as_u64().unwrap() >= 100));
    }
    assert_eq!(result["evaluated"][0]["id"], 3);
    assert_eq!(result["evaluated"][0]["controller"], 2);
    assert_eq!(result["evaluated"][0]["status"]["sick"], true);
    let stack = result["state"]["stack"].as_array().unwrap();
    assert_eq!(stack.len(), 2);
    assert_eq!(stack[0]["controller"], 1);
    assert_eq!(stack[1]["controller"], 2);
}

#[test]
fn check_last_opposing_team_loss_includes_previously_eliminated_winner() {
    let mut game = state(json!([
        {"life":20,"team":1},{"life":0,"team":2},
        {"life":20,"team":1,"lost":true},{"life":0,"team":2}
    ]));
    game["variant"] = json!("teams");

    let result = run(&game, 0, json!({"type":"check"}), &[]);

    assert_eq!(result["status"], "gameOver");
    assert_eq!(result["state"]["outcome"], json!({"winners":[0,2]}));
}

#[test]
fn check_all_teams_losing_in_one_batch_draws() {
    let mut game = state(json!([
        {"life":0,"team":1},{"life":0,"team":2},{"life":0,"team":1},{"life":0,"team":2}
    ]));
    game["variant"] = json!("teams");

    let result = run(&game, 0, json!({"type":"check"}), &[]);

    assert_eq!(result["state"]["outcome"], "draw");
}

#[test]
fn check_commander_damage_eliminates_controller_and_lets_owner_replay_exile_choice() {
    let mut game = state(json!([
        {"life":20,"commanderDamage":{"8":21}},{"life":20},{"life":20}
    ]));
    game["variant"] = json!("commander");
    game["objects"] = json!([
        {"id":8,"card":8,"owner":1,"controller":0,"zone":"battlefield","commander":true,"front":{}}
    ]);

    let pending = run(&game, 0, json!({"type":"check"}), &[]);
    let result = run(&game, 0, json!({"type":"check"}), &[1]);

    assert_eq!(pending["status"], "choiceRequired", "{pending}");
    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["state"]["players"][0]["lost"], false);
    assert_eq!(pending["state"]["nextId"], 100);
    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][0]["lost"], true);
    assert_eq!(result["state"]["objects"][0]["zone"], "command");
    assert_eq!(result["state"]["objects"][0]["card"], 8);
}

#[test]
fn win_effect_respects_prohibition_without_preventing_another_players_win() {
    let game = state(json!([{"life":20,"cantWin":true},{"life":20}]));
    let action = json!({"type":"apply","effects":[
        {"type":"win","subject":{"player":0}},{"type":"win","subject":{"player":1}}
    ]});

    let result = run(&game, 0, action, &[]);

    assert_eq!(result["state"]["outcome"], json!({"winners":[1]}));
}
