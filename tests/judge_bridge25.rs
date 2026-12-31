#[path = "judge_loop25/cli.rs"]
mod cli;
#[path = "judge_loop25/receipts.rs"]
mod receipts;
mod ruling;
use cli::{invoke, run};
use serde_json::{json, Value};

fn pass(actor: usize) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn activate(actor: usize) -> Value {
    json!({"actor":actor,"action":{"type":"activate","source":actor+1,"ability":0,"proposal":{}}})
}

fn board() -> Value {
    let mut objects: Vec<_> = (0..2)
        .map(|p| {
            json!({"id":p+1,"card":p+1,"owner":p,
        "controller":p,"zone":"battlefield","front":{"types":["artifact"],"abilities":[
            {"cost":{"tap":true},"effects":[{"type":"untap","subject":"source"}]}]}})
        })
        .collect();
    objects.push(json!({"id":3,"card":3,"owner":1,"zone":"hand","front":{
        "name":"Echo","types":["instant"],"cast23":["storm","splitSecond"],"spell":{"cost":{}}}}));
    json!({"turn":3,"priority":0,"active":0,"nextId":10,"players":[{"life":20},{"life":20}],
        "objects":objects,"cast23":{"casts":2,"graves":3}})
}

fn drivers() -> Vec<Value> {
    vec![
        activate(0),
        pass(0),
        pass(1),
        pass(0),
        activate(1),
        pass(1),
        pass(0),
    ]
}

fn loop_cmd(instruction: Value) -> Value {
    json!({"actor":0,"action":{"type":"loop25","instruction":instruction}})
}

#[test]
fn storm_interventions_match_both_driver_windows_in_nested_rounds() {
    let game = board();
    let body = drivers();
    let cast = json!({"actor":1,"action":{"type":"cast","card":3,"proposal":{}}});
    for copies in 1..=3 {
        for index in [2, 5] {
            let instruction = json!({"type":"exact","rounds":3,"body":[{"times":copies,"body":body}],
                "responses":[{"actor":1,"type":"shorten","round":2,"index":(copies-1)*body.len()+index}],
                "intervention":cast});
            let mut explicit: Vec<_> = (0..3 * copies - 1).flat_map(|_| body.clone()).collect();
            explicit.extend_from_slice(&body[..index]);
            explicit.push(cast.clone());
            let native = run(&game, &explicit, 4096);
            let result = run(&game, &[loop_cmd(instruction)], 4096);
            assert_eq!(result["status"], "applied", "{result}");
            assert_eq!(result["state"], native["state"]);
            let state = &result["state"];
            assert_eq!(state["cast23"]["casts"], 3);
            assert_eq!(state["cast23"]["graves"], 3);
            assert_eq!(state["stack"][0]["cast23"]["storm"][1], 2);
            let blocked = json!({"actor":1,"action":{"type":"loop25","instruction":{
                "type":"exact","rounds":2,"body":[activate(1),pass(1),pass(0)],
                "responses":[{"type":"accept","actor":0}]}}});
            assert_eq!(run(state, &[blocked], 4096)["reason"], "splitSecond");
        }
    }
}

#[test]
fn private_inspection_is_not_a_witness_even_if_all_board_bytes_recur() {
    let mut game = board();
    game["objects"][0]["front"]["abilities"][0]["effects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":"choices22","instruction":{"kind":"reveal","viewer":0,"card":{"object":3}}}));
    let body = &drivers()[..3];
    let native = run(&game, body, 4096);
    let start = run(&game, &[], 4096);
    assert_eq!(native["state"], start["state"]);
    assert!(native["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "look"));
    let accept = json!([{"actor":1,"type":"accept"}]);
    let cmd = loop_cmd(json!({"type":"exact","rounds":2,"body":body,"responses":accept}));
    for result in [
        run(&game, &[cmd], 4096),
        invoke(&json!({"version":8,"operation":"shortcut","state":game,
            "proposal":{"proposer":0,"rounds":2,"actions":body},"responses":accept})),
    ] {
        assert_eq!(result["status"], "unsupported", "{result}");
        assert_eq!(result["state"], start["state"]);
        assert_eq!(result["events"], json!([]));
    }
}

#[test]
fn phased_trigger_source_cannot_close_a_mandatory_period() {
    let mut game = board();
    let gain = json!({"type":"change","subject":"controller","kind":"gainLife","amount":1});
    let loss = json!({"type":"change","subject":"controller","kind":"loseLife","amount":1});
    game["objects"][0]["front"]["triggers"] = json!([{"event":"gainLife","effects":[loss,gain]}]);
    let seed = json!({"actor":0,"action":{"type":"apply","effects":[gain]}});
    let mut state = run(&game, &[seed], 4096)["state"].clone();
    let mandatory = loop_cmd(json!({"type":"mandatory","declined":[0,1]}));
    assert_eq!(
        run(&state, std::slice::from_ref(&mandatory), 4096)["status"],
        "gameOver"
    );
    state["objects"][0]["status"]["traits23"] = json!({"phasedUnder":0});
    let resolved = run(&state, &[pass(0), pass(1)], 4096);
    assert_eq!(resolved["state"]["stack"], json!([]), "{resolved}");
    let refused = run(&state, &[mandatory], 4096);
    assert_eq!(refused["status"], "indeterminate", "{refused}");
    assert_eq!(refused["state"]["stack"], state["stack"]);
}

#[test]
fn pending_storm_and_fabricate_survive_a_nested_multidriver_shortcut() {
    let mut game = board();
    game["objects"][2]["owner"] = json!(0);
    game["objects"][2]["front"]["cast23"] = json!(["storm"]);
    game["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":4,"card":4,"owner":0,"zone":"hand",
        "front":{"types":["creature"],"toughness":2,"counter23":[{"kind":"fabricate","n":2}]}}));
    let seed = run(
        &game,
        &[
            json!({"actor":0,"action":{"type":"move","object":4,"player":0,"zone":"battlefield"}}),
            json!({"actor":0,"action":{"type":"cast","card":3,"proposal":{}}}),
        ],
        4096,
    );
    let start = &seed["state"];
    assert_eq!(start["stack"][0]["cast23"]["storm"][1], 2);
    assert_eq!(start["stack"][2]["counter23"]["fabricate"], 2);
    let body = drivers();
    let accelerated = run(
        start,
        &[loop_cmd(json!({"type":"exact","rounds":u64::MAX,
        "body":[{"times":9,"body":body}],"responses":[{"actor":1,"type":"accept"}]}))],
        4096,
    );
    assert_eq!(accelerated["status"], "applied", "{accelerated}");
    assert_eq!(accelerated["state"], run(start, &body, 4096)["state"]);
    assert_eq!(accelerated["state"], *start);
}

