#[path = "teams26/combat.rs"]
mod combat;
#[path = "teams26/decisions.rs"]
mod decisions;
mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game(step: &str) -> Value {
    json!({"players":[{"life":20,"team":9},{"life":20,"team":9},
        {"life":20,"team":4},{"life":20,"team":4}],"variant":"teams","teams26":{},
        "step":step,"active":0,"priority":0,"turn":1,"nextId":100,"objects":[]})
}

fn pass(seat: u8) -> Value {
    json!({"actor":seat,"action":{"type":"pass"}})
}

fn run(state: &Value, actions: Value, expected: &str) -> Value {
    let input = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let output = child.wait_with_output().unwrap();
    let result = ruling::response(&output.stdout);
    assert_eq!(result["status"], expected, "{input} -> {result}");
    assert_eq!(
        output.status.success(),
        !matches!(expected, "illegal" | "invalidState" | "invalidRequest")
    );
    result
}

#[test]
fn terminal_result_cannot_be_injected_through_a_shared_snapshot() {
    let mut state = game("upkeep");
    state["outcome"] = json!({"winners":[1]});

    let result = run(&state, json!([]), "invalidState");

    assert_eq!(result["reason"], "sharedTerminalInput");
}

#[test]
fn generated_team_rotations_skip_departed_primaries_and_visit_each_team_once() {
    for lost in [None, Some(0), Some(1), Some(3), Some(4), Some(5)] {
        let mut state = game("endStep");
        state["players"] = json!([{"team":9,"life":1},{"team":9,"life":1},{"team":2,"life":1},
            {"team":4,"life":1},{"team":4,"life":1},{"team":4,"life":1}]);
        if let Some(seat) = lost {
            state["players"][seat]["lost"] = json!(true);
        }
        let actors = [
            if lost == Some(1) { 0 } else { 1 },
            2,
            if lost == Some(5) { 4 } else { 5 },
        ];
        let primaries = [
            if lost == Some(0) { 1 } else { 0 },
            2,
            if lost == Some(3) { 4 } else { 3 },
        ];
        for start in 0..3 {
            state["active"] = json!(primaries[start]);
            state["priority"] = state["active"].clone();
            let actions: Vec<_> = (0..3)
                .map(|offset| pass(actors[(start + offset) % 3]))
                .collect();

            let result = run(&state, json!(actions), "applied");

            assert_eq!(result["committed"], 3);
            assert_eq!(result["state"]["turn"], 2);
            assert_eq!(result["state"]["active"], primaries[(start + 1) % 3]);
            assert_eq!(result["state"]["priority"], primaries[(start + 1) % 3]);
        }
    }
}

#[test]
fn import_rejects_split_teams_duplicate_passes_and_inconsistent_pools() {
    let mut split = game("upkeep");
    split["players"].as_array_mut().unwrap().swap(1, 2);
    let mut duplicate = game("upkeep");
    duplicate["priority"] = json!(2);
    duplicate["passed"] = json!([0, 1]);
    let mut pool = game("upkeep");
    pool["teams26"] = json!({"twoHeadedGiant":true});
    pool["players"][1]["poison"] = json!(4);

    for (state, reason) in [
        (split, "adjacentTeams"),
        (duplicate, "teamRepresentative"),
        (pool, "giantPool"),
    ] {
        assert_eq!(run(&state, json!([]), "invalidState")["reason"], reason);
    }
}

