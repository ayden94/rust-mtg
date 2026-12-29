mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, fuel: u64) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,
        "actions":actions,"fuel":fuel});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let result = ruling::response(&output.stdout);
    let rejected = matches!(
        result["status"].as_str(),
        Some("invalidState" | "invalidRequest" | "illegal")
    );
    assert_eq!(output.status.success(), !rejected, "{result}");
    result
}

fn state() -> Value {
    json!({"players":[{"life":20},{"life":20}],"objects":[],"active":0,
        "priority":0,"nextId":100,"turn":2})
}

fn apply(effects: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects}})
}

fn shield(n: u64) -> Value {
    json!({"type":"shield","instruction":{"kind":"next","subject":{"player":1},"amount":n}})
}

fn damage(n: u64) -> Value {
    json!({"type":"change","subject":{"player":1},"kind":"damage","amount":n})
}

fn creature(id: u64, owner: u8) -> Value {
    json!({"id":id,"card":id,"owner":owner,"controller":owner,"zone":"battlefield",
        "front":{"types":["creature"],"power":2,"toughness":5}})
}

#[test]
fn resolving_an_instant_only_shields_later_hits_and_preserves_unused_points() {
    let mut game = state();
    game["objects"] = json!([{"id":1,"card":1,"zone":"hand","owner":0,
        "front":{"types":["instant"],"spell":{"cost":{},"minTargets":1,"maxTargets":1,
        "effects":[{"type":"shield","instruction":{"kind":"next",
            "subject":{"target":0},"amount":3}}]}}}]);
    let actions = json!([
        apply(json!([damage(1)])),
        {"actor":0,"action":{"type":"cast","card":1,"proposal":{"targets":[{"player":1}]}}},
        {"actor":0,"action":{"type":"pass"}},
        {"actor":1,"action":{"type":"pass"}},
        apply(json!([damage(2)]))
    ]);

    let first = run(&game, actions, 4096);
    let second = run(&first["state"], json!([apply(json!([damage(3)]))]), 4096);

    assert_eq!(first["status"], "applied", "{first}");
    assert_eq!(first["state"]["players"][1]["life"], 19);
    assert_eq!(first["state"]["shields"][0]["remaining"], 1);
    assert_eq!(first["state"]["priority"], 0);
    assert_eq!(second["state"]["players"][1]["life"], 17);
    assert!(second["state"]["shields"].is_null());
}

#[test]
fn cleanup_expires_the_unused_balance_before_the_next_turn() {
    let mut game = state();
    game["step"] = json!("endStep");
    let actions = json!([
        apply(json!([shield(5)])),
        {"actor":0,"action":{"type":"pass"}},
        {"actor":1,"action":{"type":"pass"}},
        apply(json!([damage(2)]))
    ]);

    let result = run(&game, actions, 4096);

    assert_eq!(result["state"]["turn"], 3, "{result}");
    assert_eq!(result["state"]["players"][1]["life"], 18);
    assert!(result["state"]["shields"].is_null());
}

#[test]
fn affected_player_orders_doubling_and_prevention_from_the_same_checkpoint() {
    let mut game = state();
    game["replacements"] = json!([{"id":100,"kind":"damage","rewrite":{"multiply":2}}]);
    let mut command = apply(json!([damage(3)]));
    let prompt = run(&game, json!([apply(json!([shield(2)])), command]), 4096);

    assert_eq!(prompt["status"], "choiceRequired", "{prompt}");
    assert_eq!(prompt["actor"], 1);
    assert_eq!(prompt["options"], json!([100, 101]));
    assert_eq!(prompt["committed"], 1);
    assert_eq!(prompt["state"]["shields"][0]["remaining"], 2);
    command["choices"] = json!([0]);
    let doubled = run(&prompt["state"], json!([command]), 4096);
    command["choices"] = json!([1]);
    let prevented = run(&prompt["state"], json!([command]), 4096);
    assert_eq!(doubled["state"]["players"][1]["life"], 16);
    assert_eq!(prevented["state"]["players"][1]["life"], 18);
}

#[test]
fn redirection_rechecks_eligibility_and_changes_the_chooser() {
    let mut game = state();
    game["replacements"] = json!([
        {"id":11,"kind":"damage","target":{"player":1},"rewrite":{"redirect":{"player":0}}},
        {"id":12,"kind":"damage","target":{"player":0},"rewrite":"prevent"}
    ]);
    let mut ward = shield(4);
    ward["instruction"]["subject"] = json!("controller");
    let command = apply(json!([ward, damage(3)]));

    let result = run(&game, json!([command]), 4096);

    assert_eq!(result["status"], "choiceRequired", "{result}");
    assert_eq!(result["actor"], 0);
    assert_eq!(result["options"], json!([12, 100]));
    assert_eq!(result["events"], json!([]));
    assert_eq!(result["state"]["nextId"], 100);
}

