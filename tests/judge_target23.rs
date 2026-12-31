mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    let rejected = matches!(
        out["status"].as_str(),
        Some("illegal" | "invalidState" | "invalidRequest")
    );
    assert_eq!(output.status.success(), !rejected, "{out}");
    out
}

fn game() -> Value {
    json!({"turn":2,"active":0,"priority":0,"nextId":10,"players":[{"life":20},{"life":20}],
        "objects":[{"id":1,"card":1,"owner":0,"zone":"hand",
            "front":{"types":["instant"],"colors":[3],"spell":{"cost":{},"targetKind":"any",
            "minTargets":1,"maxTargets":1,"effects":[{"type":"change","subject":{"target":0},
                "kind":"damage","amount":1}]}}},
            {"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
            "front":{"types":["creature"],"power":2,"toughness":2}}]})
}

fn cast(target: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{"targets":[target]}}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn apply(effect: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[effect]}})
}

fn off_field(zone: &str, definition: Value) -> (Value, Value) {
    let mut state = game();
    state["objects"][0] = json!({"id":1,"card":1,"owner":0,"zone":zone,
        "front":{"types":["creature"],"power":2,"toughness":2,"definitions":[definition],
        "abilities":[{"cost":{},"selection":{"activationZones":[zone],
            "groups":[{"kind":"creature","min":1,"max":1}]},
            "effects":[{"type":"tap","subject":{"target":0}}]}]}});
    state["objects"][1]["front"]["hexproofFrom"] = json!([{"color":3}]);
    let activate = json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,
        "proposal":{"selection":{},"targets":[{"object":2}]}}});
    (state, activate)
}

#[test]
fn qualified_hexproof_uses_defined_not_printed_color_in_each_activation_zone() {
    for zone in ["graveyard", "hand", "exile", "command"] {
        let (mut state, activate) = off_field(zone, json!({"kind":"colors","colors":[3]}));
        let denied = run(&state, json!([activate]));
        assert_eq!(denied["reason"], "illegalTarget", "{denied}");
        assert_eq!(denied["committed"], 0);
        assert_eq!(denied["events"], json!([]));

        state["objects"][0]["front"]["colors"] = json!([3]);
        state["objects"][0]["front"]["definitions"][0]["colors"] = json!([1]);
        let out = run(&state, json!([activate, pass(0), pass(1)]));

        assert_eq!(out["status"], "applied", "{out}");
        assert_eq!(out["evaluated"][0]["status"]["tapped"], true);
    }
}

#[test]
fn ability_rechecks_live_color_or_freezes_it_at_graveyard_departure() {
    let (state, activate) = off_field(
        "graveyard",
        json!({"kind":"colorsOf","permanents":{"selector":{"object":2}}}),
    );
    // A color-setting layer runs after the color definitions. Change the
    // definition itself so the reference reads the new color in layer 5.
    let paint = |color| {
        apply(json!({"type":"modify","subject":{"object":2},
        "change":{"replaceText":{"definitions":[{"kind":"colors","colors":[color]}],
            "hexproofFrom":[{"color":3}]}}}))
    };
    let leave = apply(json!({"type":"move","subject":{"object":1},"zone":"exile"}));
    for (actions, tapped) in [
        (json!([activate, paint(3), pass(0), pass(1)]), false),
        (
            json!([activate, paint(3), leave, paint(1), pass(0), pass(1)]),
            false,
        ),
        (json!([activate, leave, paint(3), pass(0), pass(1)]), true),
    ] {
        let out = run(&state, actions);

        assert_eq!(out["status"], "applied", "{out}");
        assert_eq!(out["evaluated"][0]["status"]["tapped"], tapped);
    }
}

#[test]
fn invalid_qualified_hexproof_cannot_enter_through_a_layer() {
    for kind in ["copy", "replaceText"] {
        for bad in [json!({"color":5}), json!({"subtype":"  "})] {
            let change = json!({(kind):{"types":["creature"],"toughness":2,"hexproofFrom":[bad]}});
            let command = apply(json!({"type":"modify","subject":{"object":2},"change":change}));
            let mut state = game();

            let out = run(&state, json!([command]));

            assert_eq!(out["reason"], "hexproofQuality", "{out}");
            assert_eq!(out["committed"], 0);
            assert_eq!(out["state"]["nextId"], 10);
            assert_eq!(out["events"], json!([]));
            state["layers"] =
                json!([{"id":8,"timestamp":3,"selector":{"object":2},"changes":[change]}]);
            let imported = run(&state, json!([]));
            assert_eq!(imported["status"], "invalidState");
            assert_eq!(imported["reason"], "hexproofQuality");
        }
    }
}

#[test]
fn subtype_rewrite_cannot_turn_hexproof_into_an_empty_quality() {
    let mut state = game();
    state["objects"][1]["front"]["hexproofFrom"] = json!([{"subtype":"Knight"}]);
    state["objects"][0]["front"]["subtypes"] = json!(["Knight"]);
    let target = cast(json!({"object":2}));
    assert_eq!(run(&state, json!([target]))["reason"], "illegalTarget");
    for replacement in ["  ", "Wizard"] {
        let change = json!({"replaceSubtype":{"from":"Knight","to":replacement}});
        let command = apply(json!({"type":"modify","subject":{"object":2},"change":change}));
        let mut imported = state.clone();
        imported["layers"] =
            json!([{"id":8,"timestamp":3,"selector":{"object":2},"changes":[change]}]);

        let applied = run(&state, json!([command, target]));
        let resumed = run(&imported, json!([target]));

        if replacement == "Wizard" {
            for out in [applied, resumed] {
                assert_eq!(out["status"], "applied", "{out}");
                assert_eq!(
                    out["evaluated"][0]["front"]["hexproofFrom"][0]["subtype"],
                    "Wizard"
                );
            }
        } else {
            assert_eq!(applied["committed"], 0);
            assert_eq!(applied["events"], json!([]));
            assert_eq!(applied["state"]["nextId"], 10);
            assert_eq!(applied["reason"], "subtypeReplacement");
            assert_eq!(resumed["reason"], "subtypeReplacement");
        }
    }
}

