use super::*;

fn melee(n: usize) -> Value {
    let mut game = table(n);
    game["step"] = json!("cleanup");
    game["seats26"] = json!({"kind":"grandMelee","markers":{"focus":1,"others":[
        {"number":2,"active":4,"priority":4,"turn":2,"step":"cleanup"}]}});
    game
}

fn cleanup(marker: u8, actor: u8) -> Value {
    json!({"marker":marker,"actor":actor,"action":{"type":"cleanup","discard":[]}})
}

#[path = "departures.rs"]
mod departures;

#[test]
fn opening_distributes_numbered_markers_wrapping_and_begins_independent_turns() {
    for n in 10..=17 {
        let mut game = table(n);
        game["step"] = json!("untap");
        game["active"] = json!(n - 1);
        game["priority"] = json!(n - 1);
        game["turn"] = json!(1);
        game["seats26"] = json!({"kind":"grandMelee"});
        let result = play(
            &game,
            json!([{"actor":n-1,"marker":1,"action":{"type":"check"}},
            {"actor":3,"marker":2,"action":{"type":"check"}}]),
            "applied",
        );
        let markers = &result["state"]["seats26"]["markers"];
        assert_eq!(markers["focus"], 2);
        assert_eq!(result["state"]["active"], 3);
        assert_eq!(markers["others"].as_array().unwrap().len(), n / 4 - 1);
        assert_eq!(markers["others"][0]["step"], "upkeep");
        assert_eq!(markers["others"][0]["active"], n - 1);
    }
}

#[test]
fn marker_waits_then_wakes_when_the_leading_turn_finishes() {
    let game = melee(10);
    let waiting = play(&game, json!([cleanup(1, 0)]), "applied");
    let markers = &waiting["state"]["seats26"]["markers"];
    assert_eq!(markers["focus"], 2);
    assert_eq!(markers["others"][0]["active"], 1);
    assert_eq!(markers["others"][0]["blocked"], true);
    let rejected = play(
        &waiting["state"],
        json!([{"marker":1,"actor":1,"action":{"type":"check"}}]),
        "illegal",
    );
    assert_eq!(rejected["state"], waiting["state"]);
    let next = play(&waiting["state"], json!([cleanup(2, 4)]), "applied");
    assert_eq!(next["state"]["active"], 5);
    let other = &next["state"]["seats26"]["markers"]["others"][0];
    assert_eq!(other["blocked"], false);
    assert_eq!(other["turn"], 3);
    assert_eq!(other["step"], "untap");
}

#[test]
fn simultaneous_sba_departures_mark_the_lowest_candidate_until_cleanup() {
    let mut game = melee(9);
    game["players"][1]["life"] = json!(0);
    game["players"][6]["poison"] = json!(10);
    let result = play(
        &game,
        json!([{"actor":0,"action":{"type":"check"}}]),
        "applied",
    );
    assert_eq!(
        result["state"]["seats26"]["markers"]["removals"],
        json!([1])
    );
    let after = play(&result["state"], json!([cleanup(1, 0)]), "applied");
    assert_eq!(after["state"]["active"], 4);
    assert_eq!(after["state"]["seats26"]["markers"]["others"], json!([]));
    assert_eq!(after["state"]["seats26"]["markers"]["removals"], json!([]));
}

#[test]
fn departing_waiting_holder_passes_immediately_and_designation_removes_it() {
    let game = melee(9);
    let passed = play(
        &game,
        json!([cleanup(1,0),{"actor":1,"action":{"type":"concede"}}]),
        "applied",
    );
    assert_eq!(
        passed["state"]["seats26"]["markers"]["others"][0]["active"],
        2
    );
    let removed = play(
        &passed["state"],
        json!([{"actor":3,"action":{"type":"concede"}}]),
        "applied",
    );
    assert_eq!(removed["state"]["seats26"]["markers"]["others"], json!([]));
    assert_eq!(removed["state"]["active"], 4);
}

