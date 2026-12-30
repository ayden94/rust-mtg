mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "nextId":100,"objects":[creature(1,0),creature(2,0),creature(3,1)]})
}

fn creature(id: u64, owner: u8) -> Value {
    json!({"id":id,"card":id,"zone":"battlefield","owner":owner,"controller":owner,
        "front":{"types":["creature"],"power":2,"toughness":2}})
}

fn run(operation: &str, state: Value, actions: Value, status: &str) -> Value {
    let input = json!({"operation":operation,"version":8,"state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(output.status.code(), Some(i32::from(status == "illegal")));
    out
}

fn command(effects: Value, choices: &[usize]) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"apply","effects":effects}})
}

fn apply(state: Value, effects: Value, choices: &[usize], status: &str) -> Value {
    run(
        "adjudicate",
        state,
        json!([command(effects, choices)]),
        status,
    )
}

fn events<'a>(out: &'a Value, name: &str) -> Vec<&'a Value> {
    out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == name)
        .map(|e| &e["details"])
        .collect()
}

#[test]
fn proliferate_both_heads_chooses_one_recipient_before_shared_loss_check() {
    let state = json!({"teams":[{},{"poison":14}]});
    let act = |choices: &[usize], status| {
        let effects =
            json!([{"type":"perform","instruction":{"kind":"proliferate","subject":"controller"}}]);
        run(
            "team",
            state.clone(),
            json!([command(effects, choices)]),
            status,
        )
    };

    let pending = act(&[1, 1], "choiceRequired");
    let out = act(&[1, 1, 1], "gameOver");

    assert_eq!(pending["actor"], 0);
    assert_eq!(pending["options"], json!([2, 3]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(events(&out, "poison")[0]["player"], 3);
    assert_eq!(out["state"]["teams"][1]["poison"], 15);
}

#[test]
fn populate_transformed_token_copies_both_faces_and_orientation_not_counters() {
    let mut state = game();
    let original = &mut state["objects"][0];
    original["token"] = json!(true);
    original["front"] = json!({"types":["artifact"],"name":"Egg"});
    original["back"] = json!({"types":["creature"],"name":"Bird","toughness":1});
    original["status"] = json!({"transformed":true,"plus":3});
    let effects =
        json!([{"type":"perform","instruction":{"kind":"populate","subject":"controller"}}]);

    let out = apply(state, effects, &[], "applied");

    let copy = &out["state"]["objects"][0];
    assert_eq!(copy["front"]["name"], "Egg");
    assert_eq!(copy["back"]["name"], "Bird");
    assert_eq!(copy["status"]["transformed"], true);
    assert_eq!(copy["status"]["plus"], 0);
}

#[test]
fn empty_choices_still_finish_populate_bolster_and_proliferate() {
    let mut state = game();
    state["objects"] = json!([creature(3, 1)]);
    let effects = json!([
        {"type":"perform","instruction":{"kind":"populate","subject":"controller"}},
        {"type":"perform","instruction":{"kind":"bolster","subject":"controller","count":3}},
        {"type":"perform","instruction":{"kind":"proliferate","subject":"controller"}}
    ]);

    let out = apply(state, effects, &[], "applied");

    assert!(events(&out, "tokenCreated").is_empty());
    assert_eq!(events(&out, "bolster")[0]["object"], Value::Null);
    assert_eq!(events(&out, "proliferate")[0]["selected"], json!([]));
}

#[test]
fn explore_many_replays_controller_choice_before_nonactive_and_uses_departed_identity() {
    let mut state = game();
    state["objects"][2]["front"]["triggers"] =
        json!([{"event":"explores","controlled":true,"effects":[]}]);
    let effects = json!([
        {"type":"move","subject":{"object":3},"zone":"graveyard"},
        {"type":"perform","instruction":{"kind":"exploreMany",
            "subjects":[{"object":3},{"object":1},{"object":2}]}}
    ]);

    let pending = apply(state.clone(), effects.clone(), &[], "choiceRequired");
    let out = apply(state, effects, &[1], "applied");

    assert_eq!(pending["options"], json!([1, 2]));
    assert_eq!(pending["events"], json!([]));
    let explored = events(&out, "explore");
    assert_eq!(explored[0]["object"], 2);
    assert_eq!(explored[1]["object"], 1);
    assert_eq!(explored[2], &json!({"object":3,"player":1}));
    assert!(events(&out, "triggered").is_empty());
}

#[test]
fn connive_many_impossible_draw_and_discard_still_trigger_but_zero_does_not() {
    let mut state = game();
    state["players"][0]["cantDraw"] = json!(true);
    state["players"][1]["cantDraw"] = json!(true);
    state["objects"][0]["front"]["triggers"] =
        json!([{"event":"connives","itself":true,"effects":[]}]);
    let effects = json!([
        {"type":"perform","instruction":{"kind":"connive","count":0,"subject":{"object":1}}},
        {"type":"perform","instruction":{"kind":"conniveMany","count":2,
            "subjects":[{"object":3},{"object":2},{"object":1}]}}
    ]);

    let out = apply(state, effects, &[1], "applied");

    let done = events(&out, "connive");
    assert_eq!(done.len(), 3);
    assert_eq!(done[0]["object"], 1);
    assert_eq!(done[2]["object"], 3);
    assert_eq!(out["state"]["stack"][0]["related"], 1);
    assert_eq!(events(&out, "triggered").len(), 1);
}

#[test]
fn departed_conniver_uses_last_controller_hand_not_new_card_identity() {
    let mut state = game();
    state["players"][1]["cantDraw"] = json!(true);
    state["objects"].as_array_mut().unwrap().push(json!({
        "id":4,"card":4,"zone":"hand","owner":1,"front":{"types":["instant"]}}));
    let effects = json!([
        {"type":"move","subject":{"object":3},"zone":"hand"},
        {"type":"perform","instruction":{"kind":"connive","subject":{"object":3}}}
    ]);

    let out = apply(state, effects, &[1], "applied");

    assert_eq!(events(&out, "discard")[0]["oldId"], 4);
    assert_eq!(events(&out, "connive")[0]["object"], 3);
    assert!(events(&out, "change").is_empty());
}

#[test]
fn amass_without_counters_binds_chosen_army_only_until_program_ends() {
    let mut state = game();
    for i in 0..2 {
        state["objects"][i]["front"]["subtypes"] = json!(["Army"]);
    }
    state["objects"][2]["front"]["triggers"] = json!([{"event":"amassed","effects":[]}]);
    let first = command(
        json!([
            {"type":"perform","instruction":{"kind":"amass","subject":"controller","count":0}},
            {"type":"tap","subject":"amassedArmy"}
        ]),
        &[1],
    );
    let second = command(json!([{"type":"untap","subject":"amassedArmy"}]), &[]);

    let out = run("adjudicate", state, json!([first, second]), "applied");

    assert_eq!(events(&out, "amass")[0]["subtype"], "Zombie");
    assert_eq!(out["state"]["objects"][1]["status"]["tapped"], true);
    assert_eq!(out["state"]["stack"][0]["related"], 2);
}

#[test]
fn amass_other_creature_type_then_adapt_does_not_add_more_counters() {
    let effects = json!([
        {"type":"perform","instruction":{"kind":"amass","subtype":"Goblin","count":2,"subject":"controller"}},
        {"type":"perform","instruction":{"kind":"adapt","count":5,"subject":"amassedArmy"}}
    ]);

    let out = apply(game(), effects, &[], "applied");

    assert_eq!(out["state"]["objects"][0]["status"]["plus"], 2);
    assert_eq!(events(&out, "adapt")[0]["amount"], 0);
}

#[test]
fn explore_target_moved_during_resolution_reveals_for_its_last_controller() {
    let mut state = game();
    state["objects"].as_array_mut().unwrap().push(json!({
        "id":4,"card":4,"zone":"library","owner":1,"front":{"types":["instant"]}}));
    state["stack"] = json!([{"source":1,"controller":0,"spell":false,
    "targetKind":"creature","targets":[{"object":3},{"object":90}],
    "effects":[
        {"type":"move","subject":{"target":0},"zone":"graveyard"},
        {"type":"perform","instruction":{"kind":"exploreMany","subjects":[{"target":0},{"target":1}]}}
    ]}]);
    let passes = |choices: &[usize]| {
        json!([{"actor":0,"action":{"type":"pass"}},
            {"actor":1,"action":{"type":"pass"},"choices":choices}])
    };

    let pending = run("adjudicate", state.clone(), passes(&[]), "choiceRequired");
    let out = run("adjudicate", state, passes(&[1]), "applied");

    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["shown"][0]["object"], 4);
    assert_eq!(
        events(&out, "explore"),
        vec![&json!({"player":1,"object":3})]
    );
    assert_eq!(out["state"]["objects"][0]["card"], 4);
    assert_eq!(out["state"]["objects"][0]["zone"], "graveyard");
}

#[test]
fn triggered_support_excludes_source_and_allows_stopping_before_limit() {
    let mut state = game();
    state["objects"][0]["front"]["triggers"] = json!([{
    "event":"proliferated","effects":[
        {"type":"perform","instruction":{"kind":"support","count":2}}
    ]}]);
    let effects =
        json!([{"type":"perform","instruction":{"kind":"proliferate","subject":"controller"}}]);

    let pending = apply(state.clone(), effects.clone(), &[], "choiceRequired");
    let out = apply(state, effects, &[1, 1], "applied");

    assert_eq!(pending["options"], json!([{"object":2},{"object":3},null]));
    assert_eq!(out["state"]["stack"][0]["targets"], json!([{"object":3}]));
}

#[test]
fn amass_lost_control_on_entry_still_completes_without_an_army_reference() {
    let mut state = game();
    state["objects"][0]["front"]["triggers"] = json!([{"event":"amassed","effects":[]}]);
    state["entry"] = json!([{"id":12,"effect":{"kind":"control","player":1}}]);
    let effects = json!([
        {"type":"perform","instruction":{"kind":"amass","count":2,"subject":"controller"}},
        {"type":"tap","subject":"amassedArmy"}
    ]);

    let out = apply(state, effects, &[], "applied");

    assert_eq!(events(&out, "amass")[0]["object"], Value::Null);
    assert_eq!(events(&out, "triggered")[0]["actor"], 0);
    assert!(events(&out, "change").is_empty());
}

#[test]
fn support_permanent_rejects_self_even_when_it_is_a_creature() {
    let mut state = game();
    state["stack"] = json!([{"source":1,"controller":0,"spell":false,
        "targetKind":"creature","targets":[{"object":1}],
        "effects":[{"type":"perform","instruction":{"kind":"support","count":1}}]}]);
    let passes = json!([{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]);

    let out = run("adjudicate", state, passes, "illegal");

    assert_eq!(out["reason"], "supportTargets");
}

#[test]
fn clash_many_exposes_both_reveals_before_deciding_and_binds_unique_winner() {
    let mut state = game();
    state["players"]
        .as_array_mut()
        .unwrap()
        .push(json!({"life":20}));
    for (id, owner, mana) in [(4, 0, 1), (5, 1, 3)] {
        state["objects"].as_array_mut().unwrap().push(json!({
            "id":id,"card":id,"zone":"library","owner":owner,"front":{"manaValue":mana}}));
    }
    let effects = json!([
        {"type":"action","instruction":{"kind":"clashPlayers","players":[2,1,0]}},
        {"type":"change","subject":"clashWinner","kind":"gainLife","amount":2}
    ]);

    let pending = apply(state.clone(), effects.clone(), &[], "choiceRequired");
    let out = apply(state, effects, &[0, 1], "applied");

    assert_eq!(pending["actor"], 0);
    assert_eq!(pending["shown"].as_array().unwrap().len(), 2);
    assert_eq!(events(&out, "clash")[0]["winner"], 1);
    assert_eq!(out["state"]["players"][1]["life"], 22);
}
