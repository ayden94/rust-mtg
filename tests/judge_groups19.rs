mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn play(state: &Value, actions: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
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

fn state() -> Value {
    json!({"turn":2,"active":0,"priority":0,"players":[{"life":20},{"life":20}],"nextId":10,
    "objects":[{"id":1,"card":1,"owner":0,"zone":"hand","front":{"types":["instant"],
        "spell":{"cost":{},"selection":{"minModes":2,"maxModes":2,"repeat":true,"modes":[{
            "groups":[{"kind":"player","min":2,"max":2,"divide":{"kind":"damage","amount":4}}]
        }]}}
    }}]})
}

fn cast(divisions: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{
        "selection":{"modes":[0,0],"divisions":divisions},
        "targets":[{"player":0},{"player":1},{"player":1},{"player":0}]
    }}})
}

fn resolve() -> Value {
    json!([{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}])
}

#[test]
fn each_repeated_mode_keeps_its_own_division_across_stack_round_trip() {
    for a in 1..4 {
        for b in 1..4 {
            let pending = play(&state(), json!([cast(json!([[a, 4 - a], [b, 4 - b]]))]));
            assert_eq!(pending["status"], "applied", "{pending}");

            let result = play(&pending["state"], resolve());

            assert_eq!(result["status"], "applied");
            assert_eq!(result["state"]["players"][0]["life"], 16 - a + b);
            assert_eq!(result["state"]["players"][1]["life"], 16 + a - b);
        }
    }
}

#[test]
fn invalid_splits_never_borrow_from_a_sibling_or_commit_a_cast() {
    for divisions in [
        json!([[1, 2], [2, 3]]),
        json!([[0, 4], [1, 3]]),
        json!([[4], [1, 3]]),
        json!([[1, 3]]),
        json!([[1, 3], [2, 2], []]),
        json!([[u64::MAX, 5], [2, 2]]),
    ] {
        let input = state();

        let rejected = play(&input, json!([cast(divisions)]));

        assert_eq!(rejected["status"], "illegal", "{rejected}");
        assert_eq!(rejected["rule"], "601.2d");
        assert_eq!(rejected["state"]["nextId"], 10);
        assert_eq!(rejected["events"], json!([]));
    }
}

#[test]
fn losing_one_target_preserves_positions_and_does_not_give_its_share_to_another_group() {
    let mut st = state();
    st["objects"][0]["front"]["spell"]["selection"] = json!({"groups":[
        {"kind":"any","min":1,"max":3,"divide":{"amount":4,"kind":"damage"}},
        {"kind":"player","min":1,"max":1,"divide":{"amount":2,"kind":"gainLife"}}
    ]});
    st["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":2,"card":2,"zone":"battlefield",
        "controller":1,"owner":1,"front":{"types":["creature"],"toughness":4}}));
    let mut action = cast(json!([]));
    action["action"]["proposal"] = json!({"targets":[{"object":2},{"player":1},{"player":1}],
        "selection":{"counts":[2],"divisions":[[3,1],[2]]}});
    let leave = json!({"actor":1,"action":{"type":"move","object":2,"zone":"exile","player":1,"bottom":false}});
    let pending = play(&st, json!([action, leave]));
    assert_eq!(pending["status"], "applied", "{pending}");

    let out = play(&pending["state"], resolve());

    assert_eq!(out["state"]["players"][1]["life"], 21);
}

fn exiled() -> Value {
    let mut game = state();
    game["step"] = json!("upkeep");
    let card = &mut game["objects"][0];
    card["zone"] = json!("exile");
    card["front"] = json!({"types":["creature"],"toughness":2,"manaValue":2,"spell":{"cost":{},"variable":true}});
    game["players"][0]["mana"] = json!([3, 0, 0, 0, 0, 0]);
    game
}

fn try_x(x: u64) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{"x":x,"payment":[x,0,0,0,0,0]}}})
}

#[test]
fn choosing_x_changes_the_prohibition_even_when_the_grant_has_flash() {
    let mut game = exiled();
    game["permissions"] = json!([
        {"actor":0,"object":1,"zone":"exile","flash":true,"spellType":"creature"},
        {"actor":0,"object":1,"zone":"exile","prohibit":true,"manaValueParity":"even"}
    ]);
    for x in 0..=3 {
        let result = play(&game, json!([try_x(x)]));

        if x % 2 == 0 {
            assert_eq!(result["status"], "illegal", "{result}");
            assert_eq!(result["state"]["nextId"], 10);
            assert_eq!(result["events"], json!([]));
        } else {
            assert_eq!(result["status"], "applied", "{result}");
            assert_eq!(result["state"]["players"][0]["mana"][0], 3 - x);
        }
    }
}

#[test]
fn face_down_exile_requires_inspection_right_and_matching_spell_type() {
    let mut game = exiled();
    game["objects"][0]["status"] = json!({"faceDown":true});
    for (look, kind, allowed) in [
        (false, "creature", false),
        (true, "instant", false),
        (true, "creature", true),
    ] {
        game["permissions"] = json!([{"actor":0,"object":1,"zone":"exile","flash":true,"mayLook":look,"spellType":kind}]);

        let result = play(&game, json!([try_x(1)]));

        if allowed {
            assert_eq!(result["status"], "applied", "{result}");
            assert_eq!(result["state"]["objects"][0]["status"]["faceDown"], false);
        } else {
            assert_eq!(result["status"], "illegal", "{result}");
            assert_eq!(result["state"]["objects"][0]["status"]["faceDown"], true);
        }
    }
}