#[test]
fn nonexistent_seat_is_an_illegal_target_not_a_malformed_game() {
    let state = game();

    let out = run(&state, json!([cast(json!({"player":7}))]));

    assert_eq!(out["status"], "illegal");
    assert_eq!(out["reason"], "illegalTarget");
    assert_eq!(out["events"], json!([]));
    assert_eq!(out["state"]["nextId"], 10);
}

#[test]
fn player_shroud_blocks_every_caster_but_hexproof_only_opponents() {
    for (seat, team) in [(0, 0), (1, 0), (2, 1)] {
        for shroud in [false, true] {
            for hexproof in [false, true] {
                let mut state = game();
                state["variant"] = json!("teams");
                state["players"] =
                    json!([{"life":20,"team":0},{"life":20,"team":0},{"life":20,"team":1}]);
                state["players"][seat]["shroud"] = json!(shroud);
                state["players"][seat]["hexproof"] = json!(hexproof);
                let target = cast(json!({"player":seat}));

                let out = run(&state, json!([target, pass(0), pass(1), pass(2)]));

                if shroud || (hexproof && team == 1) {
                    assert_eq!(out["reason"], "illegalTarget", "{out}");
                    assert_eq!(out["committed"], 0);
                    assert_eq!(out["events"], json!([]));
                    assert_eq!(out["state"]["nextId"], 10);
                } else {
                    assert_eq!(out["status"], "applied", "{out}");
                    assert_eq!(out["state"]["players"][seat]["life"], 19);
                }
            }
        }
    }
}

#[test]
fn hexproof_from_checks_each_quality_and_is_not_damage_prevention() {
    let mut state = game();
    state["objects"][1]["front"]["hexproofFrom"] = json!([{"type":"sorcery"},{"color":3}]);
    let target = cast(json!({"object":2}));
    let denied = run(&state, json!([target]));
    assert_eq!(denied["reason"], "illegalTarget", "{denied}");
    let direct = apply(json!({"type":"change","subject":{"object":2},"kind":"damage","amount":2}));
    let killed = run(&state, json!([direct]));
    assert_eq!(killed["status"], "applied", "{killed}");
    assert!(killed["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["card"] == 2 && o["zone"] == "graveyard"));

    state["objects"][0]["front"]["colors"] = json!([1]);
    let legal = run(&state, json!([target, pass(0), pass(1)]));

    assert_eq!(legal["status"], "applied", "{legal}");
    assert_eq!(legal["evaluated"][0]["status"]["damage"], 1);
}

#[test]
fn removing_hexproof_removes_all_variants_and_stops_keyword_selectors() {
    let mut state = game();
    state["objects"][1]["front"]["hexproofFrom"] = json!([{"color":3},{"type":"instant"}]);
    state["layers"] = json!([{"id":8,"timestamp":3,"selector":{"keyword":"hexproof"},
        "changes":[{"adjust":{"power":2,"toughness":2}}]}]);
    let check = run(&state, json!([{"actor":0,"action":{"type":"check"}}]));
    assert_eq!(check["evaluated"][0]["front"]["power"], 4, "{check}");
    let remove =
        apply(json!({"type":"modify","subject":{"object":2},"change":{"remove":"hexproof"}}));

    let out = run(
        &state,
        json!([remove, cast(json!({"object":2})), pass(0), pass(1)]),
    );

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["evaluated"][0]["front"]["power"], 2);
    assert_eq!(out["evaluated"][0]["status"]["damage"], 1);
}

#[test]
fn retarget_and_resolution_both_recheck_source_quality() {
    let mut state = game();
    state["objects"][1]["front"]["hexproofFrom"] = json!([{"type":"instant"}]);
    let redirect = apply(json!({"type":"retarget","instruction":{"kind":"chooseNew",
        "subject":{"spell":{"object":10}},"targets":[{"object":2}]}}));
    let rejected = run(&state, json!([cast(json!({"player":1})), redirect]));
    assert_eq!(rejected["reason"], "illegalNewTarget", "{rejected}");
    assert_eq!(
        rejected["state"]["stack"][0]["targets"],
        json!([{"player":1}])
    );

    let spell = state["objects"][0]["front"]["spell"].take();
    state["objects"][0] = json!({"id":1,"card":1,"zone":"battlefield","owner":0,"controller":0,
        "front":{"types":["artifact"],"abilities":[spell]}});
    state["objects"][1]["front"]["hexproofFrom"] = json!([{"color":2}]);
    let activate = json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,
        "proposal":{"targets":[{"object":2}]}}});
    let paint = apply(json!({"type":"modify","subject":{"object":1},"change":{"setColors":[2]}}));
    let leave = apply(json!({"type":"move","subject":{"object":1},"zone":"exile"}));
    for actions in [
        json!([activate, paint, pass(0), pass(1)]),
        json!([activate, paint, leave, pass(0), pass(1)]),
    ] {
        let out = run(&state, actions);

        assert_eq!(out["status"], "applied", "{out}");
        let receipt = out["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["event"] == "resolveStack")
            .unwrap();
        assert_eq!(receipt["details"]["resolved"], false);
    }
}
