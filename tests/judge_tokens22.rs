mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "nextId":100,"objects":[
        {"id":1,"card":1,"zone":"battlefield","owner":0,"controller":0,
            "front":{"types":["creature"],"power":1,"toughness":4}},
        {"id":2,"card":2,"zone":"battlefield","owner":1,"controller":1,
            "front":{"types":["creature"],"power":2,"toughness":4}}]})
}

fn run(state: Value, actions: Value, status: &str) -> Value {
    let input = json!({"operation":"adjudicate","version":8,"state":state,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert_eq!(out["status"], status, "{out}");
    let failed = matches!(status, "illegal" | "invalidState" | "invalidRequest");
    assert_eq!(output.status.code(), Some(i32::from(failed)));
    out
}

fn apply(state: Value, effects: Value, choices: &[usize], status: &str) -> Value {
    run(
        state,
        json!([{"actor":0,"choices":choices,"action":{"type":"apply","effects":effects}}]),
        status,
    )
}

fn events<'a>(out: &'a Value, name: &str) -> Vec<&'a Value> {
    out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == name)
        .map(|e| &e["details"])
        .collect()
}

fn equipped() -> Value {
    let mut state = game();
    state["objects"].as_array_mut().unwrap().push(json!({
        "id":3,"card":3,"zone":"battlefield","owner":0,"controller":0,
        "status":{"attachedTo":1},"front":{"types":["artifact"],"subtypes":["Equipment"],
        "triggers":[{"event":"becomesUnattached","itself":true,"effects":[]}]}}));
    state
}

#[test]
fn changing_host_and_detaching_remember_old_hosts_but_no_ops_do_not_trigger() {
    let attach = |id| json!({"type":"attach","item":{"object":3},"host":{"object":id}});
    let detach = json!({"type":"detach","item":{"object":3}});
    let effects = json!([attach(1), attach(3), attach(2), detach, detach]);

    let out = apply(equipped(), effects, &[0], "applied");

    let fired = events(&out, "triggered");
    assert_eq!(fired.len(), 2);
    assert_eq!(fired[0]["related"], 1);
    assert_eq!(fired[1]["related"], 2);
}

#[test]
fn either_side_leaving_triggers_equipment_once_from_old_field() {
    for id in [1, 3] {
        let effects = json!([{"type":"move","subject":{"object":id},"zone":"exile"}]);

        let out = apply(equipped(), effects, &[], "applied");

        assert_eq!(events(&out, "triggered").len(), 1);
        assert_eq!(out["state"]["stack"][0]["source"], 3);
        assert_eq!(out["state"]["stack"][0]["related"], 1);
    }
}

#[test]
fn batch_airbend_observes_one_separation_in_either_departure_order() {
    for (first, second) in [(2, 3), (3, 2), (1, 2), (2, 1)] {
        let mut state = equipped();
        state["batchChoices"] = json!(true);
        state["objects"][2]["status"]["attachedTo"] = json!(2);
        state["objects"][2]["front"]["triggers"] = json!([]);
        state["objects"][0]["front"]["triggers"] = json!([{"event":"becomesUnattached",
            "effects":[{"type":"change","subject":"controller","kind":"gainLife","amount":1}]}]);
        let actions = json!([
            {"actor":0,"action":{"type":"apply","effects":[{"type":"identity22",
                "instruction":{"kind":"airbend","subjects":[{"object":first},{"object":second}]}}]}},
            {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}
        ]);

        let out = run(state, actions, "applied");

        assert_eq!(events(&out, "detached"), [&json!({"object":3,"host":2})]);
        let fired = events(&out, "triggered");
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0]["source"], 1);
        assert_eq!(fired[0]["related"], 2);
        assert_eq!(out["state"]["players"][0]["life"], 21);
    }
}

#[test]
fn non_batch_airbend_stops_before_losing_a_detach_observer() {
    for (first, second) in [(1, 2), (2, 1)] {
        let mut state = equipped();
        state["objects"][2]["status"]["attachedTo"] = json!(2);
        state["objects"][2]["front"]["triggers"] = json!([]);
        state["objects"][0]["front"]["triggers"] =
            json!([{"event":"becomesUnattached","effects":[]}]);
        let effects = json!([{"type":"identity22","instruction":{"kind":"airbend",
            "subjects":[{"object":first},{"object":second}]}}]);

        let out = apply(state, effects, &[], "unsupported");

        assert_eq!(out["reason"], "simultaneousAirbendObservers");
        assert_eq!(out["events"], json!([]));
        assert_eq!(out["state"]["nextId"], 100);
        assert_eq!(out["state"]["objects"][2]["status"]["attachedTo"], 2);
    }
}