#[test]
fn adjacent_attack_left_is_not_interchangeable_with_attack_right() {
    let mut game = melee(10);
    game["step"] = json!("declareAttackers");
    game["objects"] = json!([creature(0)]);
    let wrong = play(&game, attack(0, 9), "illegal");
    assert_eq!(wrong["rule"], "803.1a");
    let correct = play(&game, attack(0, 1), "applied");
    assert_eq!(correct["state"]["objects"][0]["status"]["tapped"], true);
}

#[test]
fn cast_extends_priority_and_only_the_selected_stack_resolves() {
    let mut game = melee(10);
    game["step"] = json!("precombatMain");
    game["priority"] = json!(1);
    game["objects"] = json!([{"id":1,"card":1,"owner":1,"zone":"hand","front":{
        "types":["instant"],"spell":{"cost":{},"effects":[
            {"type":"change","subject":{"player":2},"kind":"damage","amount":3}]}}}]);
    let other = &mut game["seats26"]["markers"]["others"][0];
    other["step"] = json!("precombatMain");
    other["stack"] = json!([{"source":7,"controller":4,"spell":false,"effects":[],"targets":[]}]);
    let cast = play(
        &game,
        json!([{"actor":1,"marker":1,"action":{"type":"cast","card":1,"proposal":{}}},
        {"actor":1,"action":{"type":"pass"}}]),
        "applied",
    );
    assert_eq!(cast["state"]["priority"], 2);
    let mut passes = vec![json!({"actor":4,"marker":2,"action":{"type":"pass"}})];
    passes.extend([2, 9, 0].map(|i| json!({"actor":i,"marker":1,"action":{"type":"pass"}})));
    let result = play(&cast["state"], json!(passes), "applied");
    assert_eq!(result["state"]["players"][2]["life"], 17);
    assert_eq!(result["state"]["stack"], json!([]));
    let saved = &result["state"]["seats26"]["markers"]["others"][0];
    assert_eq!(saved["priority"], 5);
    assert_eq!(saved["stack"][0]["source"], 7);
}

#[test]
fn ambiguous_priority_requires_a_stack_choice_and_forbids_cross_stack_targets() {
    let mut game = melee(10);
    game["step"] = json!("precombatMain");
    game["priority"] = json!(2);
    game["stack"] = json!([{"source":7,"controller":1,"spell":false,"targets":[],"effects":[]}]);
    game["objects"] = json!([
        {"id":1,"card":1,"owner":2,"zone":"hand","front":{"types":["instant"],
            "spell":{"cost":{},"targetKind":"spell","minTargets":1,"maxTargets":1}}},
        {"id":2,"card":2,"owner":3,"controller":3,"zone":"stack","front":{"types":["instant"]}}
    ]);
    let other = &mut game["seats26"]["markers"]["others"][0];
    other["priority"] = json!(2);
    other["step"] = json!("upkeep");
    other["stack"] = json!([{"source":2,"controller":3,"spell":true,"targets":[],"effects":[]}]);
    let mut actions = json!([{"actor":2,"action":{"type":"cast","card":1,"proposal":{"targets":[{"object":2}]}}}]);
    let choice = play(&game, actions.clone(), "choiceRequired");
    assert_eq!(choice["rule"], "807.5b");
    assert_eq!(choice["options"], json!([{"marker":1},{"marker":2}]));
    actions[0]["choices"] = json!([0]);
    let wrong = play(&choice["state"], actions.clone(), "illegal");
    assert_eq!(wrong["state"], choice["state"]);
    assert_eq!(wrong["events"], json!([]));
    actions[0]["choices"] = json!([1]);
    let right = play(&choice["state"], actions, "applied");
    assert_eq!(right["state"]["seats26"]["markers"]["focus"], 2);
    assert_eq!(right["state"]["stack"][0]["targets"], json!([{"object":2}]));
}

