mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game(modes: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"nextId":10,
    "turn":3,"objects":[{"id":1,"card":1,"owner":0,"zone":"hand","front":{
        "types":["sorcery"],"spell":{"cost":{},"selection":{
            "chooser":"opponent","minModes":1,"maxModes":1,"modes":modes
        }}
    }}]})
}

fn cast(choices: &[usize], proposal: Value) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"cast","card":1,"proposal":proposal}})
}

fn run(state: &Value, actions: Value) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let result = ruling::response(&output.stdout);
    let failed = matches!(
        result["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    );
    assert_eq!(output.status.code(), Some(i32::from(failed)), "{result}");
    result
}

fn checkpoint(result: &Value, status: &str) {
    assert_eq!(result["status"], status, "{result}");
    assert_eq!(result["committed"], 0);
    assert_eq!(result["events"], json!([]));
    assert_eq!(result["state"]["stack"], json!([]));
    assert_eq!(result["state"]["nextId"], 10);
    assert_eq!(result["state"]["players"][0]["life"], 20);
}

#[test]
fn cast_controller_designates_local_opponent_then_replays_modes_and_own_targets() {
    let mut state = game(json!([{},{"groups":[{"min":1,"max":1,"kind":"opponent"}],
        "effects":[{"type":"change","subject":{"target":0},"kind":"loseLife","amount":2}]}]));
    state["players"] = json!([{"life":20},{"life":20},{"life":20},{"life":20}]);
    state["range"] = json!(1);
    let proposal = json!({"targets":[{"player":1}]});

    let first = run(&state, json!([cast(&[], proposal.clone())]));
    let second = run(&first["state"], json!([cast(&[1], proposal.clone())]));
    let done = run(&second["state"], json!([cast(&[1, 1], proposal)]));

    checkpoint(&first, "choiceRequired");
    assert_eq!(first["actor"], 0);
    assert_eq!(first["rule"], "700.2e");
    assert_eq!(first["options"], json!([{"chooser":1},{"chooser":3}]));
    checkpoint(&second, "choiceRequired");
    assert_eq!(second["actor"], 3);
    assert_eq!(second["options"], json!([{"modes":[0]},{"modes":[1]}]));
    assert_eq!(done["status"], "applied", "{done}");
    assert_eq!(done["state"]["stack"][0]["controller"], 0);
    assert_eq!(done["state"]["stack"][0]["targets"], json!([{"player":1}]));
    let actors: Vec<_> = done["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "choice")
        .map(|e| &e["details"]["actor"])
        .collect();
    assert_eq!(actors, [&json!(0), &json!(3)]);
}

#[test]
fn team_activation_falls_back_left_past_allies_and_departed_seats() {
    let mut state = game(json!([{},{"cost":{"life":2}}]));
    state["variant"] = json!("teams");
    state["players"] = json!([{"life":20,"team":0},{"life":20,"team":0},
        {"team":1,"lost":true},{"life":20,"team":1},{"life":20,"team":1},{"life":20,"team":0}]);
    state["range"] = json!(1);
    let object = &mut state["objects"][0];
    object["zone"] = json!("battlefield");
    object["controller"] = json!(0);
    object["front"] = json!({"types":["artifact"],"abilities":[object["front"]["spell"]]});
    let mut command = json!({"actor":0,"action":{
        "type":"activate","source":1,"ability":0,"proposal":{}}});

    let prompt = run(&state, json!([command]));
    command["choices"] = json!([1]);
    let done = run(&prompt["state"], json!([command]));

    checkpoint(&prompt, "choiceRequired");
    assert_eq!(prompt["actor"], 3);
    assert_eq!(done["status"], "applied", "{done}");
    assert_eq!(done["state"]["players"][0]["life"], 18);
    assert_eq!(done["state"]["players"][3]["life"], 20);
    assert_eq!(done["state"]["stack"][0]["spell"], false);
}

#[test]
fn repeated_options_filter_conditions_budget_distinct_targets_and_combined_costs() {
    let mut state = game(json!([
        {"weight":1,"cost":{"life":11}},{"weight":2,"cost":{"generic":2}},
        {"condition":{"additional":[0]}},{"groups":[{"kind":"creature","min":1,"max":1}]},
        {"groups":[{"kind":"opponent","min":2,"max":2}]},{"cost":{"discard":1}},
        {"cost":{"tap":true}},{"cost":{"required":[0,1,0,0,0,0]}},{}
    ]));
    let spell = &mut state["objects"][0]["front"]["spell"];
    spell["reduction"] = json!(1);
    spell["additional"] = json!([{}]);
    let selection = &mut spell["selection"];
    selection["minModes"] = json!(2);
    selection["maxModes"] = json!(2);
    selection["repeat"] = json!(true);
    selection["budget"] = json!(3);
    state["players"][0]["mana"] = json!([1, 0, 0, 0, 0, 0]);

    let prompt = run(&state, json!([cast(&[], json!({}))]));
    let done = run(
        &state,
        json!([cast(&[0], json!({"payment":[1,0,0,0,0,0]}))]),
    );

    checkpoint(&prompt, "choiceRequired");
    assert_eq!(prompt["actor"], 1);
    assert_eq!(
        prompt["options"],
        json!([{"modes":[0,1]},{"modes":[0,8]},{"modes":[1,8]},{"modes":[8,8]}])
    );
    assert_eq!(done["status"], "applied", "{done}");
    assert_eq!(done["state"]["players"][0]["life"], 9);
    assert_eq!(done["state"]["players"][0]["mana"][0], 0);
}

#[test]
fn illegal_designation_override_and_failed_payment_restore_cast_checkpoint() {
    let mut state = game(json!([{},{"cost":{"generic":1}}]));
    state["players"] = json!([{"life":20,"mana":[1,0,0,0,0,0]},{"life":20},{"life":20}]);
    for (command, reason) in [
        (cast(&[2], json!({})), "invalidChoice"),
        (cast(&[0, 2], json!({})), "invalidChoice"),
        (
            cast(&[], json!({"selection":{"modes":[1]}})),
            "controllerMode",
        ),
        (cast(&[1, 1], json!({})), "manaPayment"),
    ] {
        let result = run(&state, json!([command]));

        checkpoint(&result, "illegal");
        assert_eq!(result["reason"], reason);
        assert_eq!(result["state"]["objects"][0]["zone"], "hand");
    }
}

#[test]
fn no_feasible_combination_rejects_before_asking_controller() {
    let mut state = game(json!([{"cost":{"life":21}},{"groups":[
        {"kind":"spell","min":1,"max":1}]}]));
    state["players"] = json!([{"life":20},{"life":20},{"life":20}]);

    let rejected = run(&state, json!([cast(&[], json!({}))]));

    checkpoint(&rejected, "illegal");
    assert_eq!(rejected["reason"], "noLegalModes");
}

#[test]
fn forced_singleton_consumes_no_choice_and_replays_later_life_replacement() {
    let mut state = game(json!([{"cost":{"life":1},"effects":[
        {"type":"change","subject":"controller","kind":"gainLife","amount":3}]},
        {"condition":{"minX":1}}]));
    state["replacements"] = json!([{"id":5,"kind":"loseLife","optional":true,"rewrite":"prevent"}]);

    let prompt = run(&state, json!([cast(&[], json!({}))]));
    let done = run(
        &prompt["state"],
        json!([cast(&[1], json!({})),{"actor":0,"action":{"type":"pass"}},
            {"actor":1,"action":{"type":"pass"}}]),
    );

    checkpoint(&prompt, "choiceRequired");
    assert_ne!(prompt["rule"], "700.2e");
    assert_eq!(done["status"], "applied", "{done}");
    assert_eq!(done["state"]["players"][0]["life"], 23);
    assert!(done["events"].as_array().unwrap().iter().any(|event| {
        event["event"] == "modesChosen"
            && event["details"] == json!({"controller":0,"chooser":1,"modes":[0]})
    }));
}
