mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(
        child.stdin.take().unwrap(),
        &json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(
        output.status.success(),
        !matches!(status, "illegal" | "invalidState")
    );
    out
}

fn game(objects: Value) -> Value {
    json!({"active":0,"priority":0,"turn":2,"nextId":10,
        "players":[{"life":20},{"life":20}],"objects":objects})
}

fn apply(effect: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[effect]}})
}

fn identity(i: Value) -> Value {
    json!({"type":"identity22","instruction":i})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn card(out: &Value, n: u64) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == n)
        .unwrap()
}

fn spell(kind: &str, back: &str) -> Value {
    game(json!([{"id":1,"card":51,"owner":0,"zone":"hand",
        "front":{"types":["artifact"],"spell":{"cost":{},"effects":[identity(json!({"kind":kind}))]}},
        "back":{"name":"Night","types":[back],"asTransforms":{"plus":3},
            "triggers":[{"event":"changesFace","itself":true,"effects":[]}]}}]))
}

fn cast_copy() -> Value {
    json!([{"actor":0,"action":{"type":"cast","card":1,"proposal":{}}},
        apply(identity(json!({"kind":"copyFrontSpell","subject":{"object":10}})))])
}

#[test]
fn front_spell_and_copy_enter_back_up_once_without_turning() {
    for kind in ["enterTransformed", "enterConverted"] {
        let stack = run(&spell(kind, "artifact"), cast_copy(), "applied");
        assert_eq!(stack["state"]["stack"].as_array().unwrap().len(), 2);
        let out = run(
            &stack["state"],
            json!([pass(0), pass(1), pass(0), pass(1)]),
            "applied",
        );

        assert_eq!(out["state"]["stack"], json!([]));
        assert_eq!(out["evaluated"].as_array().unwrap().len(), 2);
        for o in out["evaluated"].as_array().unwrap() {
            assert_eq!(o["front"]["name"], "Night");
            assert_eq!(o["status"]["transformed"], true);
            assert_eq!(o["status"]["plus"], 0);
            assert!(o["status"]["transforms"].is_null());
            assert_eq!(o["token"], o["card"] != 51);
        }
    }
}

#[test]
fn nonpermanent_back_routes_copy_to_owners_graveyard_then_ceases() {
    for kind in ["enterTransformed", "enterConverted"] {
        for back in ["instant", "sorcery"] {
            let stack = run(&spell(kind, back), cast_copy(), "applied");
            let out = run(
                &stack["state"],
                json!([pass(0), pass(1), pass(0), pass(1)]),
                "applied",
            );

            assert_eq!(out["evaluated"], json!([]));
            assert_eq!(out["state"]["objects"].as_array().unwrap().len(), 1);
            assert_eq!(card(&out, 51)["zone"], "graveyard");
            let events = out["events"].as_array().unwrap();
            assert_eq!(
                events
                    .iter()
                    .filter(|e| e["event"] == "moved" && e["details"]["to"] == "graveyard")
                    .count(),
                2
            );
            assert!(events.iter().any(|e| e["event"] == "spellCopyCeased"));
        }
    }
}

#[test]
fn back_entry_without_back_rejects_resolution_atomically() {
    let mut state = spell("enterTransformed", "artifact");
    state["objects"][0]["back"] = Value::Null;
    let stack = run(&state, json!([cast_copy()[0], pass(0)]), "applied");
    let out = run(&stack["state"], json!([pass(1)]), "illegal");
    assert_eq!(out["state"], stack["state"]);
    assert_eq!(out["events"], json!([]));
}

fn double() -> Value {
    game(
        json!([{"id":1,"card":51,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"types":["artifact"],"asTransforms":{"plus":1}},
        "back":{"types":["creature"],"toughness":0,"asTransforms":{"plus":2},
        "triggers":[{"event":"changesFace","itself":true,"into":{"transformed":true},"effects":[]}]}}]),
    )
}

fn convert() -> Value {
    apply(identity(json!({"kind":"convert","subject":{"object":1}})))
}

fn transform() -> Value {
    apply(json!({"type":"transform","subject":{"object":1}}))
}