#[test]
fn simultaneous_hits_allow_a_split_and_lifelink_uses_only_unprevented_damage() {
    let mut game = state();
    game["step"] = json!("combatDamage");
    game["objects"] = json!([creature(1, 0), creature(2, 0)]);
    game["objects"][0]["front"]["keywords"] = json!(["lifelink"]);
    game["objects"][1]["front"]["keywords"] = json!(["infect"]);
    game["combat"] = json!({"declared":true,"attacks":[
        {"attacker":1,"defender":{"player":1}},{"attacker":2,"defender":{"player":1}}]});
    let mut command = json!({"actor":0,"action":{"type":"assign","hits":[
        {"source":1,"victim":{"player":1},"amount":2},
        {"source":2,"victim":{"player":1},"amount":2}]}});
    let prompt = run(&game, json!([apply(json!([shield(2)])), command]), 4096);

    assert_eq!(prompt["status"], "choiceRequired", "{prompt}");
    assert_eq!(prompt["rule"], "615.7");
    assert_eq!(prompt["actor"], 1);
    assert_eq!(prompt["options"][1]["source"], 1);
    assert_eq!(prompt["options"][1]["prevent"], 1);
    assert_eq!(prompt["state"]["combat"]["assigned"], false);
    for n in 0..=2 {
        command["choices"] = json!([n]);
        let result = run(&prompt["state"], json!([command]), 4096);
        assert_eq!(result["status"], "applied", "{result}");
        assert_eq!(result["state"]["players"][0]["life"], 22 - n);
        assert_eq!(result["state"]["players"][1]["life"], 18 + n);
        assert_eq!(result["state"]["players"][1]["poison"], n);
        assert!(result["state"]["shields"].is_null());
    }
}

#[test]
fn snapshot_each_creature_does_not_follow_a_card_across_zones() {
    let mut game = state();
    game["objects"] = json!([creature(1, 0), creature(2, 1)]);
    let actions = json!([
        apply(json!([{"type":"shield","instruction":{"kind":"eachCreature","amount":3}}])),
        {"actor":0,"action":{"type":"move","object":2,"zone":"exile","player":1}},
        {"actor":1,"action":{"type":"move","object":102,"zone":"battlefield","player":1}},
        apply(json!([{"type":"fight","first":{"object":1},"second":{"object":103}}]))
    ]);

    let result = run(&game, actions, 4096);

    assert_eq!(result["status"], "applied", "{result}");
    let objects = result["state"]["objects"].as_array().unwrap();
    let damage =
        |id: u64| objects.iter().find(|o| o["id"] == id).unwrap()["status"]["damage"].clone();
    assert_eq!(damage(1), 0);
    assert_eq!(damage(103), 2);
    assert_eq!(result["state"]["shields"][0]["remaining"], 1);
}

#[test]
fn source_instance_uses_lki_and_prevents_only_the_first_matching_hit() {
    let mut game = state();
    game["objects"] = json!([creature(1, 0)]);
    game["objects"][0]["front"]["keywords"] = json!(["lifelink"]);
    game["objects"][0]["front"]["abilities"] = json!([{"cost":{},"effects":[
        {"type":"sacrifice","subject":"source"},damage(4),damage(1)
    ]}]);
    let actions = json!([
        apply(json!([{"type":"shield","instruction":{"kind":"nextFrom",
            "source":{"object":1},"subject":{"player":1}}},damage(2)])),
        {"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}},
        {"actor":0,"action":{"type":"pass"}},
        {"actor":1,"action":{"type":"pass"}}
    ]);

    let result = run(&game, actions, 4096);

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][0]["life"], 21);
    assert_eq!(result["state"]["players"][1]["life"], 17);
    assert!(result["state"]["shields"].is_null());
}

