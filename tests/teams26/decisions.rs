use super::*;

fn events(result: &Value, name: &str, key: &str) -> Vec<Value> {
    result["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == name)
        .map(|e| e["details"][key].clone())
        .collect()
}

#[test]
fn legend_sba_orders_teammates_then_asks_each_owner_and_rolls_back_a_bad_answer() {
    let mut state = game("upkeep");
    state["objects"] = Value::Array(
        (0..8)
            .map(|i| {
                json!({
                    "id":i+1,"card":i+1,"owner":i/2,"controller":i/2,"zone":"battlefield",
                    "front":{"legendary":true,"name":"Beacon","types":["artifact"]}
                })
            })
            .collect(),
    );
    let check = |choices: Value| json!([{"actor":0,"action":{"type":"check"},"choices":choices}]);
    let pending = run(&state, check(json!([1])), "choiceRequired");
    let invalid = run(&state, check(json!([1, 1, 0, 0, 0, 2])), "illegal");

    let result = run(&state, check(json!([1, 1, 0, 0, 0, 1])), "applied");

    assert_eq!(pending["rule"], "704.5j");
    assert_eq!(pending["actor"], 1);
    assert_eq!(invalid["state"], pending["state"]);
    assert_eq!(invalid["events"], json!([]));
    assert_eq!(events(&result, "choice", "actor"), vec![0, 1, 0, 2, 2, 3]);
    assert_eq!(
        events(&result, "stateBasedMove", "object"),
        vec![3, 2, 6, 7]
    );
}

#[test]
fn draw_each_finishes_one_players_draws_before_the_next_and_wraps_at_the_active_team() {
    let mut state = game("precombatMain");
    state["active"] = json!(2);
    state["priority"] = json!(2);
    state["objects"] = Value::Array(
        (0..8)
            .map(|i| {
                json!({
                    "id":i+1,"card":i+1,"owner":i/2,"zone":"library","front":{}
                })
            })
            .collect(),
    );
    let actions = json!([{"actor":0,"action":{"type":"apply","effects":[{"type":"teams26",
        "instruction":{"kind":"drawEach","count":2}}]},"choices":[1,0]}]);

    let result = run(&state, actions, "applied");

    assert_eq!(
        events(&result, "draw", "player"),
        vec![3, 3, 2, 2, 0, 0, 1, 1]
    );
    assert_eq!(result["state"]["nextId"], 108);
}

#[test]
fn extra_combat_then_skipped_opponent_turn_returns_to_original_team() {
    let state = game("postcombatMain");
    let actions = json!([{"actor":1,"action":{"type":"apply","effects":[
        {"type":"teams26","instruction":{"kind":"schedule","players":[1,0],"action":"extraCombatAndMain"}},
        {"type":"teams26","instruction":{"kind":"schedule","players":[2,3],"action":"skipTurn"}}]}},
        pass(1),pass(3),pass(1),pass(3),{"actor":0,"action":{"type":"attack","attacks":[]}},
        pass(1),pass(3),pass(1),pass(3),pass(1),pass(3),pass(1),pass(3)]);

    let result = run(&state, actions, "applied");

    assert_eq!(events(&result, "additionalCombat", "active"), vec![0]);
    assert_eq!(events(&result, "turnSkipped", "player"), vec![2]);
    assert_eq!(result["state"]["turn"], 2);
    assert_eq!(result["state"]["active"], 0);
    assert_eq!(result["state"]["step"], "upkeep");
}

#[test]
fn draw_order_replays_after_team_pass_and_replacement_applies_only_to_first_player() {
    let mut state = game("upkeep");
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"zone":"library","front":{}},
        {"id":2,"card":2,"owner":1,"zone":"library","front":{}}]);
    state["replacements"] = json!([{"id":1,"kind":"draw","once":true,"rewrite":"prevent"}]);
    let pending = run(&state, json!([pass(1), pass(2)]), "choiceRequired");
    let mut replay = pass(2);
    replay["choices"] = json!([1]);

    let result = run(&pending["state"], json!([replay]), "applied");

    assert_eq!(pending["actor"], 0);
    assert_eq!(pending["rule"], "805.6a");
    assert_eq!(pending["state"]["step"], "upkeep");
    assert_eq!(pending["state"]["nextId"], 100);
    assert_eq!(pending["committed"], 1);
    assert_eq!(events(&result, "turnDraw", "player"), vec![1, 0]);
    assert_eq!(events(&result, "draw", "player"), vec![0]);
    assert_eq!(result["state"]["objects"][0]["card"], 1);
}

#[test]
fn giant_first_draw_is_skipped_then_failed_draw_loses_for_both_after_partner_draws() {
    let mut state = game("upkeep");
    state["teams26"] = json!({"twoHeadedGiant":true});
    state["objects"] = json!([{"id":1,"card":1,"owner":1,"zone":"library","front":{}}]);
    let first = run(&state, json!([pass(1), pass(3)]), "applied");
    state["turn"] = json!(3);
    let mut second = pass(3);
    second["choices"] = json!([0]);

    let result = run(&state, json!([pass(0), second]), "gameOver");

    assert_eq!(first["state"]["step"], "precombatMain");
    assert_eq!(events(&result, "failedDraw", "player"), vec![0]);
    assert_eq!(events(&result, "draw", "player"), vec![1]);
    assert_eq!(result["state"]["outcome"], json!({"winners":[2,3]}));
}

