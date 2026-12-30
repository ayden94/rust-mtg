mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, fuel: u64) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({"version":8,"operation":"adjudicate","state":state,
        "actions":actions,"fuel":fuel});
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let result = ruling::response(&output.stdout);
    let rejected = matches!(
        result["status"].as_str(),
        Some("illegal" | "invalidRequest" | "invalidState")
    );
    assert_eq!(output.status.success(), !rejected, "{result}");
    result
}

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"objects":[],"active":0,
        "priority":0,"turn":2,"nextId":100,"batchChoices":true})
}

fn creature(id: u64, controller: u8, keyword: &str) -> Value {
    json!({"id":id,"card":id,"zone":"battlefield","owner":controller,"controller":controller,
        "front":{"name":format!("Unit {id}"),"types":["creature"],"power":2,
            "toughness":5,"keywords":[keyword]}})
}

fn apply(effects: Value, choices: &[usize]) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects},"choices":choices})
}

fn tokens(choices: &[usize]) -> Value {
    apply(
        json!([{"type":"token","count":2,"subject":"controller",
            "face":{"name":"Mirror","types":["creature"],"power":1,"toughness":1}}]),
        choices,
    )
}

#[test]
fn simultaneous_copy_choices_exclude_peers_and_replay_from_one_snapshot() {
    let mut state = game();
    state["objects"] = json!([creature(1, 1, "lifelink"), creature(2, 1, "infect")]);
    state["entry"] = json!([
        {"id":3,"ownFace":"Mirror","effect":{"kind":"copyCreature","controlled":true}},
        {"id":4,"controller":0,"effect":{"kind":"control","player":1}},
        {"id":5,"ownFace":"Unit 1","effect":{"kind":"counters","counter":"plus","amount":2}},
        {"id":6,"ownFace":"Unit 2","effect":{"kind":"tapped"}}
    ]);

    let prompt = run(&state, json!([tokens(&[0])]), 4096);

    assert_eq!(prompt["status"], "choiceRequired", "{prompt}");
    assert_eq!(prompt["actor"], 1);
    assert_eq!(prompt["options"], json!([1, 2]));
    assert_eq!(prompt["events"], json!([]));
    assert_eq!(prompt["state"]["nextId"], 100);
    let bad = run(&state, json!([tokens(&[0, 2])]), 4096);
    assert_eq!(bad["status"], "illegal");
    assert_eq!(bad["state"], prompt["state"]);
    let result = run(&prompt["state"], json!([tokens(&[0, 1])]), 4096);
    assert_eq!(result["status"], "applied", "{result}");
    let objects = &result["state"]["objects"];
    assert_eq!(objects[1]["status"]["copy"]["name"], "Unit 1");
    assert_eq!(objects[1]["status"]["plus"], 2);
    assert_eq!(objects[0]["status"]["copy"]["name"], "Unit 2");
    assert_eq!(objects[0]["status"]["tapped"], true);
    assert_eq!(objects[0]["status"]["plus"], 0);
}

#[test]
fn simultaneous_entrants_without_an_old_original_cannot_copy_each_other() {
    let mut state = game();
    state["entry"] = json!([{"id":1,"effect":{"kind":"copyCreature"}}]);

    let result = run(&state, json!([tokens(&[])]), 4096);

    assert_eq!(result["status"], "applied", "{result}");
    for o in result["state"]["objects"].as_array().unwrap() {
        assert!(o["status"]["copy"].is_null());
    }
}

fn shield(terms: Value) -> Value {
    json!({"type":"shield","instruction":{"kind":"next","subject":{"player":1},
        "amount":3,"terms":terms}})
}

fn hit(n: u64) -> Value {
    json!({"type":"change","kind":"damage","subject":{"player":1},"amount":n})
}