#[test]
fn malformed_snapshot_and_unknown_instruction_fields_are_rejected() {
    let mut game = state();
    let mut effect = shield(1);
    effect["instruction"]["extra"] = json!(true);
    let bad = run(&game, json!([apply(json!([effect]))]), 4096);
    assert_eq!(bad["status"], "invalidRequest");
    for (id, n) in [(0, 1), (100, 1), (12, 0), (11, 2)] {
        game["replacements"] = json!([{"id":11,"kind":"damage","rewrite":"prevent"}]);
        game["shields"] = json!([{"id":id,"controller":0,"target":{"player":1},"remaining":n}]);
        let result = run(&game, json!([]), 4096);
        assert_eq!(result["status"], "invalidState", "{result}");
    }
}

#[test]
fn fuel_stop_after_prevention_rolls_back_the_entire_instruction_sequence() {
    let actions = json!([apply(json!([shield(3), damage(1), damage(3)]))]);

    let result = run(&state(), actions, 6);

    assert_eq!(result["status"], "suspended", "{result}");
    assert_eq!(result["reason"], "fuel");
    assert_eq!(result["state"]["nextId"], 100);
    assert_eq!(result["events"], json!([]));
}

#[test]
fn recipient_only_shield_ignores_the_damage_sources_distance() {
    let mut game = state();
    game["range"] = json!(1);
    game["players"] = json!([{"life":20},{"life":20},{"life":20},{"life":20}]);
    let mut distant = shield(1);
    distant["instruction"]["subject"] = json!({"player":2});
    let actions = json!([
        apply(json!([distant,shield(2)])),
        {"actor":2,"action":{"type":"apply","effects":[damage(3)]}}
    ]);

    let result = run(&game, actions, 4096);

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][1]["life"], 19);
    assert!(result["state"]["shields"].is_null());
}

#[test]
fn global_prevention_needs_both_ends_of_a_hit_in_range() {
    let mut game = state();
    game["range"] = json!(1);
    game["players"] = json!([{"life":20},{"life":20},{"life":20},{"life":20}]);
    game["objects"] = json!([creature(1, 0)]);
    game["replacements"] = json!([{"id":11,"source":1,"kind":"damage","rewrite":"prevent"}]);
    let actions = json!([
        {"actor":2,"action":{"type":"apply","effects":[damage(3)]}},
        apply(json!([damage(2)]))
    ]);

    let result = run(&game, actions, 4096);

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][1]["life"], 17);
}

#[test]
fn protected_fighter_controller_can_save_the_shield_or_use_it_first() {
    let mut game = state();
    game["objects"] = json!([creature(1, 0), creature(2, 1)]);
    game["objects"][0]["front"]["colors"] = json!([3]);
    game["objects"][0]["front"]["keywords"] = json!(["lifelink"]);
    game["objects"][1]["front"]["protection"] = json!([{"color":3}]);
    let mut ward = shield(3);
    ward["instruction"]["subject"] = json!({"object":2});
    let mut command = apply(json!([ward,{"type":"fight","first":{"object":1},
        "second":{"object":2}}]));

    let prompt = run(&game, json!([command]), 4096);

    assert_eq!(prompt["status"], "choiceRequired", "{prompt}");
    assert_eq!(prompt["actor"], 1);
    assert_eq!(prompt["options"], json!([100, "protection"]));
    for (index, left) in [(0, 1), (1, 3)] {
        command["choices"] = json!([index]);
        let result = run(&prompt["state"], json!([command]), 4096);
        assert_eq!(result["status"], "applied", "{result}");
        assert_eq!(result["state"]["shields"][0]["remaining"], left);
        assert_eq!(result["state"]["players"][0]["life"], 20);
        assert_eq!(result["state"]["objects"][1]["status"]["damage"], 0);
    }
}

#[test]
fn shared_balance_with_an_overlapping_damage_rewrite_does_not_use_hit_order() {
    let mut game = state();
    game["step"] = json!("combatDamage");
    game["objects"] = json!([creature(1, 0), creature(2, 0)]);
    game["combat"] = json!({"declared":true,"attacks":[
        {"attacker":1,"defender":{"player":1}},{"attacker":2,"defender":{"player":1}}]});
    game["replacements"] = json!([{"id":11,"kind":"damage","rewrite":{"multiply":2}}]);
    let command = json!({"actor":0,"action":{"type":"assign","hits":[
        {"source":1,"victim":{"player":1},"amount":2},
        {"source":2,"victim":{"player":1},"amount":2}]}});

    let result = run(&game, json!([apply(json!([shield(3)])), command]), 4096);

    assert_eq!(result["status"], "unsupported", "{result}");
    assert_eq!(result["rule"], "616.1");
    assert_eq!(result["state"]["shields"][0]["remaining"], 3);
    assert_eq!(result["state"]["combat"]["assigned"], false);
}
