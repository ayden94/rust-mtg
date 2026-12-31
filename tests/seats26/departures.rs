use super::*;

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
