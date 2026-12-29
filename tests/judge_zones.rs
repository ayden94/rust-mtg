mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn adjudicate(state: Value, actions: Value, exit: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("launch CLI");
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    serde_json::to_writer(child.stdin.take().expect("stdin"), &request).expect("write request");
    let output = child.wait_with_output().expect("response");
    let response: Value = ruling::response(&output.stdout);
    assert_eq!(output.status.code(), Some(exit), "{response}");
    response
}

fn game(zone: &str) -> Value {
    let mut obj = json!({"id":1,"card":1,"zone":zone,"owner":1,
        "front":{"name":"Fixture","types":["creature"],"power":2,"toughness":2}});
    if zone == "battlefield" {
        obj["controller"] = json!(0);
    }
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":1,
        "nextId":10,"objects":[obj]})
}

fn movement(object: u64, zone: &str) -> Value {
    json!({"actor":0,"action":{"type":"move","object":object,"zone":zone,"player":0,"bottom":false}})
}

#[test]
fn leave_battlefield_resets_status_and_uses_owner_zone() {
    let mut state = game("battlefield");
    state["objects"][0]["status"] = json!({"damage":1,"plus":3,"tapped":true,"timestamp":1});

    let response = adjudicate(state, json!([movement(1, "hand")]), 0);

    assert_eq!(response["status"], "applied");
    let obj = &response["state"]["objects"][0];
    assert_eq!(obj["owner"], 1);
    assert!(obj["controller"].is_null());
    assert_eq!(obj["zone"], "hand");
    assert_eq!(obj["id"], 10);
    assert_eq!(obj["card"], 1);
    assert_eq!(obj["status"]["damage"], 0);
    assert_eq!(obj["status"]["plus"], 0);
    assert_eq!(obj["status"]["tapped"], false);
    let moved = response["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["event"] == "moved")
        .unwrap();
    assert_eq!(moved["details"]["player"], 1);
    assert_eq!(moved["details"]["oldId"], 1);
    assert_eq!(moved["details"]["newId"], 10);
    assert_eq!(moved["details"]["to"], "hand");
}

#[test]
fn repeated_exile_or_command_renews_identity_and_rejects_stale_move() {
    for zone in ["exile", "command"] {
        let actions = json!([movement(1, zone), movement(1, "hand")]);

        let response = adjudicate(game(zone), actions, 1);

        assert_eq!(response["status"], "illegal");
        let obj = &response["state"]["objects"][0];
        assert_eq!(obj["id"], 10);
        assert_eq!(obj["zone"], zone);
        assert_eq!(obj["card"], 1);
    }
}

#[test]
fn library_reposition_changes_order_but_keeps_incarnation() {
    let mut state = game("library");
    let mut other = state["objects"][0].clone();
    other["id"] = json!(2);
    other["card"] = json!(2);
    state["objects"].as_array_mut().unwrap().push(other);
    let mut action = movement(1, "library");
    action["action"]["bottom"] = json!(true);

    let response = adjudicate(state, json!([action]), 0);

    assert_eq!(response["status"], "applied");
    assert_eq!(response["state"]["nextId"], 10);
    assert_eq!(response["state"]["objects"][0]["id"], 2);
    assert_eq!(response["state"]["objects"][1]["id"], 1);
}

#[test]
fn commander_hand_replacement_requests_owner_choice_before_changing_identity() {
    let mut state = game("battlefield");
    state["variant"] = json!("commander");
    state["objects"][0]["commander"] = json!(true);
    let mut action = movement(1, "hand");

    let pending = adjudicate(state.clone(), json!([action]), 0);

    assert_eq!(pending["status"], "choiceRequired");
    assert_eq!(pending["state"]["objects"][0]["id"], 1);
    assert_eq!(pending["state"]["nextId"], 10);

    action["choices"] = json!([1]);
    let applied = adjudicate(state, json!([action]), 0);
    assert_eq!(applied["status"], "applied");
    assert_eq!(applied["state"]["objects"][0]["zone"], "command");
    assert_eq!(applied["state"]["objects"][0]["id"], 10);
}

#[test]
fn planeswalker_entry_initializes_loyalty_and_new_timestamp() {
    let mut state = game("hand");
    state["objects"][0]["front"] = json!({"name":"Walker","types":["planeswalker"],"loyalty":4});

    let response = adjudicate(state, json!([movement(1, "battlefield")]), 0);

    assert_eq!(response["status"], "applied");
    let obj = &response["state"]["objects"][0];
    assert_eq!(obj["zone"], "battlefield");
    assert_eq!(obj["controller"], 0);
    assert_eq!(obj["status"]["loyalty"], 4);
    assert_eq!(obj["status"]["timestamp"], 10);
}

#[test]
fn dying_token_queues_lookback_trigger_before_ceasing_to_exist() {
    let mut state = game("battlefield");
    let obj = &mut state["objects"][0];
    obj["token"] = json!(true);
    obj["front"]["triggers"] = json!([{"event":"dies","itself":true,"effects":[]}]);

    let response = adjudicate(state, json!([movement(1, "graveyard")]), 0);

    assert_eq!(response["status"], "applied");
    assert_eq!(response["state"]["objects"], json!([]));
    let trigger = &response["state"]["stack"][0];
    assert_eq!(trigger["source"], 1);
    assert_eq!(trigger["controller"], 0);
    assert_eq!(trigger["related"], 10);
}

#[test]
fn moving_last_blocker_leaves_attacker_blocked() {
    let mut state = game("battlefield");
    let mut blocker = state["objects"][0].clone();
    blocker["controller"] = json!(1);
    blocker["id"] = json!(2);
    blocker["card"] = json!(2);
    state["objects"].as_array_mut().unwrap().push(blocker);
    state["step"] = json!("declareBlockers");
    state["combat"] = json!({"declared":true,"attacks":[{"attacker":1,"defender":{"player":1}}],
        "blocks":[{"attacker":1,"blocker":2}],"blocked":[1]});

    let response = adjudicate(state, json!([movement(2, "exile")]), 0);

    assert_eq!(response["status"], "applied");
    let combat = &response["state"]["combat"];
    assert_eq!(combat["blocks"], json!([]));
    assert_eq!(combat["blocked"], json!([1]));
    assert_eq!(combat["attacks"][0]["attacker"], 1);
}

#[test]
fn token_creation_avoids_physical_card_collision_and_uses_creator() {
    let mut state = game("hand");
    state["objects"][0]["card"] = json!(10);
    let action = json!({"actor":0,"action":{"type":"apply","effects":[{
        "type":"token","subject":{"player":1},"count":1,
        "face":{"name":"Pebble","types":["artifact"]}
    }]}});

    let response = adjudicate(state, json!([action]), 0);

    assert_eq!(response["status"], "applied");
    let token = &response["state"]["objects"][0];
    assert_eq!(token["token"], true);
    assert_eq!(token["owner"], 1);
    assert_eq!(token["controller"], 1);
    assert_eq!(token["zone"], "battlefield");
    assert_ne!(token["card"], 10);
}

#[test]
fn token_cannot_return_before_state_based_actions() {
    let mut state = game("battlefield");
    state["objects"][0]["token"] = json!(true);
    let action = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"move","subject":{"object":1},"zone":"exile"},
        {"type":"move","subject":{"object":10},"zone":"battlefield"}
    ]}});

    let response = adjudicate(state, json!([action]), 0);

    assert_eq!(response["status"], "applied");
    assert_eq!(response["state"]["objects"], json!([]));
    assert_eq!(response["state"]["nextId"], 11);
}