fn combat() -> Value {
    let mut state = game();
    state["step"] = json!("combatDamage");
    state["objects"] = json!([creature(1, 0, "lifelink"), creature(2, 0, "infect")]);
    state["combat"] = json!({"declared":true,"attacks":[
        {"attacker":1,"defender":{"player":1}},{"attacker":2,"defender":{"player":1}}]});
    state["shields"] = json!([{"id":20,"controller":0,"target":{"player":1},
        "remaining":3,"terms":{"rider":{"kind":"gainPrevented"}}}]);
    state
}

fn assign(choices: &[usize]) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"assign","hits":[
        {"source":1,"victim":{"player":1},"amount":2},
        {"source":2,"victim":{"player":1},"amount":2}]}})
}

#[test]
fn shared_pool_competes_with_one_shot_and_aggregates_the_rider_after_damage() {
    let mut state = combat();
    state["replacements"] = json!([{"id":7,"once":true,"kind":"damage","rewrite":{"multiply":2}}]);

    let prompt = run(&state, json!([assign(&[])]), 4096);

    assert_eq!(prompt["actor"], 1, "{prompt}");
    assert_eq!(prompt["options"][0]["source"], 1);
    assert_eq!(prompt["options"][1]["source"], 2);
    assert_eq!(prompt["options"][2], 20);
    let split = run(&state, json!([assign(&[0])]), 4096);
    assert_eq!(split["rule"], "615.7");
    assert_eq!(split["state"], prompt["state"]);
    assert_eq!(split["events"], json!([]));
    let result = run(&state, json!([assign(&[0, 1])]), 4096);
    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][0]["life"], 25);
    assert_eq!(result["state"]["players"][1]["life"], 18);
    assert_eq!(result["state"]["players"][1]["poison"], 1);
    assert_eq!(result["state"]["replacements"], json!([]));
    let events = result["events"].as_array().unwrap();
    let riders: Vec<_> = events
        .iter()
        .filter(|e| e["event"] == "preventionRider")
        .collect();
    assert_eq!(riders.len(), 1);
    assert_eq!(riders[0]["details"]["prevented"], 3);
    assert_eq!(events.last().unwrap()["details"]["amount"], 3);
    let first = run(&state, json!([assign(&[2, 1])]), 4096);
    assert_eq!(first["state"]["players"][1]["poison"], 2);
    assert_eq!(first["state"]["players"][0]["life"], 23);
}

#[test]
fn fight_redirect_chain_combines_packets_before_source_allocation() {
    let mut state = game();
    state["objects"] = json!([creature(1, 0, "lifelink"), creature(2, 1, "infect")]);
    state["replacements"] = json!([
        {"id":7,"kind":"damage","target":{"object":1},"rewrite":{"redirect":{"player":0}}},
        {"id":8,"kind":"damage","target":{"player":0},"rewrite":{"redirect":{"player":1}}},
        {"id":9,"kind":"damage","target":{"object":2},"rewrite":{"redirect":{"player":1}}}
    ]);
    let effects =
        json!([shield(json!({})),{"type":"fight","first":{"object":1},"second":{"object":2}}]);

    let prompt = run(&state, json!([apply(effects.clone(), &[])]), 4096);

    assert_eq!(prompt["actor"], 1, "{prompt}");
    assert_eq!(prompt["rule"], "615.7");
    assert_eq!(prompt["state"]["nextId"], 100);
    assert_eq!(prompt["events"], json!([]));
    let result = run(&state, json!([apply(effects, &[0])]), 4096);
    assert_eq!(result["state"]["players"][0]["life"], 21);
    assert_eq!(result["state"]["players"][1]["life"], 19);
    assert_eq!(result["state"]["players"][1]["poison"], 0);
}