#[test]
fn as_transforms_uses_destination_once_before_observers_and_state_actions() {
    let mut state = double();
    state["layers"] = json!([{"id":7,"timestamp":1,"selector":{"transformed":true},
        "changes":[{"grant":"flying"}]}]);
    let back = run(&state, json!([convert()]), "applied");
    assert_eq!(back["evaluated"][0]["front"]["keywords"], json!(["flying"]));
    assert_eq!(back["state"]["stack"].as_array().unwrap().len(), 1);
    assert_eq!(card(&back, 51)["status"]["plus"], 2);
    let events = back["events"].as_array().unwrap();
    let index = |name: &str| events.iter().position(|e| e["event"] == name).unwrap();
    assert!(index("asTransforms") < index("converted"));

    let front = run(&back["state"], json!([transform()]), "applied");
    assert_eq!(card(&front, 51)["status"]["plus"], 3);
    assert_eq!(card(&front, 51)["status"]["transforms"], 2);
    assert_eq!(front["evaluated"][0]["front"]["keywords"], json!([]));
}

#[test]
fn as_transforms_copy_and_ability_loss_override_printed_back() {
    for strip in [false, true] {
        let mut state = double();
        state["objects"].as_array_mut().unwrap().push(json!({"id":2,"card":52,"owner":0,
            "controller":0,"zone":"battlefield","front":{"types":["artifact"],"asTransforms":{"plus":4}}}));
        let copy = apply(
            json!({"type":"copy","subject":{"object":1},"from":{"object":2},
            "exceptions":{"withoutAbilities":strip}}),
        );
        let out = run(&state, json!([copy, transform()]), "applied");
        assert_eq!(card(&out, 51)["status"]["plus"], if strip { 0 } else { 4 });
        assert_eq!(card(&out, 51)["status"]["transforms"], 1);
    }
}

#[test]
fn merged_host_is_not_a_transformed_permanent() {
    let mut state = double();
    state["objects"][0]["back"] = Value::Null;
    state["objects"][0]["status"] =
        json!({"merged":{"timestamp":1,"under":[{"card":55,"front":{"types":["artifact"]}}]}});
    state["layers"] = json!([{"id":7,"timestamp":1,"selector":{"transformed":true},
        "changes":[{"grant":"flying"}]}]);
    let out = run(&state, json!([convert(), transform()]), "applied");
    assert_eq!(out["evaluated"][0]["front"]["keywords"], json!([]));
    assert_eq!(card(&out, 51)["status"]["plus"], 0);
}

fn melded(primary: bool, dies: bool) -> Value {
    let mut state = game(json!([
        {"id":1,"card":51,"zone":"exile","owner":0,"commander":primary,"front":{"types":["artifact"]},
         "meld":{"pair":4,"combined":{"types":["creature"],"toughness":4,"power":3}}},
        {"id":2,"card":52,"zone":"exile","owner":0,"commander":!primary,"front":{"types":["land"]},"meld":{"pair":4}}
    ]));
    state["variant"] = json!("commander");
    if dies {
        state["objects"][0]["meld"]["combined"]["triggers"] = json!([
            {"event":"dies","itself":true,"effects":[{"type":"move","subject":"related","zone":"hand"}]}]);
    }
    let meld = apply(identity(
        json!({"kind":"meld","first":{"object":2},"second":{"object":1}}),
    ));
    let out = run(&state, json!([meld]), "applied");
    assert_eq!(out["evaluated"][0]["commander"], true);
    out["state"].clone()
}

fn move_meld(zone: &str) -> Value {
    apply(json!({"type":"move","subject":{"object":10},"zone":zone}))
}

#[test]
fn melded_commander_replacement_redirects_only_designated_half_or_rolls_back() {
    for primary in [true, false] {
        let state = melded(primary, false);
        for zone in ["library", "hand"] {
            let mut action = move_meld(zone);
            let pending = run(&state, json!([action]), "choiceRequired");
            assert_eq!(pending["state"], state);
            assert_eq!(pending["events"], json!([]));
            action["choices"] = json!([1]);
            let out = run(&state, json!([action]), "applied");
            for id in [51, 52] {
                let commander = (id == 51) == primary;
                assert_eq!(
                    card(&out, id)["zone"],
                    if commander { "command" } else { zone }
                );
                assert_eq!(card(&out, id)["commander"], commander);
            }
        }
    }
}