fn control_layer_game() -> Value {
    let mut state = game("battlefield");
    let mut creature = state["objects"][0].clone();
    creature["id"] = json!(2);
    creature["card"] = json!(2);
    state["objects"].as_array_mut().unwrap().push(creature);
    state["layers"] = json!([{"id":3,"timestamp":3,"source":1,
        "selector":{"object":2},"changes":[{"control":1}]}]);
    state
}

#[test]
fn control_layer_departure_prevents_immediate_attack_by_returned_creature() {
    let mut state = control_layer_game();
    state["step"] = json!("declareAttackers");
    let attack = json!({"actor":0,"action":{"type":"attack",
        "attacks":[{"attacker":2,"defender":{"player":1}}]}});

    let r = adjudicate(state, json!([movement(1, "exile"), attack]), 1);

    assert_eq!(r["status"], "illegal");
    assert_eq!(r["state"]["objects"][1]["status"]["sick"], true);
    assert_eq!(r["state"]["combat"]["attacks"], json!([]));
}

#[test]
fn control_layer_departure_removes_returned_blocker_without_unblocking_attacker() {
    let mut state = control_layer_game();
    let mut attacker = state["objects"][0].clone();
    attacker["id"] = json!(4);
    attacker["card"] = json!(4);
    state["objects"].as_array_mut().unwrap().push(attacker);
    state["step"] = json!("declareBlockers");
    state["combat"] = json!({"declared":true,"attacks":[{"attacker":4,"defender":{"player":1}}],
        "blocks":[{"attacker":4,"blocker":2}],"blocked":[4]});

    let r = adjudicate(state, json!([movement(1, "exile")]), 0);

    assert_eq!(r["status"], "applied");
    assert_eq!(r["state"]["combat"]["blocks"], json!([]));
    assert_eq!(r["state"]["combat"]["blocked"], json!([4]));
}

#[test]
fn departing_ability_source_records_evaluated_controller_not_frame_controller() {
    let mut state = control_layer_game();
    state["stack"] = json!([{"source":2,"controller":0,"spell":false,"effects":[],"targets":[]}]);

    let r = adjudicate(state, json!([movement(2, "exile")]), 0);

    assert_eq!(r["status"], "applied");
    let frame = &r["state"]["stack"][0];
    assert_eq!(frame["controller"], 0);
    assert_eq!(frame["lastController"], 1);
    assert_eq!(frame["lastKnown"]["name"], "Fixture");
}

#[test]
fn planeswalker_enters_with_replaced_loyalty() {
    let mut state = game("hand");
    state["objects"][0]["front"] = json!({"name":"Walker","types":["planeswalker"],"loyalty":3});
    state["replacements"] = json!([{"id":3,"kind":"loyalty","rewrite":{"multiply":2}}]);

    let r = adjudicate(state, json!([movement(1, "battlefield")]), 0);

    assert_eq!(r["status"], "applied");
    assert_eq!(r["state"]["objects"][0]["status"]["loyalty"], 6);
}

#[test]
fn simultaneous_token_entrants_each_observe_both_arrivals() {
    let face = json!({"name":"Watcher","types":["creature"],"power":1,"toughness":1,
        "triggers":[{"event":"enters","effects":[]}]});
    let action = json!({"actor":0,"choices":[0,0,0],"action":{"type":"apply","effects":[
        {"type":"token","subject":{"player":0},"count":2,"face":face}]}});

    let r = adjudicate(game("hand"), json!([action]), 0);

    assert_eq!(r["status"], "applied");
    let mut pairs: Vec<_> = r["state"]["stack"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["source"].as_u64().unwrap(),
                f["related"].as_u64().unwrap(),
            )
        })
        .collect();
    pairs.sort_unstable();
    assert_eq!(pairs, [(10, 10), (10, 11), (11, 10), (11, 11)]);
}
