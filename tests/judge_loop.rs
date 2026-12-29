mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(input: &Value) -> Value {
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
    let rejected = matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    );
    assert_eq!(
        output.status.code(),
        Some(i32::from(rejected)),
        "{response}"
    );
    assert_eq!(response["version"], 8);
    response
}

fn cycle() -> Value {
    json!({
        "version":8,"operation":"shortcut",
        "state":{"players":[{"life":20},{"life":20}],"active":0,"priority":0,
            "turn":2,"nextId":3,"objects":[
                {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
                 "front":{"types":["artifact"],"abilities":[{"cost":{"tap":true},
                 "effects":[{"type":"untap","subject":"source"}]}]}},
                {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
                 "front":{"types":["land"],"manaLane":3}}
            ]},
        "proposal":{"proposer":0,"rounds":u64::MAX,"actions":[
            {"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}},
            {"actor":0,"action":{"type":"pass"}},
            {"actor":1,"action":{"type":"pass"}}
        ]},
        "responses":[{"type":"accept","actor":1}]
    })
}

fn shorten() -> Value {
    let mut request = cycle();
    request["responses"][0] =
        json!({"type":"shorten","actor":1,"round":u64::MAX-1,"actionIndex":2});
    request
}

fn adjudicate(request: &Value, actions: &[Value]) -> Value {
    let output = run(&json!({"version":8,"operation":"adjudicate",
        "state":request["state"],"actions":actions}));
    assert_eq!(output["status"], "applied", "{output}");
    output["state"].clone()
}

#[test]
fn accepted_exact_cycle_matches_full_native_replay_at_u64_limit() {
    let request = cycle();
    let expected = adjudicate(&request, request["proposal"]["actions"].as_array().unwrap());

    let result = run(&request);

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["completedRounds"], u64::MAX);
    assert_eq!(result["state"], expected);
    assert_eq!(
        result["events"][0]["rules"],
        json!(["733.2a", "733.2b", "733.2c"])
    );
}

#[test]
fn shortened_cycle_stops_before_responder_pass_and_executes_real_intervention() {
    let mut request = shorten();
    let mut actions = request["proposal"]["actions"].as_array().unwrap()[..2].to_vec();
    let checkpoint = run(&request);
    assert_eq!(checkpoint["status"], "choiceRequired");
    assert_eq!(checkpoint["actor"], 1);
    assert_eq!(checkpoint["state"], adjudicate(&request, &actions));
    request["intervention"] = json!({"actor":1,"action":{"type":"mana","source":2}});
    actions.push(request["intervention"].clone());

    let result = run(&request);

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["reason"], "intervened");
    assert_eq!(result["state"], adjudicate(&request, &actions));
    assert_eq!(result["state"]["players"][1]["mana"][3], 1);
    assert_eq!(result["events"][1]["event"], "manaAbility");
}

#[test]
fn intervention_rejects_same_choice_wrong_player_or_illegal_source_atomically() {
    for command in [
        json!({"actor":1,"action":{"type":"pass"},"choices":[0]}),
        json!({"actor":0,"action":{"type":"mana","source":2}}),
        json!({"actor":1,"action":{"type":"mana","source":1}}),
    ] {
        let mut request = shorten();
        request["intervention"] = command;

        let result = run(&request);

        assert_eq!(result["status"], "illegal", "{result}");
        assert_eq!(result["events"], json!([]));
        assert_eq!(result["state"], adjudicate(&request, &[]));
    }
}