#[test]
fn meld_split_tracks_both_public_successors_but_not_later_command_move() {
    let state = melded(false, true);
    for redirect in [0, 1] {
        let mut action = move_meld("graveyard");
        action["choices"] = json!([1, redirect]);
        let split = run(&state, json!([action]), "applied");
        let stack = split["state"]["stack"].as_array().unwrap();
        assert_eq!(stack.len(), 1);
        assert_eq!(stack[0]["related"], 11);
        assert_eq!(stack[0]["relatedComponents"], json!([12]));
        let mut resolve = pass(1);
        if redirect == 0 {
            resolve["choices"] = json!([0]);
        }
        let out = run(&split["state"], json!([pass(0), resolve]), "applied");
        assert_eq!(card(&out, 51)["zone"], "hand");
        assert_eq!(
            card(&out, 52)["zone"],
            if redirect == 0 { "hand" } else { "command" }
        );
    }
}

#[test]
fn blinking_melded_commander_returns_both_as_separate_fronts_before_sbas() {
    let state = melded(false, false);
    let mut blink = apply(json!({"type":"blink","subject":{"object":10}}));
    blink["choices"] = json!([0]);
    let out = run(&state, json!([blink]), "applied");
    assert_eq!(out["evaluated"].as_array().unwrap().len(), 2);
    for id in [51, 52] {
        assert_eq!(card(&out, id)["zone"], "battlefield");
        assert_eq!(card(&out, id)["commander"], id == 52);
    }
}

#[test]
fn melded_damage_counts_for_physical_commander_not_combined_face_provider() {
    let mut state = melded(false, false);
    state["step"] = json!("combatDamage");
    state["combat"] = json!({"attacks":[{"attacker":10,"defender":{"player":1}}]});
    let out = run(
        &state,
        json!([{"actor":0,"action":{"type":"assign",
        "hits":[{"source":10,"victim":{"player":1},"amount":3}]}}]),
        "applied",
    );
    assert_eq!(
        out["state"]["players"][1]["commanderDamage"],
        json!({"52":3})
    );
}

fn concealed(origin: &str) -> Value {
    let state = game(json!([
        {"id":1,"card":51,"zone":"library","owner":0,"front":{"types":["creature"],"toughness":2,
            "manaCost":{"generic":1},"morph":{"life":1},"disguise":{"life":2,"discard":1}}},
        {"id":2,"card":52,"zone":"battlefield","controller":0,"owner":0,"front":{"types":["land"],"manaLane":0}},
        {"id":3,"card":53,"zone":"hand","owner":0,"front":{"types":["artifact"]}},
        {"id":4,"card":54,"zone":"battlefield","owner":0,"controller":0,
            "front":{"types":["artifact"],"disguise":{"life":4},"manaCost":{"generic":5}}}
    ]));
    let down = apply(
        json!({"type":"hidden22","instruction":{"kind":origin,"subject":"controller","cards":{"top":1}}}),
    );
    run(&state, json!([down]), "applied")["state"].clone()
}

fn paid(route: &str) -> Value {
    json!({"actor":0,"action":{"type":"face","instruction":{
        "kind":"turnUpPaid","route":route,"object":10,"payment":[0,0,0,0,0,0]}}})
}

#[test]
fn concealed_printed_cost_shows_physical_creature_before_mana_even_under_copy() {
    for origin in ["manifest", "cloak"] {
        let copy = apply(json!({"type":"copy","subject":{"object":10},"from":{"object":4}}));
        let copied = run(&concealed(origin), json!([copy]), "applied");
        let mut action = paid("printed");
        action["action"]["instruction"]["manaSources"] = json!([2]);
        action["action"]["instruction"]["payment"] = json!([1, 0, 0, 0, 0, 0]);
        let out = run(&copied["state"], json!([action]), "applied");

        assert_eq!(out["events"][0]["event"], "printedCostShown");
        assert_eq!(out["events"][0]["details"]["types"], json!(["creature"]));
        assert_eq!(out["events"][0]["details"]["cost"]["generic"], 1);
        assert_eq!(card(&out, 52)["status"]["tapped"], true);
        assert_eq!(card(&out, 51)["id"], 10);
        assert_eq!(out["evaluated"][0]["front"]["types"], json!(["artifact"]));
        let disguise = run(&copied["state"], json!([paid("disguise")]), "applied");
        assert_eq!(disguise["state"]["players"][0]["life"], 16);
    }
}