#[test]
fn departing_player_detaches_aura_without_aliasing_the_same_object_number() {
    let mut state = equipped();
    state["players"]
        .as_array_mut()
        .unwrap()
        .push(json!({"life":20}));
    let aura = &mut state["objects"][2];
    aura["status"]["attachedTo"] = json!({"player":1});
    aura["front"]["types"] = json!(["enchantment"]);
    aura["front"]["subtypes"] = json!(["Aura"]);
    aura["front"]["enchant"] = json!("player");

    let out = run(
        state,
        json!([{"actor":1,"action":{"type":"concede"}}]),
        "applied",
    );

    assert_eq!(events(&out, "detached")[0]["host"], json!({"player":1}));
    assert_eq!(events(&out, "triggered").len(), 1);
    assert_eq!(events(&out, "triggered")[0]["related"], Value::Null);
    assert_eq!(out["state"]["objects"][0]["zone"], "graveyard");
}

#[test]
fn simultaneous_death_preserves_observer_that_leaves_before_the_host() {
    let mut state = equipped();
    state["objects"][2]["status"]["attachedTo"] = json!(2);
    state["objects"][2]["front"]["triggers"] = json!([]);
    state["objects"][0]["front"]["triggers"] = json!([{"event":"becomesUnattached","effects":[]}]);
    let effects = json!([
        {"type":"change","subject":{"object":1},"kind":"damage","amount":4},
        {"type":"change","subject":{"object":2},"kind":"damage","amount":4}
    ]);

    let out = apply(state, effects, &[], "applied");

    assert_eq!(events(&out, "triggered").len(), 1);
    assert_eq!(out["state"]["stack"][0]["source"], 1);
    assert_eq!(out["state"]["stack"][0]["related"], 2);
}

#[test]
fn creation_reads_raw_type_and_entry_reads_animated_type_without_tap_trigger() {
    for (kind, count) in [("artifact", 2), ("creature", 1)] {
        let mut state = game();
        state["players"][0]["doubleTokensOfType"] = json!(kind);
        state["batchChoices"] = json!(true);
        state["layers"] = json!([{"id":6,"timestamp":5,"source":2,"selector":{"type":"artifact"},
            "changes":[{"addType":"creature"},{"set":{"power":2,"toughness":2}}]}]);
        state["entry"] = json!([{"id":7,"permanentType":"creature","effect":{"kind":"tapped"}}]);
        state["objects"][0]["front"]["triggers"] = json!([{"event":"becomesTapped","effects":[]}]);
        let effects = json!([{"type":"token","count":1,"subject":"controller",
            "face":{"types":["artifact"]}}]);

        let out = apply(state, effects, &[], "applied");

        assert_eq!(events(&out, "tokenCreated").len(), count);
        assert_eq!(events(&out, "creationReplacement").len(), count - 1);
        assert_eq!(events(&out, "entryReplacement").len(), count);
        assert!(events(&out, "triggered").is_empty());
        for i in 0..count {
            assert_eq!(out["state"]["objects"][i]["status"]["tapped"], true);
        }
    }
}

fn hand() -> Value {
    let mut state = game();
    for (id, kind) in [(3, "artifact"), (4, "land"), (5, "instant")] {
        state["objects"].as_array_mut().unwrap().push(json!({
            "id":id,"card":id,"zone":"hand","owner":0,"front":{"types":[kind]}}));
    }
    state
}

#[test]
fn delegated_choice_shows_hand_then_returns_graveyard_order_to_owner() {
    let effects = json!([{"type":"discard","subject":"controller","count":2,
        "selection":{"player":1}}]);

    let first = apply(hand(), effects.clone(), &[], "choiceRequired");
    let order = apply(hand(), effects.clone(), &[2, 0], "choiceRequired");
    let out = apply(hand(), effects, &[2, 0, 1], "applied");

    assert_eq!(first["actor"], 1);
    assert_eq!(first["shown"].as_array().unwrap().len(), 3);
    assert_eq!(order["actor"], 0);
    assert_eq!(order["options"], json!([5, 3]));
    assert_eq!(order["events"], json!([]));
    assert_eq!(out["state"]["objects"][0]["card"], 3);
    assert_eq!(out["state"]["objects"][1]["card"], 5);
}

#[test]
fn random_discard_samples_without_replacement_and_rejects_bad_replay_atomically() {
    let effects = |indices: Value| {
        json!([{"type":"tap","subject":{"object":1}},
        {"type":"discard","subject":"controller","count":2,"selection":{"random":indices}}])
    };

    let out = apply(hand(), effects(json!([1, 1])), &[0], "applied");
    let bad = apply(hand(), effects(json!([1, 2])), &[], "invalidRequest");

    assert_eq!(out["state"]["objects"][0]["card"], 4);
    assert_eq!(out["state"]["objects"][1]["card"], 5);
    assert_eq!(bad["events"], json!([]));
    assert_eq!(bad["state"]["objects"][0]["status"]["tapped"], false);
}

