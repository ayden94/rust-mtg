use super::*;

fn three_markers(n: usize) -> Value {
    let mut game = melee(n);
    game["seats26"]["markers"]["others"]
        .as_array_mut()
        .unwrap()
        .push(json!({"number":3,"active":8,"priority":8,"step":"cleanup","turn":2}));
    game
}

fn concede(actor: u8, marker: u8) -> Value {
    json!({"actor":actor,"marker":marker,"action":{"type":"concede"}})
}

#[test]
fn last_running_marker_retires_into_the_only_clear_waiting_turn() {
    let prefix = json!([cleanup(2, 4), concede(2, 1), cleanup(1, 0), concede(9, 3)]);
    check_retirement(13, prefix, cleanup(3, 8), &[3]);
}

#[test]
fn duplicate_retirement_removes_the_designated_waiter_before_starting_a_turn() {
    let prefix = json!([
        concede(5, 2),
        concede(10, 2),
        cleanup(3, 8),
        cleanup(1, 0),
        concede(11, 2),
        concede(0, 2),
        concede(6, 2)
    ]);
    check_retirement(12, prefix, cleanup(2, 4), &[2, 1]);
}

fn check_retirement(seats: usize, prefix: Value, last: Value, removed: &[u8]) {
    let before = play(&three_markers(seats), prefix, "applied");
    let mut snapshot = before["state"].clone();
    let (marker, player) = if seats == 13 { (2, 5) } else { (3, 9) };
    let mut expected = None;
    for _ in 0..2 {
        let out = play(&snapshot, json!([last]), "applied");

        let state = &out["state"];
        let schedule = &state["seats26"]["markers"];
        assert_eq!(schedule["focus"], marker);
        assert_eq!(schedule["removals"], json!([]));
        assert_eq!(state["active"], player);
        assert_eq!(state["step"], "untap");
        if seats == 13 {
            assert_eq!(schedule["others"][0]["number"], 1);
            assert_eq!(schedule["others"][0]["active"], 1);
            assert_eq!(schedule["others"][0]["blocked"], true);
        } else {
            assert_eq!(schedule["others"], json!([]));
        }
        let history: Vec<_> = out["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["event"] == "markerRemoved" || e["event"] == "markerStarted")
            .map(|e| json!([e["event"], e["details"]["marker"]]))
            .collect();
        let mut declared: Vec<_> = removed
            .iter()
            .map(|id| json!(["markerRemoved", id]))
            .collect();
        declared.push(json!(["markerStarted", marker]));
        assert_eq!(history, declared);
        let check = json!([{"marker":marker,"actor":player,"action":{"type":"check"}}]);
        let resumed = play(state, check, "applied");
        assert_eq!(resumed["state"]["step"], "upkeep");
        if let Some(previous) = expected.replace(state.clone()) {
            assert_eq!(previous, *state);
        }
        snapshot["seats26"]["markers"]["others"]
            .as_array_mut()
            .unwrap()
            .reverse();
    }
}

#[test]
fn colocated_marker_retirement_is_independent_of_focus_and_stored_order() {
    let mut game = three_markers(15);
    let trace = |focus| {
        json!([
            cleanup(1, 0),
            concede(1, 2),
            concede(2, 2),
            concede(3, 2),
            concede(5, focus),
            cleanup(2, 4)
        ])
    };
    let first = play(&game, trace(2), "applied");

    for _ in 0..2 {
        for focus in [2, 3] {
            let result = play(&game, trace(focus), "applied");

            assert_eq!(result["state"], first["state"]);
            let markers = &result["state"]["seats26"]["markers"];
            assert_eq!(markers["focus"], 3);
            assert_eq!(markers["others"].as_array().unwrap().len(), 1);
            assert_eq!(markers["others"][0]["number"], 2);
            assert_eq!(markers["others"][0]["active"], 6);
            assert_eq!(markers["others"][0]["blocked"], true);
        }
        game["seats26"]["markers"]["others"]
            .as_array_mut()
            .unwrap()
            .reverse();
    }
}

#[test]
fn removing_a_waiting_marker_starts_the_cleared_turn_before_the_next_command() {
    let actions = json!([
        cleanup(1, 0),
        concede(1, 2),
        concede(2, 2),
        cleanup(2, 4),
        concede(6, 3)
    ]);

    let out = play(&three_markers(14), actions, "applied");

    let markers = &out["state"]["seats26"]["markers"];
    assert_eq!(markers["focus"], 3);
    let freed = &markers["others"][0];
    assert_eq!(freed["number"], 1);
    assert_eq!(freed["active"], 3);
    assert_eq!(freed["blocked"], false);
    assert_eq!(freed["step"], "untap");
    assert_eq!(freed["turn"], 3);
    let events: Vec<_> = out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "markerRemoved" || e["event"] == "markerStarted")
        .map(|e| (&e["event"], &e["details"]["marker"]))
        .collect();
    assert_eq!(
        events,
        [
            (&json!("markerRemoved"), &json!(2)),
            (&json!("markerStarted"), &json!(1))
        ]
    );
    let check = json!([{"marker":1,"actor":3,"action":{"type":"check"}}]);
    let resumed = play(&out["state"], check, "applied");
    assert_eq!(resumed["state"]["step"], "upkeep");
    assert_eq!(resumed["state"]["turn"], 3);
}

#[test]
fn unrelated_concession_preserves_the_same_passes_on_both_interleavings() {
    let mut game = table(10);
    game["step"] = json!("untap");
    game["turn"] = json!(1);
    game["objects"] = json!([{"id":1,"card":1,"owner":0,"zone":"library","front":{}}]);
    game["seats26"] = json!({"kind":"grandMelee"});
    let mut actions = vec![
        json!({"actor":0,"marker":1,"action":{"type":"check"}}),
        json!({"actor":4,"marker":2,"action":{"type":"check"}}),
        json!({"actor":0,"action":{"type":"pass"}}),
        json!({"actor":6,"action":{"type":"concede"}}),
        json!({"actor":1,"marker":1,"action":{"type":"pass"}}),
        json!({"actor":9,"marker":1,"action":{"type":"pass"}}),
    ];

    let focused = play(&game, json!(actions), "applied");
    actions.swap(1, 2);
    let saved = play(&game, json!(actions), "applied");

    assert_eq!(focused["state"]["step"], "draw");
    assert_eq!(focused["state"]["objects"][0]["zone"], "hand");
    assert_eq!(focused["state"], saved["state"]);
}

#[test]
fn waiting_turn_survives_consecutive_concessions_onto_an_active_holder() {
    let mut actions = vec![cleanup(1, 0)];
    actions.extend((1..=3).map(|p| json!({"actor":p,"action":{"type":"concede"}})));

    let out = play(&melee(11), json!(actions), "applied");

    assert_eq!(out["committed"], 4);
    assert_eq!(out["state"]["active"], 4);
    let queued = &out["state"]["seats26"]["markers"]["others"][0];
    assert_eq!(queued["active"], 4);
    assert_eq!(queued["blocked"], true);
    let next = play(&out["state"], json!([cleanup(2, 4)]), "applied");
    assert_eq!(next["state"]["active"], 5);
    let queued = &next["state"]["seats26"]["markers"]["others"][0];
    assert_eq!(queued["number"], 1);
    assert_eq!(queued["blocked"], true);
    assert_eq!(queued["active"], 4);
}
