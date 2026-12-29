mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game(selection: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"nextId":10,
    "turn":3,"objects":[{"id":1,"card":1,"owner":0,"zone":"hand","front":{
        "types":["sorcery"],"spell":{"cost":{},"selection":selection}
    }}]})
}

fn cast(proposal: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":proposal}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn run(state: &Value, actions: Value) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let result = ruling::response(&output.stdout);
    let failed = matches!(
        result["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    );
    assert_eq!(output.status.code(), Some(i32::from(failed)), "{result}");
    result
}

#[test]
fn repeated_modes_rebind_targets_and_charge_each_occurrence_in_printed_order() {
    let state = game(
        json!({"minModes":3,"maxModes":3,"repeat":true,"budget":4,"modes":[
            {"weight":1,"cost":{"life":1},"groups":[{"kind":"player","min":1,"max":1}],
             "effects":[{"type":"change","subject":{"target":0},"kind":"gainLife","amount":2}]},
            {"weight":2,"groups":[{"kind":"opponent","min":1,"max":1}],
             "effects":[{"type":"change","subject":{"target":0},"kind":"loseLife","amount":1}]}
        ]}),
    );
    let command = cast(json!({"selection":{"modes":[1,0,0]},
        "targets":[{"player":0},{"player":1},{"player":1}]}));

    let stacked = run(&state, json!([command]));
    let resolved = run(&stacked["state"], json!([pass(0), pass(1)]));

    assert_eq!(stacked["status"], "applied", "{stacked}");
    assert_eq!(stacked["state"]["players"][0]["life"], 18);
    let frame = &stacked["state"]["stack"][0];
    assert_eq!(
        frame["targetGroups"],
        json!(["player", "player", "opponent"])
    );
    assert_eq!(frame["effects"][1]["subject"], json!({"target":1}));
    assert_eq!(resolved["state"]["players"][0]["life"], 20);
    assert_eq!(resolved["state"]["players"][1]["life"], 21);
}

#[test]
fn mode_bounds_repeats_weight_and_target_eligibility_reject_without_committing() {
    let state = game(json!({"minModes":1,"maxModes":2,"budget":3,"modes":[
        {"weight":2},{"weight":2},{"groups":[{"kind":"creature","min":1,"max":1}]},{}
    ]}));
    for proposal in [
        json!({"selection":{"modes":[]}}),
        json!({"selection":{"modes":[3,3]}}),
        json!({"selection":{"modes":[0,1]}}),
        json!({"selection":{"modes":[2]},"targets":[{"player":1}]}),
        json!({"selection":{"modes":[4]}}),
    ] {
        let result = run(&state, json!([cast(proposal)]));

        assert_eq!(result["status"], "illegal", "{result}");
        assert_eq!(result["state"]["nextId"], 10);
        assert_eq!(result["committed"], 0);
    }
}

#[test]
fn variable_group_may_share_with_another_group_but_not_itself() {
    let mut state = game(json!({"groups":[{"kind":"player","min":0,"max":2},
        {"kind":"opponent","min":1,"max":1}]}));
    state["objects"][0]["front"]["spell"]["effects"] = json!([
        {"type":"change","subject":{"target":1},"kind":"loseLife","amount":10},
        {"type":"change","subject":{"target":2},"kind":"loseLife","amount":2}
    ]);
    let bad = cast(json!({"selection":{"counts":[2]},
        "targets":[{"player":1},{"player":1},{"player":1}]}));
    let good = cast(json!({"selection":{"counts":[1]},"targets":[{"player":1},{"player":1}]}));

    let duplicate = run(&state, json!([bad]));
    let result = run(&state, json!([good, pass(0), pass(1)]));

    assert_eq!(duplicate["rule"], "115.3", "{duplicate}");
    assert_eq!(result["state"]["players"][1]["life"], 18, "{result}");
}

#[test]
fn second_target_keeps_its_own_restriction_after_first_leaves() {
    let mut state = game(json!({"groups":[{"kind":"creature","min":1,"max":1},
        {"kind":"opponent","min":1,"max":1}]}));
    state["objects"].as_array_mut().unwrap().push(json!({
        "id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"types":["creature"],"toughness":2}
    }));
    state["objects"][0]["front"]["spell"]["effects"] = json!([
        {"type":"tap","subject":{"target":0}},
        {"type":"change","subject":{"target":1},"kind":"loseLife","amount":3}
    ]);
    let command = cast(json!({"targets":[{"object":2},{"player":1}]}));
    let leave = json!({"actor":0,"action":{"type":"move","object":2,
        "zone":"graveyard","player":0,"bottom":false}});

    let result = run(&state, json!([command, leave, pass(0), pass(1)]));

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][1]["life"], 17);
}

