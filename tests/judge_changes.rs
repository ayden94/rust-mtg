mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn adjudicate(state: Value, kind: &str, amount: u64, choices: Vec<usize>) -> Value {
    let effect = json!({"type":"change","subject":{"player":1},"kind":kind,"amount":amount});
    apply_effect(state, effect, choices)
}

fn apply_effect(state: Value, effect: Value, choices: Vec<usize>) -> Value {
    command(state, json!({"type":"apply","effects":[effect]}), choices)
}

fn command(state: Value, action: Value, choices: Vec<usize>) -> Value {
    let action = json!({"actor":0,"choices":choices,"action":action});
    let input = json!({"version":8,"operation":"adjudicate","state":state,"actions":[action]});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = ruling::response(&output.stdout);
    assert!(output.status.success(), "{response}");
    response
}

fn state() -> Value {
    json!({"players":[{"life":20},{"life":20}],"objects":[],"active":0,
           "priority":0,"nextId":100,"turn":1})
}

#[test]
fn overlapping_damage_rewrites_require_the_recipient_to_order_them() {
    let mut game = state();
    game["replacements"] = json!([
        {"id":10,"kind":"damage","rewrite":{"add":2}},
        {"id":11,"kind":"damage","rewrite":{"multiply":3}}
    ]);

    let pending = adjudicate(game.clone(), "damage", 1, vec![]);
    let first = adjudicate(game.clone(), "damage", 1, vec![0]);
    let second = adjudicate(game, "damage", 1, vec![1]);

    assert_eq!(pending["status"], "choiceRequired");
    assert_eq!(pending["state"]["players"][1]["life"], 20);
    assert_eq!(first["state"]["players"][1]["life"], 11);
    assert_eq!(second["state"]["players"][1]["life"], 15);
}

#[test]
fn declined_one_shot_draw_replacement_is_available_for_the_next_draw() {
    let mut game = state();
    game["objects"] = json!([
        {"id":1,"card":1,"owner":1,"zone":"library","front":{"name":"top"}},
        {"id":2,"card":2,"owner":1,"zone":"library","front":{"name":"second"}}
    ]);
    game["replacements"] = json!([
        {"id":10,"kind":"draw","rewrite":{"replace":"gainLife"},"once":true,"optional":true}
    ]);

    let result = adjudicate(game, "draw", 2, vec![0, 1]);

    assert_eq!(result["status"], "applied");
    let state = &result["state"];
    assert_eq!(state["players"][1]["draws"], 1);
    assert_eq!(state["players"][1]["life"], 21);
    let objects = state["objects"].as_array().unwrap();
    assert!(objects
        .iter()
        .any(|o| o["card"] == 1 && o["zone"] == "hand"));
    assert!(objects
        .iter()
        .any(|o| o["card"] == 2 && o["zone"] == "library"));
    assert_eq!(state["replacements"], json!([]));
}

#[test]
fn drawing_at_the_turn_limit_does_not_use_an_empty_library_replacement() {
    let mut game = state();
    game["players"][1]["drawLimit"] = json!(1);
    game["players"][1]["draws"] = json!(1);
    game["replacements"] = json!([
        {"id":10,"kind":"draw","rewrite":{"replace":"poison"},"once":true}
    ]);

    let result = adjudicate(game, "draw", 1, vec![]);

    assert_eq!(result["status"], "applied");
    assert_eq!(result["state"]["players"][1]["poison"], 0);
    assert_eq!(result["state"]["players"][1]["failedDraw"], false);
    assert_eq!(result["state"]["replacements"][0]["id"], 10);
}

#[test]
fn fighting_with_infect_and_lifelink_changes_counters_and_life_not_marked_damage() {
    let mut game = state();
    game["objects"] = json!([
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":2,"toughness":4,"keywords":["lifelink","infect"]}},
        {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
         "front":{"types":["creature"],"power":1,"toughness":4}}
    ]);
    game["replacements"] = json!([
        {"id":10,"kind":"gainLife","rewrite":{"multiply":2}},
        {"id":11,"kind":"damage","target":{"object":2},"rewrite":{"reduce":1}}
    ]);
    let fight = json!({"type":"fight","first":{"object":1},"second":{"object":2}});

    let result = apply_effect(game, fight, vec![]);

    assert_eq!(result["status"], "applied");
    assert_eq!(result["state"]["players"][0]["life"], 22);
    let objects = result["state"]["objects"].as_array().unwrap();
    let source = objects.iter().find(|o| o["id"] == 1).unwrap();
    let victim = objects.iter().find(|o| o["id"] == 2).unwrap();
    assert_eq!(source["status"]["damage"], 1);
    assert_eq!(victim["status"]["minus"], 1);
    assert_eq!(victim["status"]["damage"], 0);
}

#[test]
fn simultaneous_lifelink_gains_once_per_source_after_damage_prevention() {
    for companion in [false, true] {
        let mut game = state();
        game["step"] = json!("combatDamage");
        game["objects"] = json!([
            {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
             "front":{"types":["creature"],"power":4,"toughness":4,"keywords":["trample","lifelink"],
                      "triggers":[{"event":"gainLife","controlled":true,"effects":[]}]}},
            {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
             "front":{"types":["creature"],"power":0,"toughness":2}}
        ]);
        game["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}],
            "blocks":[{"attacker":1,"blocker":2}],"blocked":[1],"declared":true});
        game["replacements"] = json!([{"id":10,"kind":"gainLife","rewrite":{"add":1}}]);
        let mut hits = vec![
            json!({"source":1,"victim":{"object":2},"amount":2}),
            json!({"source":1,"victim":{"player":1},"amount":2}),
        ];
        if companion {
            game["replacements"].as_array_mut().unwrap().push(
                json!({"id":11,"kind":"damage","target":{"object":2},"rewrite":{"reduce":1}}),
            );
            game["objects"].as_array_mut().unwrap().push(json!({
                "id":3,"card":3,"owner":0,"controller":0,"zone":"battlefield",
                "front":{"types":["creature"],"power":1,"toughness":2,"keywords":["lifelink"]}
            }));
            game["combat"]["attacks"]
                .as_array_mut()
                .unwrap()
                .push(json!({"attacker":3,"defender":{"player":1}}));
            hits.push(json!({"source":3,"victim":{"player":1},"amount":1}));
        }

        let result = command(
            game,
            json!({"type":"assign","hits":hits}),
            if companion { vec![0] } else { vec![] },
        );

        assert_eq!(result["status"], "applied", "{result}");
        assert_eq!(
            result["state"]["players"][0]["life"],
            if companion { 26 } else { 25 }
        );
        assert_eq!(
            result["state"]["stack"].as_array().unwrap().len(),
            if companion { 2 } else { 1 }
        );
    }
}

#[test]
fn zero_poison_and_life_loss_do_not_apply_replacements_or_cause_loss() {
    for kind in ["poison", "loseLife"] {
        let mut game = state();
        game["players"][1] = json!({"life":1,"poison":9});
        game["replacements"] = json!([{"id":10,"kind":kind,"rewrite":{"add":1}}]);

        let result = adjudicate(game, kind, 0, vec![]);

        assert_eq!(result["status"], "applied");
        assert_eq!(result["state"]["players"][1]["lost"], false);
        assert_eq!(result["state"]["players"][1]["life"], 1);
        assert_eq!(result["state"]["players"][1]["poison"], 9);
    }
}
