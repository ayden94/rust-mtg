#[path = "judge_loop25/cli.rs"]
mod cli;
mod ruling;

use cli::{invoke, run};
use serde_json::{json, Value};

#[test]
fn top_level_shortcut_can_stop_before_another_drivers_activation() {
    let mut game = state(3);
    for object in game["objects"].as_array_mut().unwrap() {
        object["front"]["abilities"][0]["effects"]
            .as_array_mut()
            .unwrap()
            .truncate(1);
    }
    let mut a = segment(0, 3);
    let mut b = segment(1, 3);
    for body in [&mut a, &mut b] {
        body.last_mut()
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove("choices");
    }
    let index = a.len() + 1;
    a.extend(b);
    let result = invoke(&json!({"version":8,"operation":"shortcut","state":game,
        "proposal":{"proposer":0,"rounds":u64::MAX,"actions":a},
        "responses":[{"actor":1,"type":"shorten","round":55,"actionIndex":index},{"actor":2,"type":"accept"}],
        "intervention":pass(1)}));
    assert_eq!(result["reason"], "intervened", "{result}");
    assert_eq!(
        result["state"],
        run(&game, &[pass(0), pass(1)], 4096)["state"]
    );
}

fn state(n: usize) -> Value {
    let objects: Vec<_> = (0..n).map(|p| json!({"id":p+1,"card":p+1,"owner":p,"controller":p,
        "zone":"battlefield","front":{"types":["artifact"],"abilities":[{"cost":{"tap":true},"effects":[
            {"type":"untap","subject":"source"},
            {"type":"optional","effects":[{"type":"change","kind":"loseLife","amount":20,"subject":"controller"}]}
        ]}]}})).collect();
    json!({"players":vec![json!({"life":20});n],"objects":objects,"nextId":n+1,"active":0,"priority":0,"turn":2})
}

fn pass(p: usize) -> Value {
    json!({"actor":p,"action":{"type":"pass"}})
}
fn activate(p: usize) -> Value {
    json!({"actor":p,"action":{"type":"activate","source":p+1,"ability":0,"proposal":{}}})
}

fn segment(driver: usize, n: usize) -> Vec<Value> {
    let mut actions: Vec<_> = (0..driver).map(pass).collect();
    actions.push(activate(driver));
    actions.extend((0..n).map(|i| pass((driver + i) % n)));
    actions.last_mut().unwrap()["choices"] = json!([0]);
    actions
}

fn command(instruction: &Value) -> Value {
    json!({"actor":0,"action":{"type":"loop25","instruction":instruction}})
}

fn accept(n: usize) -> Vec<Value> {
    (1..n).map(|p| json!({"actor":p,"type":"accept"})).collect()
}

#[test]
fn nested_multidriver_decisions_match_explicit_replay_including_state_based_departure() {
    for n in 2..=5 {
        for driver in 1..n {
            let game = state(n);
            let first = segment(0, n);
            let second = segment(driver, n);
            let copies = driver + 1;
            let mut flat = first.clone();
            for _ in 0..copies {
                flat.extend(second.clone());
            }
            let body = json!([{"times":1,"body":first},{"times":copies,"body":second}]);
            let mut proposal = json!({"type":"exact","rounds":2,"body":body,"responses":accept(n)});
            let twice = [flat.clone(), flat.clone()].concat();
            let direct = run(&game, &twice, 4096);
            assert_eq!(direct["status"], "applied", "{direct}");
            let accelerated = run(&game, &[command(&proposal)], 4096);
            assert_eq!(accelerated["status"], "applied", "{accelerated}");
            assert_eq!(accelerated["state"], direct["state"]);

            proposal["responses"][driver - 1] = json!({"type":"shorten","actor":driver,
                "round":1,"index":flat.len()-1,"choice":0});
            let pending = run(&game, &[command(&proposal)], 4096);
            assert_eq!(pending["status"], "choiceRequired", "{pending}");
            assert_eq!(pending["actor"], driver);
            assert_eq!(pending["options"], json!([false, true]));
            assert_eq!(pending["events"], json!([]));
            proposal["answers"] = json!([1]);
            let mut explicit = twice;
            explicit.last_mut().unwrap()["choices"] = json!([1]);
            let end = run(&game, &explicit, 4096);
            assert_eq!(end["state"]["players"][driver]["lost"], true, "{end}");
            let interrupted = run(&game, &[command(&proposal)], 4096);
            assert_eq!(interrupted["status"], end["status"]);
            assert_eq!(interrupted["state"], end["state"], "n={n} driver={driver}");
        }
    }
}