#[test]
fn exile_grant_requires_matching_alternative_and_additions_for_flash() {
    let mut state = game(json!({"minModes":1,"maxModes":1,"modes":[
        {"condition":{"additional":[1]},"cost":{"generic":2}},{}],
        "alternativeConditions":[{"zone":"exile"}],
        "additionalConditions":[{},{"alternative":0}]}));
    state["step"] = json!("upkeep");
    state["objects"][0]["zone"] = json!("exile");
    state["objects"][0]["owner"] = json!(1);
    let spell = &mut state["objects"][0]["front"]["spell"];
    spell["alternatives"] = json!([{"generic":1}]);
    spell["additional"] = json!([{"life":1},{"generic":1}]);
    spell["reduction"] = json!(1);
    state["players"][0]["mana"] = json!([3, 0, 0, 0, 0, 0]);
    state["permissions"] = json!([{"object":1,"zone":"exile","actor":0,"flash":true,
        "condition":{"alternative":0,"additional":[0]}}]);
    let mut proposal = json!({"selection":{"modes":[0]},"alternative":0,"additional":[0,1],
        "payment":[3,0,0,0,0,0]});

    let result = run(&state, json!([cast(proposal.clone()), pass(0), pass(1)]));
    proposal["additional"] = json!([0]);
    let ineligible = run(&state, json!([cast(proposal.clone())]));
    proposal["alternative"] = Value::Null;
    let denied = run(&state, json!([cast(proposal)]));

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][0]["life"], 19);
    assert_eq!(result["state"]["players"][0]["mana"][0], 0);
    assert_eq!(result["state"]["objects"][0]["owner"], 1);
    assert_eq!(ineligible["reason"], "ineligibleMode");
    assert_eq!(denied["reason"], "cannotCast");
}

#[test]
fn graveyard_activation_replays_optional_payment_and_retains_source_identity() {
    let mut state = game(json!({}));
    state["objects"][0]["zone"] = json!("graveyard");
    state["objects"][0]["front"]["abilities"] = json!([{
        "cost":{},"additional":[{"life":2},{"life":1}],
        "selection":{"activationZones":["graveyard"],"minModes":1,"maxModes":1,
            "modes":[{"effects":[{"type":"move","subject":"source","zone":"hand"}]},{}]}
    }]);
    state["replacements"] = json!([{"id":5,"kind":"loseLife","optional":true,"rewrite":"prevent"}]);
    let mut command = json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,
        "proposal":{"additional":[0,1],"selection":{"modes":[0]}}}});

    let prompt = run(&state, json!([command]));
    command["choices"] = json!([1]);
    let resumed = run(&prompt["state"], json!([command, pass(0), pass(1)]));

    assert_eq!(prompt["status"], "choiceRequired", "{prompt}");
    assert_eq!(prompt["state"]["stack"], json!([]));
    assert_eq!(resumed["status"], "applied", "{resumed}");
    assert_eq!(resumed["state"]["objects"][0]["zone"], "hand");
    assert_eq!(resumed["state"]["players"][0]["life"], 20);
}