#[test]
fn a_resolving_grant_is_bound_to_the_incarnation_and_turn() {
    let game = exiled();
    let grant = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"permitCast",
        "subject":{"object":1},"flash":true,"thisTurn":true}]}});
    let given = play(&game, json!([grant]));
    assert_eq!(given["status"], "applied", "{given}");
    let first = &given["state"];
    let mut later = first.clone();
    later["turn"] = json!(3);
    let moved = play(
        first,
        json!([{"actor":0,"action":{"type":"move","object":1,"zone":"exile","player":0,"bottom":false}}]),
    );
    let mut stale = try_x(0);
    stale["action"]["card"] = json!(10);

    let valid = play(first, json!([try_x(0)]));
    let expired = play(&later, json!([try_x(0)]));
    let renewed = play(&moved["state"], json!([stale]));

    assert_eq!(valid["status"], "applied");
    assert_eq!(expired["reason"], "cannotCast");
    assert_eq!(renewed["reason"], "cannotCast");
}

#[test]
fn opponent_choice_and_retargeting_preserve_each_phrases_shares() {
    let mut game = state();
    let selection = &mut game["objects"][0]["front"]["spell"]["selection"];
    selection["chooser"] = json!("opponent");
    selection["modes"]
        .as_array_mut()
        .unwrap()
        .push(json!({"groups":[{
            "kind":"player","min":2,"max":2,"divide":{"amount":1,"kind":"damage"}
        }]}));
    let mut action = cast(json!([[1, 3], [2, 2]]));
    action["action"]["proposal"]["selection"]["modes"] = json!([]);
    let ready = play(&game, json!([action]));
    assert_eq!(ready["status"], "applied", "{ready}");
    assert!(ready["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|event| event["event"] == "modesChosen"
            && event["details"]["chooser"] == 1
            && event["details"]["modes"] == json!([0, 0])));
    let redirect = json!({"actor":1,"action":{"type":"apply","effects":[{
        "type":"retarget","instruction":{"kind":"changeAny","subject":{"spell":{"object":10}},
        "targets":[{"player":1},{"player":0},{"player":1},{"player":0}]}
    }]}});
    let changed = play(&ready["state"], json!([redirect]));
    assert_eq!(changed["status"], "applied", "{changed}");

    let resolved = play(&changed["state"], resolve());

    assert_eq!(resolved["state"]["players"][0]["life"], 15);
    assert_eq!(resolved["state"]["players"][1]["life"], 17);
}

#[test]
fn imported_distribution_must_cover_one_whole_group() {
    let ready = play(&state(), json!([cast(json!([[1, 3], [3, 1]]))]));
    for (first, shares) in [
        (1, json!([1, 3])),
        (0, json!([4])),
        (0, json!([0, 4])),
        (usize::MAX, json!([1, 3])),
    ] {
        let mut game = ready["state"].clone();
        let split = &mut game["stack"][0]["effects"][0];
        split["first"] = json!(first);
        split["shares"] = shares;

        let out = play(&game, json!([]));

        assert_eq!(out["status"], "invalidState", "{out}");
        assert_eq!(out["reason"], "groupDivision");
    }
}

#[test]
fn nested_programs_cannot_reapply_a_bound_division_even_in_an_unselected_branch() {
    let ready = play(&state(), json!([cast(json!([[1, 3], [3, 1]]))]));
    let copy = ready["state"]["stack"][0]["effects"][0].clone();
    let optional = json!({"type":"optional","effects":[copy]});
    for branch in [
        optional.clone(),
        json!({"type":"choices22","instruction":{"kind":"reveal","card":{"object":1},"during":[optional]}}),
        json!({"type":"optional","effects":[optional]}),
        json!({"type":"random","instruction":{
            "type":"flip","result":"heads","heads":[],"tails":[optional]
        }}),
    ] {
        let mut game = ready["state"].clone();
        game["stack"][0]["effects"]
            .as_array_mut()
            .unwrap()
            .push(branch);

        let result = play(&game, json!([]));

        assert_eq!(result["status"], "invalidState");
        assert_eq!(result["reason"], "nestedGroupDivision");
    }
}

#[test]
fn generated_group_splits_compare_native_damage_with_capped_prevention_and_trigger() {
    for total in 2..=5 {
        for first in 1..total {
            for balance in [1, 2, 4] {
                let mut game = state();
                game["batchChoices"] = json!(true);
                game["objects"][0]["front"]["spell"]["selection"] = json!({"groups":[
                    {"kind":"player","min":2,"max":2,"divide":{"kind":"damage","amount":total}}
                ]});
                game["objects"].as_array_mut().unwrap().push(json!({"id":2,"card":2,"zone":"battlefield",
                    "owner":0,"controller":0,"front":{"types":["artifact"],"triggers":[{
                        "event":"gainLife","condition":{"kind":"lifeAtLeast","amount":20},
                        "effects":[{"type":"change","subject":"controller","kind":"gainLife","amount":1}]
                    }]}}));
                let protect = json!({"actor":0,"action":{"type":"apply","effects":[
                    {"type":"shield","instruction":{"kind":"next","subject":{"player":1},"amount":balance,
                        "terms":{"rider":{"kind":"gainPrevented"}}}}
                ]}});
                let mut announce = cast(json!([]));
                announce["action"]["proposal"] = json!({"targets":[{"player":0},{"player":1}],
                    "selection":{"divisions":[[first,total-first]]}});
                let ready = play(&game, json!([protect, announce]));
                assert_eq!(ready["status"], "applied", "{ready}");

                let out = play(&ready["state"], resolve());

                let prevented = balance.min(total - first);
                let life = 20 - first + prevented;
                assert_eq!(out["state"]["players"][0]["life"], life, "{out}");
                assert_eq!(
                    out["state"]["players"][1]["life"],
                    20 - (total - first) + prevented
                );
                assert_eq!(
                    out["state"]["stack"].as_array().unwrap().len(),
                    usize::from(life >= 20),
                    "{out}"
                );
            }
        }
    }
}