#[test]
fn multiplayer_shortening_requires_turn_order_and_strictly_earlier_endpoints() {
    let mut request = cycle();
    request["state"]["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    request["proposal"]["actions"]
        .as_array_mut()
        .unwrap()
        .push(json!({"actor":2,"action":{"type":"pass"}}));
    request["responses"] = json!([{"actor":1,"type":"shorten","round":5,"actionIndex":2}]);
    let pending = run(&request);
    assert_eq!(pending["status"], "choiceRequired");
    assert_eq!(pending["actor"], 2);
    request["responses"]
        .as_array_mut()
        .unwrap()
        .push(json!({"actor":2,"type":"shorten","round":5,"actionIndex":3}));
    assert_eq!(run(&request)["reason"], "invalidCheckpoint");
    request["responses"][1]["round"] = json!(4);

    let result = run(&request);

    assert_eq!(result["completedRounds"], 4);
    assert_eq!(result["state"]["priority"], 2);
    assert_eq!(result["actor"], 2);
    request["responses"].as_array_mut().unwrap().reverse();
    assert_eq!(run(&request)["reason"], "responseOrder");
}

#[test]
fn pending_resolution_choice_cannot_be_hidden_by_exact_board_or_timeout() {
    let mut request = cycle();
    request["state"]["objects"][0]["front"]["abilities"][0]["effects"] = json!([
        {"type":"optional","effects":[{"type":"untap","subject":"source"}]}
    ]);
    let pending = run(&request);
    assert_eq!(pending["status"], "choiceRequired");
    assert_eq!(pending["actor"], 0);
    request["proposal"]["actions"][2]["choices"] = json!([0]);
    assert_eq!(run(&request)["reason"], "noExactClosure");
    request["proposal"]["actions"][2]["choices"] = json!([1]);
    assert_eq!(run(&request)["status"], "applied");
    request["fuel"] = json!(0);

    let result = run(&request);

    assert_eq!(result["status"], "suspended");
    assert_eq!(result["state"]["outcome"], Value::Null);
    assert_eq!(result["events"], json!([]));
}

#[test]
fn pass_only_nonclosure_and_unchecked_evidence_never_authorize_a_draw() {
    let mut request = cycle();
    request["proposal"]["actions"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let passes = run(&request);
    assert_eq!(passes["status"], "indeterminate", "{passes}");
    assert_eq!(passes["state"]["outcome"], Value::Null);
    request["proposal"]["actions"] = json!([{"actor":0,"action":{"type":"check"}}]);
    assert_eq!(run(&request)["status"], "unsupported");
    request["proposal"]["mandatory"] = json!(true);
    request["certificate"] = json!({"closed":true});

    let result = run(&request);

    assert_eq!(result["status"], "invalidRequest");
}

#[test]
fn exact_retrigger_after_two_passes_does_not_prove_mandatory_draw() {
    let mut request = cycle();
    let gain = json!({"type":"change","kind":"gainLife","amount":1,"subject":"controller"});
    let loss = json!({"type":"change","kind":"loseLife","amount":1,"subject":"controller"});
    request["state"]["objects"][0]["front"]["triggers"] =
        json!([{"event":"gainLife","effects":[loss,gain]}]);
    let seed = json!({"actor":0,"action":{"type":"apply","effects":[gain]}});
    request["state"] = adjudicate(&request, &[seed]);
    request["proposal"]["actions"]
        .as_array_mut()
        .unwrap()
        .remove(0);
    let passes = request["proposal"]["actions"].as_array().unwrap();
    assert_eq!(adjudicate(&request, passes), request["state"]);

    let result = run(&request);

    assert_eq!(result["status"], "indeterminate");
    assert_eq!(result["reason"], "mandatoryLoopUnproven");
    assert_eq!(result["state"]["outcome"], Value::Null);
}

fn forced_request() -> Value {
    let mut request = cycle();
    let gain = json!({"type":"change","kind":"gainLife","amount":1,"subject":"controller"});
    let loss = json!({"type":"change","kind":"loseLife","amount":1,"subject":"controller"});
    request["state"]["objects"][0]["front"]["triggers"] =
        json!([{"event":"gainLife","effects":[loss,gain]}]);
    let seed = json!({"actor":0,"action":{"type":"apply","effects":[gain]}});
    json!({"version":8,"operation":"forcedLoop","state":adjudicate(&request,&[seed])})
}

#[test]
fn a_single_favorable_flip_does_not_certify_a_predictable_shortcut() {
    let mut request = cycle();
    request["state"]["objects"][0]["front"]["abilities"][0]["effects"] = json!([
        {"type":"random","instruction":{"type":"flip","result":"heads",
            "heads":[{"type":"untap","subject":"source"}],
            "tails":[{"type":"lose","subject":"controller"}]}}
    ]);
    // A sparse request and a complete checkpoint encode the same state.
    // Require identical rejections for both, including every defaulted field.
    let sparse = run(&request);
    request["state"] = adjudicate(&request, &[]);

    let result = run(&request);

    assert_eq!(sparse, result);
    assert_eq!(result["status"], "unsupported");
    assert_eq!(result["rule"], "733.2a");
    assert_eq!(result["state"], request["state"]);
    assert_eq!(result["events"], json!([]));
}

#[test]
fn only_replayed_mandatory_retrigger_and_both_declines_certify_a_draw() {
    let mut request = forced_request();
    let pending = run(&request);
    assert_eq!(pending["status"], "choiceRequired", "{pending}");
    assert_eq!(pending["actor"], 0);
    request["declined"] = json!([0]);
    assert_eq!(run(&request)["actor"], 1);
    request["declined"] = json!([0, 0]);
    assert_eq!(run(&request)["status"], "illegal");
    request["declined"] = json!([1, 0]);

    let drawn = run(&request);

    assert_eq!(drawn["status"], "gameOver", "{drawn}");
    assert_eq!(drawn["state"]["outcome"], "draw");
    assert_eq!(drawn["state"]["players"], request["state"]["players"]);
    assert_eq!(drawn["events"][0]["event"], "mandatoryDraw");
}

#[test]
fn forced_draw_rejects_budget_exhaustion_nonclosure_forgery_and_choices() {
    let mut original = forced_request();
    original["declined"] = json!([0, 1]);
    for (case, status) in [
        ("fuel", "suspended"),
        ("optional", "indeterminate"),
        ("nonclosure", "indeterminate"),
        ("forged", "indeterminate"),
    ] {
        let mut request = original.clone();
        match case {
            "fuel" => request["fuel"] = json!(0),
            "optional" => {
                request["state"]["stack"][0]["effects"][0] = json!({"type":"optional","effects":[]})
            }
            "nonclosure" => request["state"]["stack"][0]["effects"][0]["amount"] = json!(2),
            _ => request["state"]["objects"][0]["front"]["triggers"] = json!([]),
        }

        let result = run(&request);

        assert_eq!(result["status"], status, "{case}: {result}");
        assert_eq!(result["state"], request["state"]);
        assert_eq!(result["events"], json!([]));
    }
}

#[test]
fn shortcut_rejects_invalid_state_wrong_proposer_and_foreign_checkpoints() {
    let mut request = shorten();
    request["state"]["nextId"] = json!(2);
    assert_eq!(run(&request)["status"], "invalidState");
    request["state"]["nextId"] = json!(3);
    request["proposal"]["proposer"] = json!(1);
    assert_eq!(run(&request)["reason"], "proposerPriority");
    request["proposal"]["proposer"] = json!(0);
    request["responses"][0]["actionIndex"] = json!(1);

    let result = run(&request);

    assert_eq!(result["status"], "illegal");
    assert_eq!(result["rule"], "733.2b");
}
