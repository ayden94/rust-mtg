mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: Value, actions: Value, fuel: u64, code: i32) -> Value {
    let request = json!({"version":8,"operation":"team","state":state,
        "actions":actions,"fuel":fuel});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = ruling::response(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{response}");
    assert_eq!(response["version"], 8);
    response
}

#[test]
fn team_opening_keeps_two_shared_pools_and_four_private_hands() {
    let state = json!({"startingTeam":1,"teams":[{},{"members":[{"mana":[1,0,0,0,0,0]},{}]}]});

    let result = run(state, json!([]), 0, 0);

    assert_eq!(result["skipFirstDrawTeam"], 1);
    let teams = result["state"]["teams"].as_array().unwrap();
    assert_eq!(teams.len(), 2);
    for team in teams {
        assert_eq!(team["life"], 30);
        assert_eq!(team["poison"], 0);
        for member in team["members"].as_array().unwrap() {
            assert_eq!(member["handSize"], 7);
            assert!(member.get("life").is_none());
        }
    }
    assert_eq!(teams[1]["members"][0]["mana"][0], 1);
    assert_eq!(teams[1]["members"][1]["mana"][0], 0);
}

#[test]
fn team_damage_to_both_heads_is_individual_but_uses_one_life_total() {
    let actions = json!([{"actor":2,"action":{"type":"apply","effects":[
        {"type":"change","kind":"damage","subject":{"player":0},"amount":5},
        {"type":"change","kind":"damage","subject":{"player":1},"amount":6},
        {"type":"change","kind":"loseLife","subject":{"player":1},"amount":2}
    ]}}]);

    let result = run(json!({}), actions, 30, 0);

    assert_eq!(result["state"]["teams"][0]["life"], 17);
    let hits: Vec<_> = result["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "damage")
        .map(|e| &e["details"]["player"])
        .collect();
    assert_eq!(json!(hits), json!([0, 1]));
}

#[test]
fn team_infect_and_lifelink_cross_the_shared_poison_threshold_at_fifteen() {
    let actions = json!([
        {"actor":1,"action":{"type":"damage","player":3,"amount":14,"infect":true,"lifelink":true}},
        {"actor":0,"action":{"type":"damage","player":2,"amount":1,"infect":true}}
    ]);

    let result = run(json!({}), actions, 20, 0);

    assert_eq!(result["committed"], 2);
    assert_eq!(result["state"]["teams"][0]["life"], 44);
    assert_eq!(result["state"]["teams"][1]["life"], 30);
    assert_eq!(result["state"]["teams"][1]["poison"], 15);
    assert_eq!(result["state"]["outcome"], json!({"winners":[0,1]}));
}

#[test]
fn team_loss_and_poison_in_one_resolution_draw_without_intermediate_elimination() {
    let actions = json!([{"actor":3,"action":{"type":"apply","effects":[
        {"type":"change","kind":"loseLife","subject":{"player":0},"amount":30},
        {"type":"change","kind":"poison","subject":{"player":2},"amount":15}
    ]}}]);

    let result = run(json!({}), actions, 10, 0);

    assert_eq!(result["status"], "gameOver");
    assert_eq!(result["state"]["outcome"], "draw");
}

#[test]
fn team_joint_payment_exceeding_balance_restores_the_last_committed_checkpoint() {
    let actions = json!([
        {"actor":1,"action":{"type":"payLife","amounts":[12,8]}},
        {"actor":0,"action":{"type":"payLife","amounts":[6,5]}}
    ]);

    let result = run(json!({}), actions, 10, 1);

    assert_eq!(result["status"], "illegal");
    assert_eq!(result["committed"], 1);
    assert_eq!(result["state"]["teams"][0]["life"], 10);
    assert_eq!(result["events"].as_array().unwrap().len(), 1);
}

#[test]
fn team_prohibitions_extend_to_partner_but_do_not_prevent_damage_or_zero_payment() {
    let state = json!({"teams":[{"members":[{"cantLoseLife":true,"cantGetPoison":true},{}]},
        {"members":[{},{"cantGainLife":true}]}]});
    let actions = json!([
        {"actor":2,"action":{"type":"damage","player":1,"amount":6,"lifelink":true}},
        {"actor":2,"action":{"type":"damage","player":1,"amount":15,"infect":true}},
        {"actor":1,"action":{"type":"payLife","amounts":[0,0]}}
    ]);

    let result = run(state, actions, 10, 0);

    assert_eq!(result["committed"], 3);
    assert_eq!(result["events"][0]["event"], "damage");
    assert_eq!(result["state"]["teams"][0]["life"], 30);
    assert_eq!(result["state"]["teams"][0]["poison"], 0);
    assert_eq!(result["state"]["teams"][1]["life"], 30);
}

#[test]
fn team_concession_overrides_cant_lose_and_last_opponent_cant_win() {
    let state = json!({"teams":[{"members":[{"cantLose":true},{}]},
        {"members":[{"cantWin":true},{}]}]});
    let actions = json!([{"actor":1,"action":{"type":"concede"}}]);

    let result = run(state, actions, 10, 0);

    assert_eq!(result["state"]["outcome"], json!({"winners":[2,3]}));
}

#[test]
fn team_simultaneous_win_and_loss_from_different_heads_prefers_loss() {
    let actions = json!([{"actor":1,"action":{"type":"results","wins":[0],"losses":[1]}}]);

    let result = run(json!({}), actions, 10, 0);

    assert_eq!(result["state"]["outcome"], json!({"winners":[2,3]}));
}

#[test]
fn team_failed_draw_and_win_prohibitions_apply_to_the_entire_team() {
    let state =
        json!({"teams":[{"members":[{"cantLose":true,"cantWin":true},{"failedDraw":true}]},{}]});
    let actions = json!([{"actor":1,"action":{"type":"results","wins":[1],"losses":[]}}]);

    let result = run(state, actions, 10, 0);

    assert_eq!(result["status"], "applied");
    assert_eq!(
        result["state"]["teams"][0]["members"][1]["failedDraw"],
        false
    );
}

#[test]
fn team_setting_both_life_totals_requires_a_single_recipient_and_replay() {
    let mut actions =
        json!([{"actor":0,"action":{"type":"setLife","player":3,"life":9,"both":true}}]);

    let pending = run(json!({}), actions.clone(), 10, 0);

    assert_eq!(pending["status"], "choiceRequired");
    assert_eq!(pending["options"], json!([2, 3]));
    assert_eq!(pending["state"]["teams"][1]["life"], 30);
    actions[0]["choices"] = json!([1]);
    let result = run(pending["state"].clone(), actions, 10, 0);
    assert_eq!(result["state"]["teams"][1]["life"], 9);
    assert_eq!(result["events"][1]["details"]["player"], 3);
}

#[test]
fn team_exchange_between_opponents_uses_whole_pools_and_respects_either_prohibition() {
    let actions = json!([{"actor":1,"action":{"type":"exchangeLife","players":[1,3]}}]);
    let state = json!({"teams":[{"life":5},{"life":17}]});
    let blocked = json!({"teams":[{"life":5},{"life":17,"members":[{"cantLoseLife":true},{}]}]});

    let changed = run(state, actions.clone(), 1, 0);
    let unchanged = run(blocked, actions, 1, 0);

    assert_eq!(changed["state"]["teams"][0]["life"], 17);
    assert_eq!(changed["state"]["teams"][1]["life"], 5);
    assert_eq!(unchanged["state"]["teams"][0]["life"], 5);
    assert_eq!(unchanged["state"]["teams"][1]["life"], 17);
}

#[test]
fn team_poison_removal_by_either_head_cannot_remove_more_than_the_pool() {
    let state = json!({"teams":[{},{"poison":10}]});
    let actions = json!([{"actor":3,"action":{"type":"removePoison","player":2,"amount":20}}]);

    let result = run(state, actions, 1, 0);

    assert_eq!(result["events"][0]["details"]["amount"], 10);
    assert_eq!(result["state"]["teams"][1]["poison"], 0);
}

#[test]
fn team_life_overflow_and_exhausted_fuel_discard_all_staged_events() {
    let actions = json!([{"actor":1,"action":{"type":"apply","effects":[
        {"type":"change","kind":"damage","subject":{"player":3},"amount":4},
        {"type":"change","kind":"gainLife","subject":"controller","amount":9223372036854775807u64}
    ]}}]);

    for fuel in [2, 10] {
        let result = run(json!({}), actions.clone(), fuel, 0);

        assert_eq!(result["status"], "suspended");
        assert_eq!(result["events"], json!([]));
        assert_eq!(result["state"]["teams"][1]["life"], 30);
    }
}

#[test]
fn team_individual_priority_pass_is_not_a_team_pass() {
    let actions = json!([{"actor":0,"action":{"type":"pass"}}]);

    let result = run(json!({}), actions, 1, 0);

    assert_eq!(result["status"], "unsupported");
    assert_eq!(result["committed"], 0);
}

#[test]
fn team_import_rejects_nonexistent_starting_team() {
    let state = json!({"startingTeam":2});

    let result = run(state, json!([]), 1, 1);

    assert_eq!(result["status"], "invalidState");
}