#[test]
fn restored_life_does_not_erase_actual_damage_taken_this_turn() {
    let mut game = board();
    let effects = game["objects"][0]["front"]["abilities"][0]["effects"]
        .as_array_mut()
        .unwrap();
    for kind in ["damage", "gainLife"] {
        effects.push(json!({"type":"change","subject":"controller","kind":kind,"amount":1}));
    }
    let body = &drivers()[..3];
    let direct = run(&game, body, 4096);
    assert_eq!(direct["state"]["players"][0]["life"], 20);
    assert_eq!(direct["state"]["players"][0]["counter23"], 1);
    let shortcut = loop_cmd(json!({"type":"exact","rounds":2,"body":body,
        "responses":[{"actor":1,"type":"accept"}]}));
    let rejected = run(&game, &[shortcut], 4096);
    assert_eq!(rejected["reason"], "noExactClosure", "{rejected}");
    assert_eq!(rejected["state"], run(&game, &[], 4096)["state"]);
}

#[test]
fn hideaway_neither_discloses_a_speculative_prompt_nor_replays_a_permutation() {
    let mut game = board();
    game["objects"][2]["owner"] = json!(0);
    game["objects"][2]["front"] =
        json!({"types":["artifact"],"links23":[{"kind":"hideaway","count":3}]});
    for id in 4..7 {
        game["objects"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":id,"card":id,"owner":0,
            "zone":"library","front":{"name":format!("Private{id}")}}));
    }
    let start = run(
        &game,
        &[json!({"actor":0,"action":{"type":"move","object":3,
        "player":0,"zone":"battlefield"}})],
        4096,
    )["state"]
        .clone();
    let direct = run(&start, &[pass(0), pass(1)], 4096);
    assert_eq!(direct["actor"], 0);
    assert_eq!(direct["shown"].as_array().unwrap().len(), 3);
    let mut recorded = pass(1);
    recorded["choices"] = json!([1]);
    recorded["links23Random"] = json!([[1, 0]]);
    assert_eq!(
        run(&start, &[pass(0), recorded.clone()], 4096)["status"],
        "applied"
    );
    for finish in [pass(1), recorded] {
        let witness = loop_cmd(json!({"type":"exact","rounds":2,"body":[pass(0),finish],
            "responses":[{"actor":1,"type":"accept"}]}));
        let rejected = run(&start, &[witness], 4096);
        assert_eq!(rejected["reason"], "unpredictableShortcut", "{rejected}");
        assert!(rejected.get("shown").is_none());
        assert!(rejected.get("options").is_none());
        assert_eq!(rejected["state"], start);
        assert_eq!(rejected["events"], json!([]));
    }
}

#[test]
fn failed_intervention_with_an_irreversible_mill_requires_native_play() {
    let mut game = board();
    game["objects"][2]["front"]["spell"]["cost"] =
        json!({"special":[{"type":"mill","count":1},{"type":"mill","count":2}]});
    game["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":4,"card":4,"owner":1,"zone":"library","front":{"types":["land"]}}));
    let body = drivers();
    let cast = json!({"actor":1,"action":{"type":"cast","card":3,"proposal":{}}});
    let mut direct = body[..2].to_vec();
    direct.push(cast.clone());
    let attempted = run(&game, &direct, 4096);
    assert_eq!(attempted["reason"], "millCostShortfall", "{attempted}");
    assert!(attempted["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "retainedMill"));
    let instruction = json!({"type":"exact","rounds":9,"body":body,
        "responses":[{"type":"shorten","actor":1,"round":8,"index":2}],"intervention":cast});
    let refused = run(&game, &[loop_cmd(instruction)], 4096);
    assert_eq!(refused["reason"], "unpredictableShortcut", "{refused}");
    assert_eq!(refused["state"], run(&game, &[], 4096)["state"]);
    assert_eq!(refused["events"], json!([]));
}
