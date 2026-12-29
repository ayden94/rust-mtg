mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game(step: &str) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,
        "turn":1,"nextId":100,"step":step,"objects":[]})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn cleanup(discard: &[u64]) -> Value {
    json!({"actor":0,"action":{"type":"cleanup","discard":discard}})
}

fn play(state: Value, actions: Vec<Value>, expected: &str) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let result: Value = ruling::response(&output.stdout);
    assert_eq!(result["status"], expected, "{result}");
    assert_eq!(output.status.code(), Some(i32::from(expected == "illegal")));
    result["state"].clone()
}

#[test]
fn first_two_player_upkeep_skips_draw_and_empties_both_pools() {
    let mut state = game("upkeep");
    state["players"][0]["mana"] = json!([1, 0, 0, 0, 0, 0]);
    state["players"][1]["mana"] = json!([0, 1, 0, 0, 0, 0]);

    let next = play(state, vec![pass(0), pass(1)], "applied");

    assert_eq!(next["step"], "precombatMain");
    assert_eq!(next["priority"], 0);
    for p in next["players"].as_array().unwrap() {
        assert_eq!(p["mana"], json!([0, 0, 0, 0, 0, 0]));
    }
}

#[test]
fn multiplayer_first_upkeep_draws_the_active_players_top_card() {
    let mut state = game("upkeep");
    state["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    state["objects"] = json!([
        {"id":1,"card":1,"owner":1,"zone":"library","front":{}},
        {"id":2,"card":2,"owner":0,"zone":"library","front":{}},
        {"id":3,"card":3,"owner":0,"zone":"library","front":{}}
    ]);

    let next = play(state, vec![pass(0), pass(1), pass(2)], "applied");

    assert_eq!(next["step"], "draw");
    assert_eq!(next["players"][0]["draws"], 1);
    assert_eq!(next["objects"][0]["card"], 2);
    assert_eq!(next["objects"][0]["zone"], "hand");
}

#[test]
fn no_attackers_skips_blockers_and_damage() {
    let mut state = game("declareAttackers");
    state["combat"] = json!({"declared":true});

    let next = play(state, vec![pass(0), pass(1)], "applied");

    assert_eq!(next["step"], "endCombat");
}

#[test]
fn double_strike_records_participants_before_assignment() {
    let mut state = game("declareBlockers");
    state["combat"] = json!({"declared":true,"assigned":true,
        "attacks":[{"attacker":1,"defender":{"player":1}}]});
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"types":["creature"],"toughness":2,"keywords":["doubleStrike"]}}]);

    let next = play(state, vec![pass(0), pass(1)], "applied");

    assert_eq!(next["step"], "firstDamage");
    assert_eq!(next["combat"]["firstStrikers"], json!([1]));
    assert_eq!(next["combat"]["assigned"], false);
}

#[test]
fn cleanup_discard_checks_distinct_cards_and_preserves_the_chosen_order() {
    let mut state = game("endStep");
    state["players"][0]["maxHand"] = json!(0);
    state["objects"] = json!([
        {"id":1,"card":1,"owner":0,"zone":"hand","front":{}},
        {"id":2,"card":2,"owner":0,"zone":"hand","front":{}}
    ]);
    let pending = play(state, vec![pass(0), pass(1)], "applied");
    let rejected = play(pending.clone(), vec![cleanup(&[1, 1])], "illegal");

    let next = play(pending.clone(), vec![cleanup(&[2, 1])], "applied");

    assert_eq!(pending["step"], "cleanup");
    assert_eq!(pending["cleanupPriority"], false);
    assert_eq!(pending, rejected);
    assert_eq!(next["step"], "upkeep");
    assert_eq!(next["objects"][0]["zone"], "graveyard");
    assert_eq!(next["objects"][0]["card"], 2);
    assert_eq!(next["objects"][1]["card"], 1);
}

fn boosted(toughness: i64, damage: u64) -> Value {
    let mut state = game("endStep");
    state["objects"] = json!([{"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
        "front":{"types":["creature"],"toughness":toughness},
        "status":{"tapped":true,"sick":true,"damage":damage}}]);
    state["layers"] = json!([{"id":2,"timestamp":2,"selector":{"object":1},"untilEnd":true,
        "changes":[{"adjust":{"power":0,"toughness":2}}]}]);
    state
}

#[test]
fn cleanup_removes_damage_together_with_the_boost_before_untap_and_upkeep() {
    let mut state = boosted(1, 2);
    state["objects"][0]["front"]["triggers"] =
        json!([{"event":"upkeep","controlled":true,"effects":[]}]);
    state["players"][1]["landsPlayed"] = json!(1);
    state["players"][0]["draws"] = json!(3);

    let next = play(state, vec![pass(0), pass(1)], "applied");

    assert_eq!(next["step"], "upkeep");
    assert_eq!(next["priority"], 1);
    assert_eq!(next["turn"], 2);
    assert_eq!(next["layers"], json!([]));
    assert_eq!(next["stack"][0]["source"], 1);
    assert_eq!(next["players"][0]["draws"], 0);
    assert_eq!(next["players"][1]["landsPlayed"], 0);
    let status = &next["objects"][0]["status"];
    assert_eq!(status["damage"], 0);
    assert_eq!(status["sick"], false);
    assert_eq!(status["tapped"], false);
}