#[test]
fn duplicate_designations_move_to_the_right_on_retirement() {
    let mut game = melee(12);
    game["seats26"]["markers"]["others"]
        .as_array_mut()
        .unwrap()
        .push(json!({"number":3,"active":8,"priority":8,"step":"cleanup","turn":2}));
    for p in [1, 2, 3, 5, 6] {
        game["players"][p]["life"] = json!(0)
    }
    let marked = play(
        &game,
        json!([{"actor":0,"action":{"type":"check"}}]),
        "applied",
    );
    assert_eq!(
        marked["state"]["seats26"]["markers"]["removals"],
        json!([1, 1])
    );
    let result = play(&marked["state"], json!([cleanup(1, 0)]), "applied");
    assert_eq!(
        result["state"]["seats26"]["markers"]["removals"],
        json!([3])
    );
}

#[test]
fn between_turn_extra_is_saved_until_the_recipient_gets_a_marker() {
    let mut game = melee(10);
    game["extraTurns"] = json!([1]);
    let result = play(&game, json!([cleanup(1, 0), cleanup(2, 4)]), "applied");
    let turn = &result["state"]["seats26"]["markers"]["others"][0];
    assert_eq!(turn["active"], 1);
    assert_eq!(turn["extraTurns"], json!([1]));
    assert_eq!(result["state"]["seats26"]["markers"]["deferred"], json!([]));
}

#[test]
fn incoherent_marker_spacing_and_remote_pass_history_are_not_playable() {
    for (active, priority, reason) in [(3, 3, "markerSpacing"), (4, 7, "markerPriority")] {
        let mut game = melee(10);
        let other = &mut game["seats26"]["markers"]["others"][0];
        other["active"] = json!(active);
        other["priority"] = json!(priority);
        let result = play(&game, json!([]), "invalidState");
        assert_eq!(result["reason"], reason);
    }
}

#[test]
fn unbound_trigger_can_choose_another_stack_without_switching_the_current_turn() {
    let mut game = melee(10);
    game["step"] = json!("precombatMain");
    game["priority"] = json!(2);
    game["stack"] = json!([{"source":7,"controller":1,"spell":false,"targets":[],"effects":[]}]);
    game["waiting"] = json!([{"source":9,"controller":2,"spell":false,"targets":[],"effects":[]}]);
    let other = &mut game["seats26"]["markers"]["others"][0];
    other["priority"] = json!(2);
    other["step"] = json!("upkeep");
    other["stack"] = json!([{"source":8,"controller":3,"spell":false,"targets":[],"effects":[]}]);
    let pending = play(
        &game,
        json!([{"actor":0,"action":{"type":"check"}}]),
        "choiceRequired",
    );
    assert_eq!(pending["actor"], 2);
    assert_eq!(pending["rule"], "807.5b");
    let result = play(
        &pending["state"],
        json!([{"actor":0,"choices":[1],"action":{"type":"check"}}]),
        "applied",
    );
    assert_eq!(result["state"]["active"], 0);
    assert_eq!(result["state"]["stack"][0]["source"], 7);
    assert_eq!(
        result["state"]["seats26"]["markers"]["others"][0]["stack"][0]["source"],
        9
    );
}

#[test]
fn marker_departure_retains_dead_anchor_and_only_local_successors_take_priority() {
    let mut game = melee(10);
    game["step"] = json!("precombatMain");
    let result = play(
        &game,
        json!([{"actor":0,"action":{"type":"concede"}},
        {"actor":1,"marker":1,"action":{"type":"pass"}}]),
        "applied",
    );
    assert_eq!(result["state"]["active"], 0);
    assert_eq!(result["state"]["priority"], 9);
    let next = play(
        &result["state"],
        json!([{"actor":9,"marker":1,"action":{"type":"pass"}}]),
        "applied",
    );
    assert_eq!(next["state"]["step"], "beginningCombat");
    assert_eq!(next["state"]["priority"], 1);
}