#[test]
fn earlier_responder_cannot_launder_a_false_witness_or_foreign_decision() {
    let game = state(3);
    let normal = run(&game, &[], 4096)["state"].clone();
    let body = segment(1, 3);
    let mut valid = json!({"type":"exact","body":[{"times":2,"body":body}],"rounds":u64::MAX,
        "responses":[{"type":"shorten","actor":1,"round":6,"index":4,"choice":0},
                     {"type":"shorten","actor":2,"round":5,"index":3}],"intervention":activate(2)});
    let mut explicit = body[..3].to_vec();
    explicit.push(activate(2));
    assert_eq!(
        run(&game, &[command(&valid)], 4096)["state"],
        run(&game, &explicit, 4096)["state"]
    );
    for (case, status) in [
        ("foreign", "illegal"),
        ("equal", "illegal"),
        ("fuel", "suspended"),
        ("changed", "indeterminate"),
        ("same", "illegal"),
        ("empty", "illegal"),
        ("overflow", "suspended"),
    ] {
        let mut proposal = valid.clone();
        let mut fuel = 4096;
        match case {
            "foreign" => proposal["responses"][0]["choice"] = json!(1),
            "equal" => proposal["responses"][1]["round"] = json!(7),
            "fuel" => fuel = 2,
            "changed" => proposal["body"][0]["body"]
                .as_array_mut()
                .unwrap()
                .truncate(2),
            "same" => {
                proposal["responses"][1] = json!({"type":"accept","actor":2});
                proposal.as_object_mut().unwrap().remove("intervention");
                proposal["answers"] = json!([0]);
            }
            "empty" => proposal["body"][0]["times"] = json!(0),
            "overflow" => proposal["body"][0]["times"] = json!(u64::MAX),
            _ => unreachable!(),
        }
        if case == "changed" {
            proposal["responses"] = json!(accept(3));
        }
        let out = run(&game, &[command(&proposal)], fuel);
        assert_eq!(out["status"], status, "{case}: {out}");
        assert_eq!(out["events"], json!([]));
        assert_eq!(out["state"], normal);
    }
    valid["certificate"] = json!({"closed":true});
    assert_eq!(
        run(&game, &[command(&valid)], 4096)["status"],
        "invalidRequest"
    );
}

#[test]
fn mandatory_retrigger_requires_every_live_seat_and_allows_native_intervention() {
    for n in 2..=5 {
        let mut game = state(n);
        let gain = json!({"type":"change","kind":"gainLife","amount":1,"subject":"controller"});
        let loss = json!({"type":"change","kind":"loseLife","amount":1,"subject":"controller"});
        game["objects"][0]["front"]["triggers"] =
            json!([{"event":"gainLife","effects":[loss,gain]}]);
        let seed = json!({"actor":0,"action":{"type":"apply","effects":[gain]}});
        let game = run(&game, &[seed], 4096)["state"].clone();
        for p in 0..n {
            let declines: Vec<_> = (0..n).filter(|i| *i != p).collect();
            let mut proposal = json!({"type":"mandatory","declined":declines});
            let ask = run(&game, &[command(&proposal)], 4096);
            assert_eq!(ask["actor"], p, "{ask}");
            assert_eq!(ask["state"], game);
            proposal["intervention"] = activate(p);
            let mut prefix: Vec<_> = (0..p).map(pass).collect();
            prefix.push(activate(p));
            let result = run(&game, &[command(&proposal)], 4096);
            assert_eq!(result["status"], "applied", "{result}");
            assert_eq!(result["state"], run(&game, &prefix, 4096)["state"]);
        }
        let all = json!({"type":"mandatory","declined":(0..n).collect::<Vec<_>>()});
        let end = run(&game, &[command(&all)], 4096);
        assert_eq!(end["state"]["outcome"], "draw", "{end}");
        let mut forged = game.clone();
        forged["objects"][0]["front"]["triggers"] = json!([]);
        let refusal = run(&forged, &[command(&all)], 4096);
        assert_eq!(refusal["status"], "indeterminate");
        assert_eq!(refusal["state"], forged);
    }
}

