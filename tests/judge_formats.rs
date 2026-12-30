mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, fuel: u64, code: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(
        child.stdin.take().unwrap(),
        &json!({
            "version":8,"operation":"variant","state":state,"actions":actions,"fuel":fuel
        }),
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    let report = ruling::response(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{report}");
    report
}

fn game() -> Value {
    json!({"players":[{"life":20,"mana":[1,2,0,0,0,0]},{"life":20}],
        "active":0,"priority":0,"turn":1,"nextId":1,"objects":[]})
}

fn deck(start: usize, n: usize, kind: &str) -> Vec<Value> {
    (start..start + n)
        .map(|id| json!({"id":id,"name":format!("card-{id}"),"cardType":kind}))
        .collect()
}

fn planar() -> Value {
    let mut cards = deck(1, 10, "plane");
    cards[0]["cardType"] = json!("phenomenon");
    cards[2]["cardType"] = json!("phenomenon");
    let mut opening = game();
    opening["step"] = json!("untap");
    json!({"game":opening,"format":{"kind":"planechase","communal":false,
        "decks":[cards,deck(11,10,"plane")]}})
}

fn act(kind: &str) -> Value {
    json!({"actor":0,"action":{"kind":kind}})
}

fn start() -> Value {
    let mut state = run(
        &planar(),
        json!([act("startingPlane"), act("resumeExternal")]),
        10,
        0,
    )["state"]
        .clone();
    state["game"]["step"] = json!("precombatMain");
    state
}

#[test]
fn opening_rotates_skipped_phenomenon_without_encounter_and_rolls_back_on_fuel() {
    let state = planar();
    let actions = json!([act("startingPlane")]);

    let suspended = run(&state, actions.clone(), 2, 0);
    let done = run(&state, actions, 3, 0);

    assert_eq!(suspended["status"], "suspended");
    assert_eq!(suspended["events"], json!([]));
    assert_eq!(
        suspended["state"]["format"]["decks"],
        state["format"]["decks"]
    );
    assert_eq!(done["state"]["format"]["exposed"]["card"]["id"], 2);
    assert_eq!(done["state"]["format"]["decks"][0][8]["id"], 1);
    assert_eq!(done["events"].as_array().unwrap().len(), 2);
}

#[test]
fn walk_symbol_waits_for_resolution_then_encounter_waits_for_its_own_trigger() {
    let rolled = run(
        &start(),
        json!([{"actor":0,"action":{"kind":"roll","result":"planeswalker"}}]),
        1,
        0,
    );
    assert_eq!(rolled["state"]["format"]["exposed"]["card"]["id"], 2);
    assert_eq!(rolled["state"]["format"]["walkTrigger"], 0);
    let unresolved = run(
        &rolled["state"],
        json!([act("resumeExternal"),
        {"actor":0,"action":{"kind":"roll","result":"blank"}}]),
        2,
        1,
    );
    assert_eq!(unresolved["rule"], "901.9");

    let walked = run(
        &rolled["state"],
        json!([act("resumeExternal"), act("resolveWalk")]),
        2,
        0,
    );
    let checked = run(
        &walked["state"],
        json!([act("resumeExternal"),
        {"actor":0,"action":{"kind":"checkPhenomenon","sourceTriggerLive":true}},
        {"actor":0,"action":{"kind":"checkPhenomenon","sourceTriggerLive":false}}]),
        3,
        0,
    );

    assert_eq!(walked["events"][1]["event"], "encounter");
    assert_eq!(walked["state"]["format"]["walkTrigger"], Value::Null);
    assert_eq!(checked["events"][0]["event"], "phenomenonRemains");
    assert_eq!(checked["state"]["format"]["exposed"]["card"]["id"], 4);
}

#[test]
fn forced_chaos_does_not_increase_price_and_payment_choice_replays_atomically() {
    let state = start();
    let first = run(
        &state,
        json!([
            {"actor":0,"action":{"kind":"effectRoll","result":"chaos"}},act("resumeExternal"),
            {"actor":0,"action":{"kind":"roll","result":"blank"}},act("resumeExternal")
        ]),
        4,
        0,
    );
    let mut action = json!({"actor":0,"action":{"kind":"roll","result":"blank"}});
    let pending = run(&first["state"], json!([action]), 1, 0);

    action["choices"] = json!([1]);
    let paid = run(&pending["state"], json!([action]), 1, 0);

    assert_eq!(first["events"][0]["event"], "planarDieRolled");
    assert_eq!(first["events"][1]["event"], "chaosEnsues");
    assert_eq!(first["events"][3]["event"], "planarDieRolled");
    assert_eq!(first["events"][4]["event"], "blank");
    assert_eq!(
        first["state"]["format"]["exposed"],
        state["format"]["exposed"]
    );
    assert_eq!(pending["status"], "choiceRequired");
    assert_eq!(pending["state"], first["state"]);
    assert_eq!(pending["options"], json!([0, 1]));
    assert_eq!(
        paid["state"]["game"]["players"][0]["mana"],
        json!([1, 1, 0, 0, 0, 0])
    );
    assert_eq!(paid["state"]["format"]["rolls"], 2);
}

#[test]
fn walk_returns_the_old_plane_to_its_owner_before_drawing_from_the_new_controller() {
    let mut state = start();
    state["game"]["active"] = json!(1);
    state["game"]["priority"] = json!(1);
    state["game"]["turn"] = json!(2);

    let done = run(
        &state,
        json!([{"actor":1,"action":{"kind":"effectWalk"}}]),
        1,
        0,
    );

    assert_eq!(done["state"]["format"]["exposed"]["card"]["id"], 11);
    assert_eq!(done["state"]["format"]["decks"][0][9]["id"], 2);
}

fn schemes() -> Value {
    let mut cards = deck(1, 20, "scheme");
    cards[0]["cardType"] = json!("ongoingScheme");
    json!({"game":game(),"format":{"kind":"archenemy","archenemy":0,"deck":cards}})
}

#[test]
fn scheme_entry_precedes_priority_and_ongoing_survives_until_abandon() {
    let first = run(
        &schemes(),
        json!([act("beginPrecombatMain"), act("resumeExternal")]),
        2,
        0,
    );
    let checked = run(
        &first["state"],
        json!([
        {"actor":0,"action":{"kind":"checkSchemes","pending":false,"stacked":false}},
        act("beginPrecombatMain")]),
        2,
        1,
    );
    let abandoned = run(
        &checked["state"],
        json!([{"actor":0,"action":{"kind":"abandon","card":1}}]),
        1,
        0,
    );

    assert_eq!(first["events"][0]["details"]["controller"], 0);
    assert_eq!(first["state"]["game"]["stack"], json!([]));
    assert_eq!(checked["committed"], 1);
    assert_eq!(checked["state"]["format"]["exposed"][0]["id"], 1);
    assert_eq!(abandoned["state"]["format"]["deck"][19]["id"], 1);
}

#[test]
fn nonongoing_scheme_waits_for_all_scheme_triggers_before_bottoming() {
    let mut state = schemes();
    state["format"]["deck"][0]["cardType"] = json!("scheme");
    let done = run(
        &state,
        json!([act("beginPrecombatMain"),act("resumeExternal"),
            {"actor":0,"action":{"kind":"checkSchemes","pending":true,"stacked":false}},
            {"actor":0,"action":{"kind":"checkSchemes","pending":false,"stacked":true}},
            {"actor":0,"action":{"kind":"checkSchemes","pending":false,"stacked":false}}
        ]),
        5,
        0,
    );

    assert_eq!(done["events"][1]["details"]["bottomed"], json!([]));
    assert_eq!(done["events"][2]["details"]["bottomed"], json!([]));
    assert_eq!(done["events"][3]["details"]["bottomed"], json!([1]));
    assert_eq!(done["state"]["format"]["deck"][19]["id"], 1);
}

#[test]
fn invalid_composition_wrong_window_and_unacknowledged_card_text_never_commit() {
    let mut bad = planar();
    bad["format"]["decks"][0][9]["name"] = json!("card-1");
    assert_eq!(run(&bad, json!([]), 0, 1)["status"], "invalidState");
    let mut wrong = schemes();
    wrong["game"]["step"] = json!("postcombatMain");
    assert_eq!(
        run(&wrong, json!([act("beginPrecombatMain")]), 1, 1)["committed"],
        0
    );
    let blocked = run(
        &planar(),
        json!([act("startingPlane"),
        {"actor":0,"action":{"kind":"roll","result":"chaos"}}]),
        10,
        0,
    );
    assert_eq!(blocked["status"], "unsupported");
    assert_eq!(blocked["committed"], 1);
}

#[test]
fn rejected_payment_after_a_valid_lane_rolls_back_every_lane_and_preserves_passes() {
    let mut state = start();
    state["format"]["rollTurn"] = json!(1);
    state["format"]["rolls"] = json!(2);
    state["game"]["passed"] = json!([1]);
    let action =
        json!({"actor":0,"action":{"kind":"roll","result":"chaos","payment":[1,0,0,0,1,0]}});

    let report = run(&state, json!([action]), 1, 1);

    assert_eq!(report["status"], "illegal");
    assert_eq!(report["state"], state);
    assert_eq!(report["events"], json!([]));
    assert_eq!(report["remainingFuel"], 0);
}

#[test]
fn communal_deck_uses_new_controller_and_a_new_turn_resets_the_roll_price() {
    let mut state = start();
    state["format"]["communal"] = json!(true);
    let mut shared = deck(20, 19, "plane");
    shared[0]["cardType"] = json!("phenomenon");
    state["format"]["decks"] = json!([shared]);
    state["format"]["rollTurn"] = json!(1);
    state["format"]["rolls"] = json!(99);
    state["game"]["turn"] = json!(2);
    state["game"]["priority"] = json!(1);
    state["game"]["active"] = json!(1);

    let report = run(
        &state,
        json!([
            {"actor":1,"action":{"kind":"roll","result":"planeswalker"}},act("resumeExternal"),
            {"actor":1,"action":{"kind":"resolveWalk"}}
        ]),
        3,
        0,
    );

    assert_eq!(report["status"], "applied");
    assert_eq!(report["events"][0]["details"]["price"], 0);
    assert_eq!(report["state"]["format"]["decks"][0][18]["id"], 2);
    assert_eq!(report["state"]["format"]["exposed"]["card"]["id"], 20);
    assert_eq!(report["events"][4]["details"]["controller"], 1);
}

#[test]
fn unknown_fields_cannot_inject_a_scheme_effect_or_override_a_die_result() {
    let report = run(
        &schemes(),
        json!([{"actor":0,"action":{"kind":"beginPrecombatMain","effects":[]}}]),
        1,
        1,
    );

    assert_eq!(report["status"], "invalidRequest");
}