#[test]
fn choice_of_one_active_player_is_made_by_resolving_controller() {
    let state = game("precombatMain");
    let mut command = json!({"actor":3,"action":{"type":"apply","effects":[{"type":"teams26",
        "instruction":{"kind":"activeChange","change":"loseLife","amount":5}}]}});
    let pending = run(&state, json!([command]), "choiceRequired");
    command["choices"] = json!([1]);

    let result = run(&state, json!([command]), "applied");

    assert_eq!(pending["actor"], 3);
    assert_eq!(pending["options"], json!([0, 1]));
    assert_eq!(result["state"]["players"][0]["life"], 20);
    assert_eq!(result["state"]["players"][1]["life"], 15);
}

#[test]
fn team_trigger_order_is_free_but_resolution_keeps_the_actual_controller() {
    let mut state = game("untap");
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"triggers":[{"event":"upkeep","controlled":true,"effects":[]}]}},
        {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
        "front":{"triggers":[{"event":"upkeep","controlled":true,"condition":{"kind":"yourTurn"},
            "effects":[{"type":"change","kind":"gainLife","subject":"controller","amount":2}]}]}},
        {"id":3,"card":3,"owner":3,"controller":3,"zone":"battlefield",
        "front":{"triggers":[{"event":"upkeep","teams26":{"opponentsOnly":true,"kind":"loseLife","amount":1},"effects":[]}]}}]);
    let mut check = json!({"actor":1,"action":{"type":"check"}});
    let pending = run(&state, json!([check]), "choiceRequired");
    check["choices"] = json!([1]);
    let other = run(&state, json!([check]), "choiceRequired");
    check["choices"] = json!([1, 0]);

    let result = run(
        &state,
        json!([
            check,
            pass(1),
            pass(3),
            pass(0),
            pass(2),
            pass(1),
            pass(2),
            pass(0),
            pass(3)
        ]),
        "applied",
    );

    assert_eq!(pending["rule"], "805.7");
    assert_eq!(pending["actor"], 0);
    assert_eq!(other["actor"], 2);
    assert_eq!(other["events"], json!([]));
    assert_eq!(
        events(&result, "putOnStack", "controller"),
        vec![1, 0, 3, 3]
    );
    assert_eq!(result["state"]["players"][0]["life"], 19);
    assert_eq!(result["state"]["players"][1]["life"], 21);
}

#[test]
fn cleanup_validates_each_hand_then_untaps_the_whole_next_team() {
    let mut state = game("endStep");
    state["players"][0]["maxHand"] = json!(0);
    state["players"][1]["maxHand"] = json!(1);
    state["objects"] = json!([
        {"id":1,"card":1,"owner":0,"zone":"hand","front":{}},
        {"id":2,"card":2,"owner":1,"zone":"hand","front":{}},
        {"id":3,"card":3,"owner":1,"zone":"hand","front":{}},
        {"id":4,"card":4,"owner":2,"controller":2,"zone":"battlefield","front":{},"status":{"tapped":true}},
        {"id":5,"card":5,"owner":3,"controller":3,"zone":"battlefield","front":{},"status":{"tapped":true,"sick":true}}]);
    let wrong = run(
        &state,
        json!([pass(0),pass(2),{"actor":0,"action":{"type":"cleanup","discard":[2,3]}}]),
        "illegal",
    );

    let result = run(
        &wrong["state"],
        json!([{"actor":0,"action":{"type":"cleanup","discard":[1,3]}}]),
        "applied",
    );

    assert_eq!(wrong["reason"], "discardCount");
    assert_eq!(wrong["state"]["nextId"], 100);
    assert_eq!(result["state"]["active"], 2);
    assert_eq!(result["state"]["priority"], 2);
    assert_eq!(result["state"]["step"], "upkeep");
    assert_eq!(events(&result, "untapped", "objects"), vec![json!([4, 5])]);
    assert_eq!(result["evaluated"][1]["status"]["sick"], false);
}

#[test]
fn a_single_instruction_gives_both_heads_one_extra_turn_and_skips_one_upkeep() {
    let mut state = game("endStep");
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"zone":"library","front":{}},
        {"id":2,"card":2,"owner":1,"zone":"library","front":{}}]);
    let schedule = |action: Value| json!({"type":"teams26","instruction":{"kind":"schedule","players":[0,1],"action":action}});
    let mut last = pass(3);
    last["choices"] = json!([1]);
    let actions = json!([{"actor":0,"action":{"type":"apply","effects":[
        schedule(json!("extraTurn")),schedule(json!({"skipStep":"upkeep"}))]}},pass(1),last]);

    let result = run(&state, actions, "applied");

    assert_eq!(result["state"]["extraTurns"], json!([]));
    assert_eq!(result["state"]["active"], 0);
    assert_eq!(result["state"]["turn"], 2);
    assert_eq!(result["state"]["step"], "draw");
    assert_eq!(events(&result, "draw", "player"), vec![1, 0]);
}
