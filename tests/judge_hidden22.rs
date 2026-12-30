mod ruling;

use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn run(request: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let reply = ruling::response(&output.stdout);
    assert_eq!(reply["status"], status, "{reply}");
    reply
}
fn judge(state: &Value, actions: Value, status: &str) -> Value {
    run(
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
        status,
    )
}
fn card(id: u64, ty: &str, mv: u64) -> Value {
    json!({"id":id,"card":id+40,"owner":0,"zone":"library","front":{"name":format!("Secret{id}"),"types":[ty],"manaValue":mv,"power":3,"toughness":4}})
}
fn game(cards: Vec<Value>) -> Value {
    json!({"active":0,"priority":0,"turn":2,"nextId":10,"players":[{"life":20,"mana":[2,0,0,0,0,0]},{"life":20}],"objects":cards})
}
fn apply(instruction: Value, choices: Value) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"apply","effects":[{"type":"hidden22","instruction":instruction}]}})
}
fn obj(reply: &Value, card: u64) -> &Value {
    reply["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == card)
        .unwrap()
}

#[test]
fn conceal_tracks_origin_masks_front_and_turns_up_without_zone_change() {
    for (kind, origin) in [("manifest", "manifest"), ("cloak", "cloak")] {
        let mut c = card(1, "creature", 1);
        c["front"]["manaCost"] = json!({"generic":1});
        c["front"]["disguise"] = json!({});
        c["front"]["morph"] = json!({});
        let state = game(vec![c, card(2, "instant", 0)]);
        let down = judge(
            &state,
            json!([apply(
                json!({"kind":kind,"subject":"controller","cards":{"top":2}}),
                json!([])
            )]),
            "applied",
        );
        assert_eq!(obj(&down, 41)["id"], 10);
        assert_eq!(obj(&down, 42)["id"], 11);
        assert_eq!(obj(&down, 41)["status"]["concealed"], origin);
        for viewer in [0, 1] {
            let v = run(
                json!({"version":8,"operation":"view","viewer":viewer,"state":down["state"]}),
                "applied",
            );
            assert_eq!(v.to_string().contains("Secret1"), viewer == 0);
            let f = &v["view"]["objects"][0]["characteristics"];
            assert_eq!(
                f["keywords"],
                if kind == "cloak" {
                    json!(["wardTwo"])
                } else {
                    json!([])
                }
            );
            assert_eq!(f["types"], json!(["creature"]));
            assert_eq!(f["power"], 2);
            assert_eq!(f["name"], "");
        }
        for (route, pay) in [("printed", 1), ("disguise", 0), ("morph", 0)] {
            let action = json!({"actor":0,"action":{"type":"face","instruction":{"kind":"turnUp","route":route,"object":10,"payment":[pay,0,0,0,0,0]}}});
            let up = judge(&down["state"], json!([action]), "applied");
            assert_eq!(obj(&up, 41)["id"], 10);
            assert_eq!(obj(&up, 41)["status"]["faceDown"], false);
            assert_eq!(up["state"]["players"][0]["mana"][0], 2 - pay);
        }
        let reveal = judge(
            &down["state"],
            json!([apply(
                json!({"kind":"turnFaceUp","subject":{"object":11}}),
                json!([])
            )]),
            "applied",
        );
        assert_eq!(obj(&reveal, 42)["status"]["faceDown"], true);
        assert!(reveal["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["event"] == "revealed"));
    }
}

#[test]
fn printed_route_rejects_costless_wrong_type_wrong_actor_and_wrong_payment() {
    for case in ["costless", "type", "actor", "payment"] {
        let mut c = card(1, if case == "type" { "land" } else { "creature" }, 1);
        if case != "costless" {
            c["front"]["manaCost"] = json!({"generic":1});
        }
        let down = judge(
            &game(vec![c]),
            json!([apply(
                json!({"kind":"manifest","subject":"controller","cards":{"top":1}}),
                json!([])
            )]),
            "applied",
        );
        let mut state = down["state"].clone();
        let actor = u8::from(case == "actor");
        state["priority"] = json!(actor);
        let p = u8::from(case != "payment");
        let bad = judge(
            &state,
            json!([{"actor":actor,"action":{"type":"face","instruction":{"kind":"turnUp","route":"printed","object":10,"payment":[p,0,0,0,0,0]}}}]),
            "illegal",
        );
        assert_eq!(bad["state"], state);
        assert_eq!(bad["events"], json!([]));
    }
}

#[test]
fn dread_private_selection_and_prevented_entry_account_for_all_cards() {
    let state = game(vec![card(1, "land", 0), card(2, "instant", 2)]);
    let order = json!({"kind":"manifestDread","subject":"controller"});
    let missing = judge(
        &state,
        json!([apply(order.clone(), json!([]))]),
        "choiceRequired",
    );
    assert_eq!(missing["events"], json!([]));
    assert_eq!(missing["state"]["nextId"], 10);
    let picked = judge(&state, json!([apply(order.clone(), json!([1]))]), "applied");
    assert_eq!(obj(&picked, 42)["zone"], "battlefield");
    assert_eq!(obj(&picked, 41)["zone"], "graveyard");
    let mut blocked = state;
    blocked["players"][0]["cantEnterFaceDown"] = json!(true);
    let no_entry = judge(&blocked, json!([apply(order, json!([0, 1]))]), "applied");
    assert_eq!(obj(&no_entry, 41)["zone"], "graveyard");
    assert_eq!(obj(&no_entry, 42)["zone"], "graveyard");
    let mut exiled = blocked;
    exiled["objects"][0]["zone"] = json!("exile");
    let no_move = judge(
        &exiled,
        json!([apply(
            json!({"kind":"cloak","subject":"controller","cards":{"card":{"object":1}}}),
            json!([])
        )]),
        "applied",
    );
    assert_eq!(obj(&no_move, 41)["id"], 1);
    assert_eq!(obj(&no_move, 41)["status"]["faceDown"], false);
}

#[test]
fn discover_real_cast_in_resolution_keeps_additional_costs_and_random_bottom_order() {
    let mut hit = card(3, "sorcery", 2);
    hit["front"]["spell"] = json!({"cost":{"generic":2},"mandatory":[{"generic":1}],"effects":[{"type":"change","subject":"controller","kind":"gainLife","amount":3}]});
    let mut state = game(vec![
        card(1, "land", 0),
        card(2, "artifact", 5),
        hit,
        card(4, "land", 0),
    ]);
    state["active"] = json!(1);
    state["step"] = json!("upkeep");
    let effect = json!({"type":"hidden22","instruction":{"kind":"discover","subject":"controller","limit":2,"permutation":[1,0],"proposal":{"payment":[1,0,0,0,0,0]}}});
    state["stack"] =
        json!([{"source":0,"controller":0,"spell":false,"targets":[],"effects":[effect]}]);
    let pass = |actor: u8, choices: Value| json!({"actor":actor,"choices":choices,"action":{"type":"pass"}});
    let cast = judge(
        &state,
        json!([pass(0, json!([])), pass(1, json!([1]))]),
        "applied",
    );
    assert_eq!(cast["state"]["stack"][0]["source"], obj(&cast, 43)["id"]);
    assert_eq!(cast["state"]["stack"][0]["controller"], 0);
    assert_eq!(cast["state"]["players"][0]["mana"][0], 1);
    let library: Vec<_> = cast["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["zone"] == "library")
        .map(|o| o["card"].as_u64().unwrap())
        .collect();
    assert_eq!(library, [44, 42, 41]);
    let resolved = judge(
        &cast["state"],
        json!([pass(1, json!([])), pass(0, json!([]))]),
        "applied",
    );
    assert_eq!(obj(&resolved, 43)["zone"], "graveyard");
    assert_eq!(resolved["state"]["players"][0]["life"], 23);
    let hand = judge(
        &state,
        json!([pass(0, json!([])), pass(1, json!([0]))]),
        "applied",
    );
    assert_eq!(obj(&hand, 43)["zone"], "hand");
    assert_eq!(hand["state"]["players"][0]["mana"][0], 2);
}

#[test]
fn discover_invalid_random_witness_and_prohibited_cast_rollback_exiles() {
    let mut state = game(vec![
        card(1, "land", 0),
        card(2, "land", 0),
        card(3, "sorcery", 2),
    ]);
    for (order, pick) in [(json!([0, 0]), 0), (json!([1, 0]), 1)] {
        state["players"][0]["cantCast"] = json!(pick == 1);
        let reply = judge(
            &state,
            json!([apply(
                json!({"kind":"discover","limit":2,"subject":"controller","permutation":order}),
                json!([pick])
            )]),
            "illegal",
        );
        assert_eq!(reply["state"]["nextId"], 10);
        assert_eq!(reply["events"], json!([]));
        assert!(reply["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .all(|o| o["zone"] == "library"));
    }
}

#[test]
fn empty_discover_and_dread_each_enqueue_a_completion_trigger() {
    for (kind, signal) in [
        ("discover", "discovered"),
        ("manifestDread", "manifestedDread"),
    ] {
        let mut watcher = card(1, "artifact", 0);
        watcher["zone"] = json!("battlefield");
        watcher["controller"] = json!(0);
        watcher["front"]["triggers"] =
            json!([{"event":signal,"effects":[{"type":"win","subject":"controller"}]}]);
        let mut order = json!({"kind":kind,"subject":"controller"});
        if kind == "discover" {
            order["limit"] = json!(1);
        }
        let reply = judge(
            &game(vec![watcher]),
            json!([apply(order, json!([]))]),
            "applied",
        );
        assert_eq!(reply["state"]["stack"].as_array().unwrap().len(), 1);
        assert_eq!(reply["state"]["stack"][0]["source"], 1);
    }
}

#[test]
fn cloak_ward_counters_only_bound_spell_or_ability_unless_opponent_pays() {
    for spell in [true, false] {
        let mut source = card(2, if spell { "instant" } else { "artifact" }, 0);
        source["owner"] = json!(1);
        let ability = json!({"cost":{},"minTargets":1,"maxTargets":1,"targetKind":"creature","effects":[{"type":"tap","subject":{"target":0}}]});
        source["zone"] = json!(if spell { "hand" } else { "battlefield" });
        if spell {
            source["front"]["spell"] = ability;
        } else {
            source["controller"] = json!(1);
            source["front"]["abilities"] = json!([ability]);
        }
        let mut state = game(vec![card(1, "land", 0), source]);
        state["players"][1]["mana"] = json!([0, 0, 0, 0, 0, 2]);
        let down = judge(
            &state,
            json!([apply(
                json!({"kind":"cloak","subject":"controller","cards":{"top":1}}),
                json!([])
            )]),
            "applied",
        );
        state = down["state"].clone();
        state["priority"] = json!(1);
        let proposal = json!({"targets":[{"object":10}]});
        let action = if spell {
            json!({"type":"cast","card":2,"proposal":proposal})
        } else {
            json!({"type":"activate","source":2,"ability":0,"proposal":proposal})
        };
        let ward = judge(&state, json!([{"actor":1,"action":action}]), "applied");
        assert_eq!(ward["state"]["stack"].as_array().unwrap().len(), 2);
        assert_eq!(ward["state"]["stack"][0]["source"], 10);
        let pass = |actor: u8, choices: Value| json!({"actor":actor,"choices":choices,"action":{"type":"pass"}});
        for (answer, left) in [(0, 0), (1, 1)] {
            let resolved = judge(
                &ward["state"],
                json!([pass(1, json!([])), pass(0, json!([answer]))]),
                "applied",
            );
            assert_eq!(resolved["state"]["stack"].as_array().unwrap().len(), left);
            assert_eq!(
                resolved["state"]["players"][1]["mana"][5],
                if answer == 0 { 2 } else { 0 }
            );
            if spell && answer == 0 {
                assert_eq!(obj(&resolved, 42)["zone"], "graveyard");
            }
            if !spell {
                assert_eq!(obj(&resolved, 42)["zone"], "battlefield");
            }
        }
    }
}

#[test]
fn conceal_opponents_exiled_card_uses_entry_controller_not_owner_for_inspection() {
    let mut c = card(1, "instant", 2);
    c["zone"] = json!("exile");
    c["owner"] = json!(1);
    let down = judge(
        &game(vec![c]),
        json!([apply(
            json!({"kind":"manifest","subject":"controller","cards":{"card":{"object":1}}}),
            json!([])
        )]),
        "applied",
    );
    assert_eq!(obj(&down, 41)["owner"], 1);
    assert_eq!(obj(&down, 41)["controller"], 0);
    for viewer in [0, 1] {
        let view = run(
            json!({"version":8,"operation":"view","state":down["state"],"viewer":viewer}),
            "applied",
        );
        assert_eq!(view.to_string().contains("Secret1"), viewer == 0);
    }
    let left = judge(
        &down["state"],
        json!([{"actor":0,"action":{"type":"move","object":10,"player":0,"zone":"hand"}}]),
        "applied",
    );
    assert!(left["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "revealed"));
    assert_eq!(obj(&left, 41)["zone"], "hand");
    assert_eq!(obj(&left, 41)["status"]["faceDown"], false);
}

#[test]
fn discover_back_face_checks_resulting_spell_and_preserves_orientation_only_on_entry() {
    for mv in [2, 4] {
        let mut c = card(1, "instant", 1);
        c["modal"] = json!(true);
        c["back"] =
            json!({"name":"Reverse","types":["creature"],"power":4,"toughness":4,"manaValue":mv});
        let state = game(vec![c]);
        let order = apply(
            json!({"kind":"discover","limit":2,"subject":"controller","proposal":{"backFace":true}}),
            json!([1]),
        );
        let proposal = judge(
            &state,
            json!([order]),
            if mv == 2 { "applied" } else { "illegal" },
        );
        if mv == 4 {
            assert_eq!(proposal["reason"], "resultingSpellValue");
            assert_eq!(obj(&proposal, 41)["zone"], "library");
            assert_eq!(proposal["events"], json!([]));
        } else {
            assert_eq!(
                proposal["state"]["stack"][0]["lastKnown"]["name"],
                "Reverse"
            );
            let after = judge(
                &proposal["state"],
                json!([{"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]),
                "applied",
            );
            assert_eq!(obj(&after, 41)["zone"], "battlefield");
            assert_eq!(after["evaluated"][0]["front"]["name"], "Reverse");
        }
    }
}
