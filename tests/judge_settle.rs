mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn state(objects: Vec<Value>) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":1,
        "nextId":100,"objects":objects})
}

fn object(id: u64, owner: u8, face: Value) -> Value {
    json!({"id":id,"card":id,"owner":owner,"controller":owner,"zone":"battlefield","front":face})
}

fn adjudicate(game: &Value, action: Value, choices: &[usize]) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":game,
        "actions":[{"actor":0,"action":action,"choices":choices}],"fuel":50000});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = ruling::response(&output.stdout);
    assert!(output.status.success(), "{response}");
    response
}

#[test]
fn simultaneous_deaths_keep_both_watchers_and_stack_nonactive_triggers_on_top() {
    let face =
        json!({"name":"Watcher","types":["creature"],"triggers":[{"event":"dies","effects":[]}]});
    let game = state(vec![object(1, 0, face.clone()), object(2, 1, face)]);

    let result = adjudicate(&game, json!({"type":"check"}), &[0, 0]);

    assert_eq!(result["status"], "applied", "{result}");
    let frames = result["state"]["stack"].as_array().unwrap();
    assert_eq!(frames.len(), 4);
    for (frame, (source, controller, related)) in
        frames
            .iter()
            .zip([(2, 1, 101), (2, 1, 100), (1, 0, 101), (1, 0, 100)])
    {
        assert_eq!(frame["source"], source);
        assert_eq!(frame["controller"], controller);
        assert_eq!(frame["related"], related);
        assert_eq!(frame["lastKnown"]["name"], "Watcher");
    }
    assert!(result["state"]["waiting"].as_array().unwrap().is_empty());
}

#[test]
fn self_dies_trigger_on_a_token_survives_the_token_ceasing() {
    let mut token = object(
        5,
        1,
        json!({"types":["creature"],"triggers":[{"event":"dies","itself":true,"effects":[]}]}),
    );
    token["token"] = json!(true);
    let game = state(vec![token]);

    let result = adjudicate(&game, json!({"type":"check"}), &[]);

    assert_eq!(result["status"], "applied", "{result}");
    assert!(result["state"]["objects"].as_array().unwrap().is_empty());
    assert_eq!(result["state"]["stack"][0]["source"], 5);
    assert_eq!(result["state"]["stack"][0]["related"], 100);
}

#[test]
fn legend_choice_replays_from_intact_board_and_only_chosen_legend_stays() {
    let face = json!({"legendary":true,"name":"Twins","types":["artifact"]});
    let game = state(vec![object(1, 0, face.clone()), object(2, 0, face)]);

    let pending = adjudicate(&game, json!({"type":"check"}), &[]);
    let result = adjudicate(&game, json!({"type":"check"}), &[1]);

    assert_eq!(pending["status"], "choiceRequired", "{pending}");
    assert_eq!(pending["state"]["nextId"], 100);
    assert_eq!(result["status"], "applied", "{result}");
    let objects = result["state"]["objects"].as_array().unwrap();
    assert!(objects
        .iter()
        .any(|o| o["id"] == 2 && o["zone"] == "battlefield"));
    assert!(objects
        .iter()
        .any(|o| o["card"] == 1 && o["zone"] == "graveyard"));
}

#[test]
fn newest_world_tie_removes_every_world_including_older_ones() {
    let mut worlds = Vec::new();
    for (id, owner, time) in [(1, 0, 1), (2, 1, 3), (3, 0, 3)] {
        let mut world = object(id, owner, json!({"world":true,"types":["enchantment"]}));
        world["status"] = json!({"timestamp":time});
        worlds.push(world);
    }

    let result = adjudicate(&state(worlds), json!({"type":"check"}), &[0]);

    assert_eq!(result["status"], "applied", "{result}");
    let objects = result["state"]["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 3);
    assert!(objects.iter().all(|o| o["zone"] == "graveyard"));
}

#[test]
fn protected_loss_and_indestructible_deathtouch_expire_at_first_check() {
    let mut survivor = object(
        1,
        0,
        json!({"types":["creature"],"toughness":1,"keywords":["indestructible"]}),
    );
    survivor["status"] = json!({"deathtouch":true,"damage":8,"plus":4,"minus":2});
    let mut game = state(vec![survivor]);
    game["players"][0]["cantLose"] = json!(true);
    game["players"][0]["failedDraw"] = json!(true);

    let result = adjudicate(&game, json!({"type":"check"}), &[]);

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][0]["failedDraw"], false);
    let status = &result["state"]["objects"][0]["status"];
    assert_eq!(status["deathtouch"], false);
    assert_eq!(status["plus"], 2);
    assert_eq!(status["minus"], 0);
}

#[test]
fn simultaneous_poison_and_empty_draw_losses_are_a_draw() {
    let mut game = state(vec![]);
    game["players"][0]["failedDraw"] = json!(true);
    game["players"][1]["poison"] = json!(10);

    let result = adjudicate(&game, json!({"type":"check"}), &[]);

    assert_eq!(result["status"], "gameOver", "{result}");
    assert_eq!(result["state"]["outcome"], "draw");
}

#[test]
fn commander_choice_only_applies_to_fresh_graveyard_or_exile_identity() {
    let mut commander = object(
        1,
        0,
        json!({"name":"Commander","types":["creature"],"toughness":1}),
    );
    commander["commander"] = json!(true);
    let mut game = state(vec![commander]);
    game["variant"] = json!("commander");
    let action =
        json!({"type":"apply","effects":[{"type":"move","subject":{"object":1},"zone":"exile"}]});

    let stayed = adjudicate(&game, action.clone(), &[0]);
    let checked = adjudicate(&stayed["state"], json!({"type":"check"}), &[]);
    let returned = adjudicate(&game, action, &[1]);

    assert_eq!(stayed["status"], "applied", "{stayed}");
    assert_eq!(checked["status"], "applied", "{checked}");
    assert_eq!(checked["state"]["objects"][0]["zone"], "exile");
    assert_eq!(returned["status"], "applied", "{returned}");
    assert_eq!(returned["state"]["objects"][0]["zone"], "command");
    assert_eq!(returned["state"]["objects"][0]["card"], 1);
    assert_eq!(returned["state"]["objects"][0]["id"], 101);
}