#[test]
fn cleanup_death_opens_priority_then_repeats_cleanup_before_the_next_turn() {
    let state = boosted(0, 0);
    let mut pending = play(state, vec![pass(0), pass(1)], "applied");
    assert_eq!(pending["step"], "cleanup");
    assert_eq!(pending["cleanupPriority"], true);
    assert_eq!(pending["objects"][0]["zone"], "graveyard");
    pending["players"][0]["maxHand"] = json!(0);
    pending["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":2,"card":2,"owner":0,"zone":"hand","front":{}}));

    let next = play(pending, vec![pass(0), pass(1)], "applied");

    assert_eq!(next["step"], "cleanup");
    assert_eq!(next["cleanupPriority"], false);
    assert_eq!(next["turn"], 1);
}

#[test]
fn extra_turn_consumes_only_one_skip_and_still_clears_sickness() {
    let mut state = game("endStep");
    state["skipSteps"] = json!(["untap", "untap", "upkeep", "draw"]);
    state["extraTurns"] = json!([0]);
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"types":["land"]},"status":{"tapped":true,"sick":true}}]);

    let next = play(state, vec![pass(0), pass(1)], "applied");

    assert_eq!(next["step"], "precombatMain");
    assert_eq!(next["active"], 0);
    assert_eq!(next["turn"], 2);
    assert_eq!(next["skipSteps"], json!(["untap"]));
    assert_eq!(next["objects"][0]["status"]["tapped"], true);
    assert_eq!(next["objects"][0]["status"]["sick"], false);
}

#[test]
fn extra_turns_for_different_players_resume_after_the_original_regular_turn() {
    let mut state = game("endStep");
    state["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    state["extraTurns"] = json!([2, 1]);
    let until_end_step = [
        "upkeep",
        "draw",
        "precombatMain",
        "beginningCombat",
        "declareAttackers",
        "endCombat",
        "postcombatMain",
    ];
    state["skipSteps"] = json!(until_end_step.repeat(2));

    let first = play(state, vec![pass(0), pass(1), pass(2)], "applied");
    assert_eq!(first["active"], 2);
    assert_eq!(first["resumeAfter"], 0);
    assert_eq!(first["extraTurns"], json!([1]));
    let second = play(first, vec![pass(2), pass(0), pass(1)], "applied");
    assert_eq!(second["active"], 1);
    assert_eq!(second["resumeAfter"], 0);
    let regular = play(second, vec![pass(1), pass(2), pass(0)], "applied");

    assert_eq!(regular["turn"], 4);
    assert_eq!(regular["step"], "upkeep");
    assert_eq!(regular["priority"], 1);
    assert_eq!(regular["active"], 1);
    assert!(regular["resumeAfter"].is_null());
}

#[test]
fn departed_extra_player_never_begins_a_turn_or_consumes_a_skip() {
    let mut state = game("endStep");
    state["players"] = json!([{"life":20},{"lost":true},{"life":20}]);
    state["extraTurns"] = json!([1, 2]);
    state["skipSteps"] = json!(["upkeep", "draw"]);

    let next = play(state, vec![pass(0), pass(2)], "applied");

    assert_eq!(next["turn"], 2);
    assert_eq!(next["active"], 2);
    assert_eq!(next["step"], "precombatMain");
    assert_eq!(next["extraTurns"], json!([]));
    assert_eq!(next["resumeAfter"], 0);
}

#[test]
fn departed_active_player_finishes_combat_without_mandatory_actions() {
    let mut state = game("declareAttackers");
    state["players"] = json!([{"lost":true},{"life":20},{"life":20}]);
    state["priority"] = json!(1);
    state["combat"] = json!({"declared":true,"hadAttackers":true});

    let blockers = play(state, vec![pass(1), pass(2)], "applied");
    assert_eq!(blockers["step"], "declareBlockers");
    assert_eq!(blockers["priority"], 1);
    let damage = play(blockers, vec![pass(1), pass(2)], "applied");
    assert_eq!(damage["step"], "combatDamage");
    let end = play(damage, vec![pass(1), pass(2)], "applied");

    assert_eq!(end["step"], "endCombat");
    assert_eq!(end["active"], 0);
    assert_eq!(end["priority"], 1);
}

#[test]
fn removed_last_attacker_preserves_the_blocker_window() {
    let mut state = game("declareAttackers");
    state["combat"] = json!({"declared":true,"hadAttackers":true,"attacks":[]});

    let next = play(state, vec![pass(0), pass(1)], "applied");

    assert_eq!(next["step"], "declareBlockers");
    assert_eq!(next["combat"]["declared"], false);
    assert_eq!(next["combat"]["hadAttackers"], true);
}

#[test]
fn departed_active_discard_is_completed_by_the_next_live_seat() {
    let mut state = game("cleanup");
    state["players"] = json!([{"lost":true},{"life":20},{"life":20}]);
    state["priority"] = json!(1);
    state["resumeAfter"] = json!(1);
    let command = json!({"actor":1,"action":{"type":"cleanup","discard":[]}});

    let next = play(state, vec![command], "applied");

    assert_eq!(next["step"], "upkeep");
    assert_eq!(next["active"], 2);
    assert_eq!(next["priority"], 2);
}