#[test]
fn concealed_fixed_cost_routes_pay_independently_and_reject_incomplete_discard() {
    for origin in ["manifest", "cloak"] {
        let state = concealed(origin);
        let mut action = paid("disguise");
        let missing = run(&state, json!([action]), "illegal");
        assert_eq!(missing["state"], state);
        assert_eq!(missing["events"], json!([]));
        action["action"]["instruction"]["discard"] = json!([3]);
        let out = run(&state, json!([action]), "applied");
        assert_eq!(out["events"][0]["event"], "disguiseCostShown");
        assert_eq!(out["state"]["players"][0]["life"], 18);
        assert_eq!(card(&out, 53)["zone"], "graveyard");
        assert_eq!(card(&out, 51)["status"]["faceDown"], false);
        assert!(card(&out, 51)["status"]["concealed"].is_null());
        let morph = run(&state, json!([paid("morph")]), "applied");
        assert_eq!(morph["state"]["players"][0]["life"], 19);
        assert_eq!(card(&morph, 53)["zone"], "hand");
    }
}

#[test]
fn disguise_late_shortfall_and_source_sacrifice_preserve_concealed_checkpoint() {
    let mut state = concealed("cloak");
    state["objects"][0]["front"]["disguise"]["generic"] = json!(1);
    let mut action = paid("disguise");
    action["action"]["instruction"]["discard"] = json!([3]);
    action["action"]["instruction"]["paymentOrder"] = json!([1, 2, 0]);
    let out = run(&state, json!([action]), "illegal");
    assert_eq!(out["reason"], "manaPayment");
    assert_eq!(out["state"], state);
    assert_eq!(out["events"], json!([]));

    state["objects"][0]["front"]["disguise"]["special"] = json!([{"type":"sacrifice","kind":null}]);
    let mut sacrifice = paid("disguise");
    sacrifice["action"]["instruction"]["specialObjects"] = json!([10]);
    let out = run(&state, json!([sacrifice]), "illegal");
    assert_eq!(out["rule"], "702.168d");
    assert_eq!(out["state"], state);
}

#[test]
fn copied_disguise_on_concealed_instant_reveals_without_turning_or_triggering() {
    for origin in ["manifest", "cloak"] {
        let mut state = concealed(origin);
        state["objects"][0]["front"] = json!({"types":["instant"]});
        let copy = apply(json!({"type":"copy","subject":{"object":10},"from":{"object":4}}));
        let out = run(&state, json!([copy, paid("disguise")]), "applied");
        assert_eq!(out["state"]["players"][0]["life"], 16);
        assert_eq!(card(&out, 51)["status"]["faceDown"], true);
        assert_eq!(card(&out, 51)["status"]["concealed"], origin);
        let events = out["events"].as_array().unwrap();
        assert_eq!(events.last().unwrap()["event"], "revealed");
        assert!(!events.iter().any(|e| e["event"] == "turnedUp"));
    }
}

#[test]
fn sba_death_of_melded_commander_tracks_one_trigger_and_two_successors() {
    let mut state = melded(true, true);
    state["objects"][0]["status"]["damage"] = json!(4);
    let check = json!({"actor":0,"choices":[0,0],"action":{"type":"check"}});
    let out = run(&state, json!([check]), "applied");
    assert_eq!(out["state"]["stack"].as_array().unwrap().len(), 1);
    assert_eq!(out["state"]["stack"][0]["relatedComponents"], json!([12]));
    assert_eq!(card(&out, 51)["zone"], "graveyard");
    assert_eq!(card(&out, 52)["zone"], "graveyard");
}