#[test]
fn hidden_discard_cannot_supply_nonland_for_connive_unless_revealed() {
    for reveal in [false, true] {
        let mut state = hand();
        state["players"][0]["cantDraw"] = json!(true);
        state["players"][0]["discardToLibrary"] = json!({"reveal":reveal});
        let effects =
            json!([{"type":"perform","instruction":{"kind":"connive","subject":{"object":1}}}]);

        let out = apply(state, effects, &[0], "applied");

        assert_eq!(events(&out, "connive")[0]["nonlands"], u8::from(reveal));
        assert_eq!(events(&out, "discardReplacement")[0]["defined"], reveal);
        assert_eq!(out["state"]["objects"][0]["zone"], "library");
    }
}

#[test]
fn typed_hidden_cost_rolls_back_life_tap_and_stack_but_revealed_or_untyped_can_pay() {
    for (typed, reveal) in [(true, false), (true, true), (false, false)] {
        let mut state = hand();
        state["players"][0]["discardToLibrary"] = json!({"reveal":reveal});
        let mut cost = json!({"life":2,"special":[{"type":"tap","kind":"creature"}]});
        let proposal = if typed {
            cost["special"]
                .as_array_mut()
                .unwrap()
                .push(json!({"type":"discard","kind":"artifact"}));
            json!({"specialObjects":[1,3]})
        } else {
            cost["discard"] = json!(1);
            json!({"discard":[3],"specialObjects":[1]})
        };
        state["objects"][4]["front"]["spell"] = json!({"cost":cost});
        let cast = json!([{"actor":0,"action":{"type":"cast","card":5,"proposal":proposal}}]);
        let fails = typed && !reveal;

        let out = run(state, cast, if fails { "illegal" } else { "applied" });

        if fails {
            assert_eq!(out["rule"], "701.9c");
            assert_eq!(out["events"], json!([]));
            assert_eq!(out["state"]["players"][0]["life"], 20);
            assert_eq!(out["state"]["objects"][0]["status"]["tapped"], false);
            assert_eq!(out["state"]["nextId"], 100);
            assert_eq!(out["state"]["stack"], json!([]));
        } else {
            assert_eq!(out["state"]["objects"][0]["zone"], "library");
            assert_eq!(out["state"]["players"][0]["life"], 18);
        }
    }
}

#[test]
fn self_fight_doubles_damage_once_and_missing_fighter_never_fights() {
    let mut state = game();
    state["objects"][0]["front"]["triggers"] =
        json!([{"event":"fights","itself":true,"effects":[]}]);
    let effects = json!([
        {"type":"fight","first":{"object":1},"second":{"object":1}},
        {"type":"move","subject":{"object":2},"zone":"graveyard"},
        {"type":"fight","first":{"object":1},"second":{"object":2}}
    ]);

    let out = apply(state, effects, &[], "applied");

    assert_eq!(events(&out, "fight").len(), 1);
    assert_eq!(events(&out, "triggered").len(), 1);
    assert_eq!(out["state"]["stack"][0]["related"], 1);
    assert_eq!(out["state"]["objects"][1]["status"]["damage"], 2);
}

#[test]
fn fight_with_zero_power_still_triggers_for_each_participant_before_death() {
    let mut state = game();
    state["objects"][0]["front"]["power"] = json!(0);
    state["objects"][0]["front"]["toughness"] = json!(1);
    for i in 0..2 {
        state["objects"][i]["front"]["triggers"] =
            json!([{"event":"fights","itself":true,"effects":[]}]);
    }

    let out = apply(
        state,
        json!([{"type":"fight","first":{"object":1},"second":{"object":2}}]),
        &[],
        "applied",
    );

    assert_eq!(events(&out, "triggered").len(), 2);
    assert_eq!(out["state"]["objects"][0]["zone"], "graveyard");
    assert_eq!(out["state"]["stack"][0]["source"], 2);
}

#[test]
fn repeated_tap_and_untap_only_trigger_on_edges_and_order_atomically() {
    let mut state = game();
    state["objects"][0]["front"]["triggers"] = json!([
        {"event":"becomesTapped","itself":true,"effects":[]},
        {"event":"becomesUntapped","itself":true,"effects":[]}
    ]);
    let tap = json!({"type":"tap","subject":{"object":1}});
    let untap = json!({"type":"untap","subject":{"object":1}});
    let effects = json!([untap, tap, tap, untap, untap]);

    let pending = apply(state.clone(), effects.clone(), &[], "choiceRequired");
    let out = apply(state, effects, &[0], "applied");

    assert_eq!(pending["events"], json!([]));
    assert_eq!(events(&out, "triggered").len(), 2);
    assert_eq!(events(&out, "triggered")[0]["signal"], "becomesTapped");
    assert_eq!(events(&out, "triggered")[1]["signal"], "becomesUntapped");
}
