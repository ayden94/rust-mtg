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
    let result = ruling::response(&output.stdout);
    assert_eq!(
        output.status.success(),
        !matches!(
            result["status"].as_str(),
            Some("illegal" | "invalidState" | "invalidRequest")
        ),
        "{result}"
    );
    result
}

fn cycle() -> Value {
    json!({"version":8,"operation":"growthShortcut","state":{
        "players":[{"life":20,"mana":[9,0,0,1,0,5]},{"life":20}],
        "active":0,"priority":0,"turn":2,"nextId":3,"objects":[
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["artifact"],"abilities":[{"cost":{"tap":true},
          "targetKind":"permanent","minTargets":1,"maxTargets":1,"effects":[
            {"type":"mana","subject":"controller","lane":3,"amount":2},
            {"type":"untap","subject":{"target":0}}]}]}},
        {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
         "front":{"types":["land"],"manaLane":0}}]},
        "proposal":{"proposer":0,"rounds":4,"actions":[
        {"actor":0,"action":{"type":"activate","source":1,"ability":0,
            "proposal":{"targets":[{"object":1}]}}},
        {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]},
        "responses":[{"type":"accept","actor":1}]})
}

fn replay(request: &Value, rounds: usize, prefix: usize, intervention: Option<Value>) -> Value {
    let cycle = request["proposal"]["actions"].as_array().unwrap();
    let actions: Vec<_> = cycle
        .iter()
        .cycle()
        .take(cycle.len() * rounds + prefix)
        .cloned()
        .chain(intervention)
        .collect();
    let out = run(
        &json!({"version":8,"operation":"adjudicate","state":request["state"],
        "actions":actions}),
    );
    assert_eq!(out["status"], "applied", "{out}");
    out["state"].clone()
}

#[test]
fn growth_acceptance_matches_every_native_state_component() {
    let request = cycle();
    let expected = replay(&request, 4, 0, None);

    let out = run(&request);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["state"], expected);
    assert_eq!(
        out["state"]["players"][0]["mana"],
        json!([9, 0, 0, 9, 0, 5])
    );
}

#[test]
fn growth_shortening_replays_targeted_stack_and_intervention_at_shifted_reserve() {
    let mut request = cycle();
    request["responses"][0] = json!({"type":"shorten","actor":1,"round":3,"actionIndex":2});
    let intervention = json!({"actor":1,"action":{"type":"mana","source":2}});

    let checkpoint = run(&request);
    request["intervention"] = intervention.clone();
    let out = run(&request);

    assert_eq!(checkpoint["status"], "choiceRequired");
    assert_eq!(checkpoint["state"], replay(&request, 3, 2, None));
    assert_eq!(out["state"], replay(&request, 3, 2, Some(intervention)));
    assert_eq!(out["events"][1]["event"], "manaAbility");
}

#[test]
fn growth_overflow_is_atomic_and_shortening_checks_only_taken_rounds() {
    let mut request = cycle();
    request["proposal"]["rounds"] = json!(u64::MAX);
    let limit = u64::MAX / 2;

    let overflow = run(&request);
    request["responses"][0] = json!({"type":"shorten","actor":1,"round":limit,"actionIndex":2});
    let checkpoint = run(&request);

    assert_eq!(overflow["status"], "suspended");
    assert_eq!(overflow["reason"], "representationLimit");
    assert_eq!(overflow["state"], replay(&request, 0, 0, None));
    assert_eq!(overflow["events"], json!([]));
    assert_eq!(checkpoint["status"], "choiceRequired", "{checkpoint}");
    assert_eq!(checkpoint["state"]["players"][0]["mana"][3], u64::MAX);
    assert_eq!(checkpoint["state"]["priority"], 1);
}

#[test]
fn growth_guard_rejects_nonwhitelisted_features_even_if_inert_in_one_round() {
    for (pointer, change) in [
        ("/state/objects/0/front/abilities/0/increase", json!(1)),
        ("/state/objects/0/front/abilities/0/minTargets", json!(0)),
        ("/proposal/actions/0/choices", json!([0])),
        ("/proposal/actions/2/cast23", json!([{}])),
        ("/proposal/actions/2/links23Random", json!([[0, 1]])),
        (
            "/state/objects/1/front/triggers",
            json!([{"event":"upkeep","effects":[]}]),
        ),
        (
            "/state/replacements",
            json!([{"id":1,"kind":"draw","rewrite":"prevent"}]),
        ),
        (
            "/state/objects/0/front/abilities/0/effects/0",
            json!({"type":"optional","effects":[]}),
        ),
    ] {
        let mut request = cycle();
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        let dest = request.pointer_mut(parent).unwrap();
        if let Ok(index) = key.parse::<usize>() {
            dest[index] = change;
        } else {
            dest[key] = change;
        }

        let out = run(&request);

        assert_eq!(out["status"], "indeterminate", "{pointer}: {out}");
        assert_eq!(out["events"], json!([]));
        assert!(out["state"]["outcome"].is_null());
    }
}

#[test]
fn growth_requires_acceptance_valid_checkpoint_changed_choice_and_replay_fuel() {
    let mut request = cycle();
    request["responses"] = json!([]);
    assert_eq!(run(&request)["actor"], 1);
    request["responses"] = json!([{"type":"shorten","actor":1,"round":4,"actionIndex":2}]);
    assert_eq!(run(&request)["reason"], "invalidCheckpoint");
    request["responses"][0]["round"] = json!(1);
    request["intervention"] = json!({"actor":1,"action":{"type":"pass"}});
    assert_eq!(run(&request)["reason"], "unchangedChoice");
    request["fuel"] = json!(0);

    let out = run(&request);

    assert_eq!(out["status"], "suspended");
    assert_eq!(out["reason"], "fuel");
    assert_eq!(out["state"], replay(&request, 0, 0, None));
}
