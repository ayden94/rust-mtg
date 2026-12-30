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
    let out = child.wait_with_output().unwrap();
    let r = ruling::response(&out.stdout);
    assert_eq!(r["status"], status, "{r}");
    assert!(out.status.success(), "{r}");
    r
}
fn game(objects: Value) -> Value {
    json!({"batchChoices":true,"nextId":30,"turn":1,"active":0,"priority":0,
        "objects":objects,"players":[{"life":20},{"life":20}]})
}
fn kw(i: Value, choices: &[usize]) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"apply","effects":[{"type":"identity22","instruction":i}]}})
}
fn permanent(id: u64, kind: &str) -> Value {
    json!({"id":id,"card":id+40,"owner":0,"controller":0,"zone":"battlefield","front":{"types":[kind]}})
}
fn card(s: &Value, n: u64) -> &Value {
    s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == n)
        .unwrap()
}
fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

#[test]
fn prospective_incubator_controller_orders_counter_rewrites_before_entry_observation() {
    let mut witness = permanent(1, "artifact");
    witness["front"]["triggers"] = json!([{"event":"enters","effects":[]}]);
    let mut s = game(json!([witness]));
    s["entry"] =
        json!([{"id":8,"ownFace":"Incubator Token","effect":{"kind":"control","player":1}}]);
    s["replacements"] = json!([
        {"id":10,"kind":"plus","rewrite":{"add":1},"once":true},
        {"id":11,"kind":"plus","rewrite":{"multiply":2}},
        {"id":12,"target":{"object":1},"kind":"plus","rewrite":"prevent"}
    ]);
    let actions = |choices: &[usize]| json!([kw(json!({"kind":"incubate","count":3}), choices)]);
    let pending = run(&s, actions(&[]), "choiceRequired");
    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["options"], json!([10, 11]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(pending["state"]["nextId"], 30);
    for (order, n) in [(0, 8), (1, 7)] {
        let r = run(&s, actions(&[order]), "applied");
        let token = card(&r["state"], 30);
        assert_eq!(
            (token["owner"].as_u64(), token["controller"].as_u64()),
            (Some(0), Some(1))
        );
        assert_eq!(token["status"]["plus"], n);
        assert_eq!(r["state"]["replacements"].as_array().unwrap().len(), 2);
        let events = r["events"].as_array().unwrap();
        let index = |name| events.iter().position(|e| e["event"] == name).unwrap();
        assert!(index("change") < index("triggered"));
    }
    s["batchChoices"] = json!(false);
    assert_eq!(
        run(&s, actions(&[]), "unsupported")["reason"],
        "entryCounterReplacement"
    );
}

#[test]
fn departing_replacement_source_and_leave_observer_see_whole_airbend_event() {
    let mut witness = permanent(1, "artifact");
    witness["front"]["triggers"] = json!([{"event":"leaves","effects":[]}]);
    let mut s = game(json!([witness, permanent(2, "land")]));
    s["layers"] = json!([{"id":7,"source":1,"timestamp":1,"selector":{"object":2},"changes":[{"control":1}]}]);
    s["airbendReplacements"] = json!([
        {"id":8,"source":1,"target":2,"zone":"graveyard"},
        {"id":9,"source":1,"target":2,"zone":"hand"}
    ]);
    let actions = |choices: &[usize]| {
        json!([kw(
            json!({"kind":"airbend","subjects":[{"object":1},{"object":2}]}),
            choices
        )])
    };
    let pending = run(&s, actions(&[]), "choiceRequired");
    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["options"], json!([8, 9]));
    assert_eq!(pending["events"], json!([]));
    for (ordering, zone) in [(0, "graveyard"), (1, "hand")] {
        let r = run(&s, actions(&[ordering, 0]), "applied");
        assert_eq!(card(&r["state"], 42)["zone"], zone);
        assert_ne!(card(&r["state"], 42)["status"]["airbent"], true);
        assert_eq!(card(&r["state"], 41)["status"]["airbent"], true);
        let stack = r["state"]["stack"].as_array().unwrap();
        assert_eq!(stack.len(), 2);
        assert!(stack
            .iter()
            .all(|f| f["source"] == 1 && f["controller"] == 0));
        assert_ne!(stack[0]["related"], stack[1]["related"]);
        let leave = r["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["event"] == "triggered" && e["details"]["object"] == 2)
            .unwrap();
        assert_eq!(leave["details"]["actor"], 1);
        let ev = r["events"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["event"] == "airbent")
            .unwrap();
        assert_eq!(ev["details"]["objects"], json!([1]));
    }
}

#[test]
fn competing_graveyard_arrivals_are_ordered_without_an_airbend_signal() {
    let mut s = game(json!([permanent(1, "artifact"), permanent(2, "land")]));
    s["airbendReplacements"] = json!([
        {"id":8,"target":1,"zone":"graveyard"}, {"id":9,"target":2,"zone":"graveyard"}]);
    let actions = |choices: &[usize]| {
        json!([kw(
            json!({"kind":"airbend","subjects":[{"object":1},{"object":2}]}),
            choices
        )])
    };
    let pending = run(&s, actions(&[]), "choiceRequired");
    assert_eq!(pending["rule"], "404.3");
    assert_eq!(pending["events"], json!([]));
    for (choice, card) in [(0, 41), (1, 42)] {
        let r = run(&s, actions(&[choice]), "applied");
        assert_eq!(r["state"]["objects"][0]["card"], card);
        assert!(r["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["event"] != "airbent"));
    }
}

#[test]
fn two_stack_spells_and_a_permanent_airbend_once_and_do_not_count_duplicates() {
    let mut s = game(json!([
        permanent(1, "artifact"),
        permanent(2, "artifact"),
        permanent(3, "artifact"),
        permanent(4, "artifact")
    ]));
    s["objects"][3]["front"]["triggers"] = json!([{"event":"airbends","effects":[]}]);
    s["stack"] = json!([]);
    for (i, id) in [(1, 2), (2, 3)] {
        s["objects"][i]["zone"] = json!("stack");
        s["objects"][i]["front"]["types"] = json!(["instant"]);
        s["stack"].as_array_mut().unwrap().push(json!({"controller":0,"source":id,"spell":true,"effects":[],"targets":[],"targetKind":"any","distribution":[]}));
    }
    let a = kw(
        json!({"kind":"airbend","subjects":[{"object":2},{"object":1},{"object":3},{"object":2}]}),
        &[],
    );
    let r = run(&s, json!([a]), "applied");
    let ev = r["events"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["event"] == "airbent")
        .unwrap();
    assert_eq!(ev["details"]["spells"], 2);
    assert_eq!(ev["details"]["objects"], json!([2, 1, 3]));
    assert_eq!(r["state"]["stack"].as_array().unwrap().len(), 1);
    assert_eq!(r["state"]["stack"][0]["source"], 4);
    s["airbendReplacements"] = json!([{"id":8,"target":2,"zone":"hand"}]);
    let replaced = kw(json!({"kind":"airbend","subjects":[{"object":2}]}), &[]);
    let r = run(&s, json!([replaced]), "applied");
    assert!(r["events"]
        .as_array()
        .unwrap()
        .iter()
        .all(|e| e["event"] != "airbent" && e["event"] != "triggered"));
    assert_eq!(r["state"]["stack"].as_array().unwrap().len(), 1);
}

#[test]
fn earthbent_merged_land_returns_only_tracked_survivors_together_tapped() {
    let mut land = permanent(1, "land");
    land["owner"] = json!(1);
    land["status"] =
        json!({"merged":{"timestamp":1,"under":[{"card":99,"front":{"types":["land"]}}]}});
    let s = game(json!([land]));
    let r = run(
        &s,
        json!([
            kw(
                json!({"kind":"earthbend","subject":{"object":1},"count":2}),
                &[]
            ),
            kw(json!({"kind":"airbend","subjects":[{"object":1}]}), &[0])
        ]),
        "applied",
    );
    let state = &r["state"];
    assert_eq!(state["stack"].as_array().unwrap().len(), 1);
    assert_eq!(
        state["stack"][0]["relatedComponents"],
        json!([card(state, 99)["id"]])
    );
    for retire in [false, true] {
        let mut actions = vec![];
        if retire {
            actions.push(json!({"actor":0,"action":{"type":"move","object":card(state,41)["id"],"zone":"exile","player":0,"bottom":false}}));
        }
        actions.extend([pass(0), pass(1)]);
        let returned = run(state, json!(actions), "applied");
        for n in [41, 99] {
            let o = card(&returned["state"], n);
            if n == 41 && retire {
                assert_eq!(o["zone"], "exile");
                continue;
            }
            assert_eq!(o["zone"], "battlefield");
            assert_eq!(o["controller"], 0);
            assert_eq!(o["owner"], 1);
            assert_eq!(o["status"]["tapped"], true);
            assert_eq!(o["status"]["plus"], 0);
            assert_ne!(o["id"], card(state, n)["id"]);
        }
    }
}

#[test]
fn creation_multiplier_precedes_each_incubators_entry_and_counter_replacement() {
    let mut s = game(json!([]));
    s["players"][0]["doubleTokensOfType"] = json!("artifact");
    s["entry"] =
        json!([{"id":8,"ownFace":"Incubator Token","effect":{"kind":"control","player":1}}]);
    s["replacements"] = json!([
        {"id":10,"kind":"plus","rewrite":{"add":1},"once":true},
        {"id":11,"kind":"plus","rewrite":{"multiply":2}}
    ]);
    let actions = |choices: &[usize]| json!([kw(json!({"kind":"incubate","count":3}), choices)]);
    let pending = run(&s, actions(&[]), "choiceRequired");
    assert_eq!(pending["state"]["nextId"], 30);
    assert_eq!(pending["state"]["objects"], json!([]));
    assert_eq!(pending["actor"], 1);
    for (order, first) in [(0, 8), (1, 7)] {
        let result = run(&s, actions(&[order]), "applied");

        assert_eq!(result["state"]["objects"].as_array().unwrap().len(), 2);
        for (number, plus) in [(30, first), (31, 6)] {
            let token = card(&result["state"], number);
            assert_eq!(token["status"]["plus"], plus);
            assert_eq!(token["controller"], 1);
            assert_eq!(token["owner"], 0);
        }
        assert_eq!(result["state"]["replacements"].as_array().unwrap().len(), 1);
    }
}
