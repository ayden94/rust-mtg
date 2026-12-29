mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game(step: &str) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,
        "nextId":100,"objects":[],"step":step})
}

fn run(state: &Value, actions: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let response = ruling::response(&output.stdout);
    assert!(output.status.success(), "{response}");
    response
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn apply(actor: u8, effects: Value) -> Value {
    json!({"actor":actor,"action":{"type":"apply","effects":effects}})
}

fn gain(amount: u64) -> Value {
    json!({"type":"change","subject":"controller","kind":"gainLife","amount":amount})
}

fn schedule(kind: &str, event: &str, effects: Value) -> Value {
    json!({"type":"schedule","instruction":{"kind":kind,"trigger":{"event":event,"effects":effects}}})
}

#[test]
fn ordinary_intervening_if_checks_both_the_event_and_resolution() {
    let mut state = game("postcombatMain");
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"triggers":[{"event":"endStep","condition":{"kind":"lifeAtLeast","amount":40},
            "effects":[gain(5)]}]}}]);
    state["players"][0]["life"] = json!(39);
    let passes = json!([pass(0), pass(1)]);
    let lose = json!({"type":"change","kind":"loseLife","amount":1,"subject":"controller"});

    let missed = run(&state, passes.clone());
    state["players"][0]["life"] = json!(40);
    let queued = run(&state, passes.clone());
    let stopped = run(
        &queued["state"],
        json!([apply(0, json!([lose])), pass(0), pass(1)]),
    );
    let resolved = run(&queued["state"], passes);

    assert_eq!(missed["state"]["stack"], json!([]));
    assert_eq!(queued["state"]["stack"][0]["condition"]["amount"], 40);
    assert_eq!(stopped["state"]["stack"], json!([]));
    assert_eq!(stopped["state"]["players"][0]["life"], 39);
    assert_eq!(resolved["state"]["players"][0]["life"], 45);
}

#[test]
fn one_shot_ignores_prior_and_false_events_and_is_spent_before_resolution() {
    let state = game("precombatMain");
    let mut next = schedule("next", "gainLife", json!([gain(5)]));
    next["instruction"]["trigger"]["condition"] = json!({"kind":"lifeAtLeast","amount":23});
    let effects = json!([gain(1), next, gain(1), gain(1), gain(1)]);

    let result = run(&state, json!([apply(0, effects), pass(0), pass(1)]));

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["stack"], json!([]));
    assert_eq!(result["state"]["players"][0]["life"], 29);
    assert!(result["state"]["delayed"].is_null());
}

#[test]
fn cleanup_expires_repeated_listener_but_next_upkeep_survives() {
    let state = game("endStep");
    let repeat = schedule("eachThisTurn", "gainLife", json!([]));
    let next = schedule("next", "upkeep", json!([gain(2)]));
    let mut action = apply(0, json!([repeat, next, gain(1), gain(1)]));
    action["choices"] = json!([0]);

    let queued = run(&state, json!([action]));
    let result = run(
        &queued["state"],
        json!([
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            pass(1),
            pass(0)
        ]),
    );

    assert_eq!(queued["state"]["stack"].as_array().unwrap().len(), 2);
    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["step"], "upkeep");
    assert_eq!(result["state"]["players"][0]["life"], 24);
    assert_eq!(result["state"]["stack"], json!([]));
    assert!(result["state"]["delayed"].is_null());
}