#[test]
fn teammates_play_their_own_lands_and_resolve_a_sorcery_after_two_passes() {
    let mut state = game("precombatMain");
    state["objects"] = json!([
        {"id":1,"card":1,"owner":0,"zone":"hand","front":{"types":["land"]}},
        {"id":2,"card":2,"owner":1,"zone":"hand","front":{"types":["land"],"manaLane":3}},
        {"id":3,"card":3,"owner":1,"zone":"hand","front":{"types":["sorcery"],"spell":{
            "cost":{"generic":1},"effects":[{"type":"change","kind":"gainLife","subject":"controller","amount":4}]}}}
    ]);
    let actions = json!([
        {"actor":1,"action":{"type":"playLand","object":2}},
        {"actor":0,"action":{"type":"playLand","object":1}},
        {"actor":1,"action":{"type":"cast","card":3,"proposal":{"manaSources":[100],"payment":[0,0,0,1,0,0]}}},
        pass(0),pass(3)
    ]);

    let result = run(&state, actions, "applied");

    assert_eq!(result["committed"], 5);
    assert_eq!(result["state"]["stack"], json!([]));
    assert_eq!(result["state"]["priority"], 0);
    assert_eq!(result["state"]["players"][0]["life"], 20);
    assert_eq!(result["state"]["players"][1]["life"], 24);
    for p in 0..2 {
        assert_eq!(result["state"]["players"][p]["landsPlayed"], 1);
    }
}

#[test]
fn a_teammate_cannot_pass_again_or_spend_a_partners_mana() {
    let mut state = game("precombatMain");
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield","front":{"types":["land"],"manaLane":0}}]);

    let result = run(&state, json!([pass(1), pass(0)]), "illegal");
    let mana = run(
        &state,
        json!([{"actor":1,"action":{"type":"mana","source":1}}]),
        "illegal",
    );

    assert_eq!(result["committed"], 1);
    assert_eq!(result["state"]["passed"], json!([0]));
    assert_eq!(result["state"]["priority"], 2);
    assert_eq!(mana["reason"], "notControlled");
    assert_eq!(mana["events"], json!([]));
}

#[test]
fn simultaneous_team_losses_and_prohibitions_follow_the_giant_thresholds() {
    let mut state = game("upkeep");
    state["teams26"] = json!({"twoHeadedGiant":true});
    let actions = json!([{"actor":0,"action":{"type":"apply","effects":[
        {"type":"change","kind":"damage","subject":{"player":0},"amount":20},
        {"type":"change","kind":"poison","subject":{"player":2},"amount":10},
        {"type":"change","kind":"poison","subject":{"player":3},"amount":5}
    ]}}]);
    let mut protected = state.clone();
    protected["players"][1]["cantLose"] = json!(true);

    let draw = run(&state, actions.clone(), "gameOver");
    let winner = run(&protected, actions, "gameOver");

    assert_eq!(draw["state"]["outcome"], "draw");
    assert_eq!(winner["state"]["outcome"], json!({"winners":[0,1]}));
    assert_eq!(winner["state"]["players"][1]["life"], 0);
    assert_eq!(winner["state"]["players"][2]["poison"], 15);
}

#[test]
fn primary_departure_preserves_turn_and_team_extra_turn_and_eventual_victory() {
    let mut state = game("endStep");
    state["extraTurns"] = json!([0]);
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"zone":"hand","front":{}}]);
    let actions = json!([{"actor":0,"action":{"type":"concede"}},pass(1),pass(3),
        {"actor":2,"action":{"type":"concede"}},{"actor":3,"action":{"type":"concede"}}]);

    let result = run(&state, actions, "gameOver");

    assert_eq!(result["committed"], 5);
    assert_eq!(result["state"]["turn"], 2);
    assert_eq!(result["state"]["active"], 1);
    assert_eq!(result["state"]["objects"], json!([]));
    assert_eq!(result["state"]["outcome"], json!({"winners":[0,1]}));
}

#[test]
fn giant_concession_ignores_loss_prohibition_and_removes_both_hands() {
    let mut state = game("upkeep");
    state["teams26"] = json!({"twoHeadedGiant":true});
    state["players"][2]["cantLose"] = json!(true);
    state["objects"] = json!([{"id":1,"card":1,"owner":2,"zone":"hand","front":{}},
                             {"id":2,"card":2,"owner":3,"zone":"hand","front":{}}]);

    let result = run(
        &state,
        json!([{"actor":3,"action":{"type":"concede"}}]),
        "gameOver",
    );

    assert_eq!(result["state"]["objects"], json!([]));
    assert_eq!(result["state"]["outcome"], json!({"winners":[0,1]}));
}