#[test]
fn alternating_mandatory_triggers_allow_intervention_before_second_resolution_only_within_period() {
    let mut game = state(3);
    let gain = json!({"type":"change","kind":"gainLife","amount":1,"subject":"controller"});
    let loss = json!({"type":"change","kind":"loseLife","amount":2,"subject":"controller"});
    game["objects"][0]["front"]["triggers"] = json!([
        {"event":"gainLife","condition":{"kind":"lifeAtLeast","amount":21},"effects":[loss,gain]},
        {"event":"gainLife","condition":{"kind":"lifeAtMost","amount":20},"effects":[gain]}
    ]);
    let seed = json!({"actor":0,"action":{"type":"apply","effects":[gain]}});
    let game = run(&game, &[seed], 4096)["state"].clone();
    let mut prefix: Vec<_> = (0..3).map(pass).collect();
    let first = run(&game, &prefix, 4096);
    assert_eq!(first["state"]["players"][0]["life"], 20);
    let full = run(&first["state"], &prefix, 4096);
    assert_eq!(full["state"], game);
    let draw = run(
        &game,
        &[command(&json!({"type":"mandatory","declined":[0,1,2]}))],
        4096,
    );
    assert_eq!(draw["status"], "gameOver", "{draw}");
    assert_eq!(draw["events"][0]["details"]["edges"], 6);
    prefix.extend([pass(0), activate(1)]);
    let mut stop =
        json!({"type":"mandatory","declined":[0,2],"window":1,"intervention":activate(1)});
    let changed = run(&game, &[command(&stop)], 4096);
    assert_eq!(changed["status"], "applied", "{changed}");
    assert_eq!(changed["state"], run(&game, &prefix, 4096)["state"]);
    stop["window"] = json!(2);
    let outside = run(&game, &[command(&stop)], 4096);
    assert_eq!(outside["status"], "illegal");
    assert_eq!(outside["state"], game);
}

#[test]
fn shortening_inside_resolution_preserves_earlier_answers_not_the_original_suffix() {
    let mut game = state(2);
    let gain = json!({"type":"change","kind":"gainLife","amount":3,"subject":"controller"});
    game["objects"][1]["front"]["abilities"][0]["effects"] = json!([
        {"type":"optional","effects":[{"type":"untap","subject":"source"}]},
        {"type":"optional","effects":[gain]}
    ]);
    let mut body = segment(1, 2);
    body.last_mut().unwrap()["choices"] = json!([1, 0]);
    let proposal = json!({"type":"exact","rounds":u64::MAX,"body":body,
        "responses":[{"type":"shorten","actor":1,"round":4,"index":3,"choice":1}],"answers":[1]});
    body.last_mut().unwrap()["choices"] = json!([1, 1]);
    let changed = run(&game, &[command(&proposal)], 4096);
    assert_eq!(changed["status"], "applied", "{changed}");
    assert_eq!(changed["state"]["players"][1]["life"], 23);
    assert_eq!(changed["state"], run(&game, &body, 4096)["state"]);
}