#[test]
fn simultaneous_attack_choice_replays_from_undeclared_combat_and_binds_related() {
    let mut state = game("declareAttackers");
    state["objects"] = json!([1, 2].map(|id| json!({"id":id,"card":id,"owner":0,
        "controller":0,"zone":"battlefield","front":{"types":["creature"],"toughness":2}})));
    let next = schedule(
        "next",
        "attacks",
        json!([{"type":"move","subject":"related","zone":"exile"}]),
    );
    let setup = run(&state, json!([apply(1, json!([next]))]));
    let mut attack = json!({"actor":0,"action":{"type":"attack","attacks":[
        {"attacker":1,"defender":{"player":1}},{"attacker":2,"defender":{"player":1}}]}});

    let prompt = run(&setup["state"], json!([attack]));
    attack["choices"] = json!([1]);
    let result = run(&prompt["state"], json!([attack, pass(0), pass(1)]));

    assert_eq!(prompt["status"], "choiceRequired", "{prompt}");
    assert_eq!(prompt["rule"], "603.7b");
    assert_eq!(prompt["actor"], 1);
    assert_eq!(prompt["options"], json!([1, 2]));
    assert_eq!(prompt["state"], setup["state"]);
    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["objects"][0]["card"], 2);
    assert_eq!(result["state"]["objects"][0]["zone"], "exile");
    assert_eq!(result["state"]["stack"], json!([]));
}

#[test]
fn spell_listener_survives_stack_departure_and_joins_ordinary_apnap() {
    let mut state = game("postcombatMain");
    let next = schedule("next", "endStep", json!([gain(3)]));
    state["objects"] = json!([
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"triggers":[{"event":"endStep","effects":[]}]}},
        {"id":2,"card":2,"owner":0,"controller":1,"zone":"stack",
            "front":{"types":["instant"],"name":"Later"}}]);
    state["stack"] =
        json!([{"source":2,"controller":1,"spell":true,"targets":[],"effects":[next]}]);

    let result = run(&state, json!([pass(0), pass(1), pass(0), pass(1)]));

    assert_eq!(result["status"], "applied", "{result}");
    let stack = &result["state"]["stack"];
    assert_eq!(stack[0]["source"], 2);
    assert_eq!(stack[0]["controller"], 1);
    assert_eq!(stack[0]["lastKnown"]["name"], "Later");
    assert_eq!(stack[1]["source"], 1);
}

#[test]
fn activation_keeps_controller_but_damage_uses_departed_sources_last_controller() {
    let mut state = game("postcombatMain");
    let next = schedule(
        "next",
        "endStep",
        json!([{"type":"change","kind":"damage","subject":"controller","amount":2}]),
    );
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"keywords":["lifelink"],"abilities":[{"cost":{},"effects":[next]}]}}]);
    let activate =
        json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}});
    let steal = json!({"type":"modify","subject":{"object":1},"change":{"control":1}});
    let remove = json!({"type":"move","subject":{"object":1},"zone":"exile"});

    let result = run(
        &state,
        json!([
            activate,
            pass(0),
            pass(1),
            apply(1, json!([steal, remove])),
            pass(0),
            pass(1),
            pass(0),
            pass(1)
        ]),
    );

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][0]["life"], 18);
    assert_eq!(result["state"]["players"][1]["life"], 22);
}

#[test]
fn remembered_card_moved_again_before_resolution_is_not_followed() {
    let mut state = game("postcombatMain");
    state["objects"] = json!([{"id":1,"card":1,"owner":0,"zone":"exile","front":{}}]);
    let mut next = schedule(
        "next",
        "endStep",
        json!([{"type":"move","subject":"related","zone":"battlefield"}]),
    );
    next["instruction"]["remember"] = json!({"object":1});
    let queued = run(&state, json!([apply(0, json!([next])), pass(0), pass(1)]));
    let reexile = json!({"type":"move","subject":{"object":1},"zone":"exile"});

    let returned = run(&queued["state"], json!([pass(0), pass(1)]));
    let missed = run(
        &queued["state"],
        json!([apply(0, json!([reexile])), pass(0), pass(1)]),
    );

    assert_eq!(returned["state"]["objects"][0]["zone"], "battlefield");
    assert_eq!(missed["state"]["objects"][0]["zone"], "exile");
    assert_eq!(missed["state"]["objects"][0]["id"], 100);
}

#[test]
fn ambiguous_death_listener_stops_instead_of_taking_first_packet() {
    let state = game("precombatMain");
    let next = schedule("next", "dies", json!([]));

    let result = run(&state, json!([apply(0, json!([next]))]));

    assert_eq!(result["status"], "unsupported");
    assert_eq!(result["rule"], "603.7b");
    assert_eq!(result["committed"], 0);
}