#[test]
fn redirect_cycle_uses_each_rule_once_per_packet() {
    let mut state = combat();
    state["replacements"] = json!([
        {"id":7,"kind":"damage","target":{"player":1},"rewrite":{"redirect":{"player":0}}},
        {"id":8,"kind":"damage","target":{"player":0},"rewrite":{"redirect":{"player":1}}}
    ]);

    let result = run(&state, json!([assign(&[0, 0, 0])]), 4096);

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(
        result["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["event"] == "replacement")
            .count(),
        4
    );
    assert_eq!(result["state"]["players"][0]["life"], 24);
}

#[test]
fn prevented_gain_reenters_replacements_and_impossible_rider_keeps_prevention() {
    let mut state = game();
    state["replacements"] = json!([{"id":7,"kind":"gainLife","rewrite":{"multiply":2}}]);
    let actions = json!([apply(
        json!([shield(json!({"rider":{"kind":"gainPrevented"}})), hit(2)]),
        &[]
    )]);

    let result = run(&state, actions.clone(), 4096);

    assert_eq!(result["state"]["players"][0]["life"], 24, "{result}");
    assert_eq!(result["state"]["shields"][0]["remaining"], 1);
    state["players"][0]["cantGainLife"] = json!(true);
    let blocked = run(&state, actions, 4096);
    assert_eq!(blocked["state"]["players"][0]["life"], 20);
    assert_eq!(blocked["state"]["players"][1]["life"], 20);
    assert_eq!(blocked["state"]["shields"][0]["remaining"], 1);
}

#[test]
fn shield_rider_choice_and_late_fuel_stop_restore_entire_command() {
    let mut state = game();
    state["replacements"] = json!([{"id":7,"optional":true,"kind":"gainLife","rewrite":"prevent"}]);
    let effects = json!([
        shield(json!({"rider":{"kind":"gainLife","amount":4}})),
        hit(5)
    ]);
    let prompt = run(&state, json!([apply(effects.clone(), &[])]), 4096);
    let actions = json!([apply(effects, &[0])]);
    let complete = run(&state, actions.clone(), 4096);

    let stop = run(
        &state,
        actions,
        4095 - complete["remainingFuel"].as_u64().unwrap(),
    );

    assert_eq!(prompt["status"], "choiceRequired");
    assert_eq!(complete["state"]["players"][0]["life"], 24);
    assert_eq!(complete["state"]["players"][1]["life"], 18);
    assert_eq!(stop["status"], "suspended");
    assert_eq!(stop["state"], prompt["state"]);
    assert_eq!(stop["events"], json!([]));
    assert_eq!(stop["state"]["nextId"], 100);
}

#[test]
fn typed_durations_expire_at_distinct_boundaries_without_erasing_game_effects() {
    let mut state = game();
    state["step"] = json!("combatDamage");
    state["combat"] = json!({"declared":true,"assigned":true});
    state["entry"] = json!([{"id":1,"duration":"endOfCombat","effect":{"kind":"tapped"}}]);
    state["replacements"] =
        json!([{"id":2,"duration":"endOfStep","kind":"draw","rewrite":"prevent"}]);
    let effects = json!([
        shield(json!({"duration":"endOfStep"})),
        shield(json!({"duration":"endOfCombat"})),
        shield(json!({"duration":"endOfTurn"})),
        shield(json!({"duration":"game"}))
    ]);
    let pass = json!([{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]);
    let start = run(&state, json!([apply(effects, &[])]), 4096);

    let end = run(&start["state"], pass.clone(), 4096);

    assert_eq!(end["state"]["step"], "endCombat", "{end}");
    assert_eq!(end["state"]["shields"][0]["id"], 101);
    assert_eq!(end["state"]["replacements"], json!([]));
    let main = run(&end["state"], pass.clone(), 4096);
    assert_eq!(main["state"]["shields"][0]["id"], 102);
    assert!(main["state"]["entry"].is_null());
    let last = run(&main["state"], pass.clone(), 4096);
    let next = run(&last["state"], pass, 4096);
    assert_eq!(next["state"]["turn"], 3);
    assert_eq!(next["state"]["shields"][0]["id"], 103);
}

#[test]
fn unknown_riders_and_contradictory_durations_are_rejected() {
    let mut state = game();
    let bad = shield(json!({"rider":{"kind":"gainPrevented","amount":1}}));

    let rejected = run(&state, json!([apply(json!([bad]), &[])]), 4096);

    assert_eq!(rejected["status"], "invalidRequest");
    state["replacements"] = json!([{"id":7,"kind":"damage","rewrite":"prevent",
        "untilEnd":true,"duration":"game"}]);
    assert_eq!(run(&state, json!([]), 4096)["status"], "invalidState");
}

#[test]
fn two_shared_pools_can_preserve_the_draw_rider_or_spend_it_first() {
    let mut state = combat();
    state["objects"].as_array_mut().unwrap().push(json!({
        "id":3,"card":3,"zone":"library","owner":1,"front":{"types":["land"]}
    }));
    state["shields"][0]["remaining"] = json!(4);
    state["shields"].as_array_mut().unwrap().push(json!({
        "id":21,"controller":1,"target":{"player":1},"remaining":2,
        "terms":{"rider":{"kind":"draw","amount":1}}
    }));

    let prompt = run(&state, json!([assign(&[])]), 4096);

    assert_eq!(prompt["options"], json!([20, 21]));
    let saved = run(&state, json!([assign(&[0])]), 4096);
    assert_eq!(saved["state"]["players"][0]["life"], 24);
    assert_eq!(saved["state"]["players"][1]["draws"], 0);
    assert_eq!(saved["state"]["shields"][0]["id"], 21);
    let spent = run(&state, json!([assign(&[1, 1])]), 4096);
    assert_eq!(spent["state"]["players"][0]["life"], 22);
    assert_eq!(spent["state"]["players"][1]["draws"], 1);
    assert_eq!(spent["state"]["shields"][0]["remaining"], 2);
}

#[test]
fn cross_kind_batch_rewrite_stops_without_consuming_the_pool() {
    let mut state = combat();
    state["replacements"] = json!([{"id":7,"kind":"damage","rewrite":{"replace":"loseLife"}}]);

    let stop = run(&state, json!([assign(&[])]), 4096);

    assert_eq!(stop["status"], "unsupported");
    assert_eq!(stop["rule"], "616.2");
    assert_eq!(stop["events"], json!([]));
    assert_eq!(stop["state"]["shields"][0]["remaining"], 3);
    assert_eq!(stop["state"]["combat"]["assigned"], false);
}

#[test]
fn simultaneous_hits_check_intervening_if_before_either_life_result() {
    for reverse in [false, true] {
        let mut state = combat();
        state["shields"] = json!([]);
        state["objects"].as_array_mut().unwrap().push(json!({
            "id":4,"card":4,"zone":"battlefield","owner":1,"controller":1,
            "front":{"types":["artifact"],"triggers":[{"event":"damage",
                "condition":{"kind":"lifeAtMost","amount":19},"target":"opponent","effects":[]}]}
        }));
        let mut command = assign(&[]);
        if reverse {
            command["action"]["hits"].as_array_mut().unwrap().reverse();
        }

        let out = run(&state, json!([command]), 4096);

        assert_eq!(out["state"]["players"][1]["life"], 18);
        assert_eq!(out["state"]["players"][1]["poison"], 2);
        assert_eq!(out["state"]["stack"], json!([]), "{out}");
    }
}

#[test]
fn gaining_control_on_untap_restarts_sickness_but_haste_still_works() {
    for keyword in ["flying", "haste"] {
        let mut state = game();
        let mut card = creature(1, 1, keyword);
        card["status"] = json!({"tapped":true});
        card["front"]["manaLane"] = json!(0);
        state["objects"] = json!([card]);
        state["layers"] =
            json!([{"id":2,"timestamp":2,"selector":{"tapped":false},"changes":[{"control":0}]}]);
        let untap = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"untap","subject":{"object":1}}]}});
        let mana = json!({"actor":0,"action":{"type":"mana","source":1}});

        let out = run(&state, json!([untap, mana]), 4096);

        assert_eq!(
            out["committed"],
            if keyword == "haste" { 2 } else { 1 },
            "{out}"
        );
        assert_eq!(out["state"]["objects"][0]["status"]["sick"], true);
        assert_eq!(
            out["state"]["players"][0]["mana"][0],
            u64::from(keyword == "haste")
        );
    }
}
