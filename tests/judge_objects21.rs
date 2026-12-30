mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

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
    let failure = matches!(status, "illegal" | "invalidState" | "invalidRequest");
    assert_eq!(output.status.code(), Some(i32::from(failure)));
    reply
}

fn judge(state: &Value, actions: Value, status: &str) -> Value {
    run(
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
        status,
    )
}

fn face(state: &Value, id: u64) -> Value {
    run(
        json!({"version":8,"operation":"characteristics","state":state,"object":id}),
        "applied",
    )["face"]
        .clone()
}

fn object(state: &Value, id: u64) -> &Value {
    state["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap()
}

fn command(action: Value) -> Value {
    json!({"actor":0,"action":action})
}

fn apply(effect: Value) -> Value {
    command(json!({"type":"apply","effects":[effect]}))
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn choose(mut action: Value, choice: usize) -> Value {
    action["choices"] = json!([choice]);
    action
}

fn split() -> Value {
    json!({"players":[{"life":20,"mana":[3,0,0,0,0,0]},{"life":20}],
        "active":0,"priority":0,"turn":1,"nextId":10,
        "objects":[{"id":1,"card":17,"owner":0,"zone":"hand",
            "front":{"name":"First","types":["sorcery"],"colors":[1],"manaValue":2,
                "spell":{"cost":{"generic":2},"effects":[
                    {"type":"change","kind":"gainLife","subject":"controller","amount":2}]}},
            "split":{"name":"Second","types":["instant"],"colors":[3],"manaValue":1,
                "spell":{"cost":{"generic":1},"effects":[
                    {"type":"change","kind":"gainLife","subject":"controller","amount":1}]}}}]})
}

fn half(side: &str, paid: u8) -> Value {
    command(json!({"type":"cast","card":1,"proposal":{"half":side,"payment":[paid,0,0,0,0,0]}}))
}

#[test]
fn split_cast_uses_only_selected_half_then_restores_both() {
    for (side, amount, name, color) in [("left", 2, "First", 1), ("right", 1, "Second", 3)] {
        let cast = judge(&split(), json!([half(side, amount)]), "applied");
        let spell = face(&cast["state"], 10);
        assert_eq!(spell["name"], name);
        assert_eq!(spell["colors"], json!([color]));
        assert_eq!(spell["manaValue"], amount);
        assert!(spell.get("halves").is_none());
        assert_eq!(cast["state"]["stack"][0]["lastKnown"], spell);
        let view = run(
            json!({"version":8,"operation":"view","state":cast["state"],"viewer":1}),
            "applied",
        );
        assert!(!view
            .to_string()
            .contains(if side == "left" { "Second" } else { "First" }));

        let result = judge(&cast["state"], json!([pass(0), pass(1)]), "applied");

        assert_eq!(result["state"]["players"][0]["life"], 20 + amount);
        let card = object(&result["state"], 11);
        assert_eq!(card["zone"], "graveyard");
        assert_eq!(card["card"], 17);
        assert!(card["status"].get("half").is_none());
        let combined = face(&result["state"], 11);
        assert_eq!(combined["names"], json!(["First", "Second"]));
        assert_eq!(combined["colors"], json!([1, 3]));
        assert_eq!(combined["types"], json!(["sorcery", "instant"]));
        assert_eq!(combined["manaValue"], 3);
        assert_eq!(combined["halves"][1]["spell"]["cost"]["generic"], 1);
    }
}

#[test]
fn split_proposal_checks_timing_and_rolls_back_bad_payment() {
    let mut state = split();
    state["step"] = json!("beginningCombat");
    let checkpoint = judge(&state, json!([]), "applied");
    for (action, reason) in [
        (half("left", 2), "timing"),
        (half("right", 2), "manaPayment"),
        (
            command(json!({"type":"cast","card":1,"proposal":{}})),
            "chooseHalf",
        ),
    ] {
        let rejected = judge(&state, json!([action]), "illegal");

        assert_eq!(rejected["reason"], reason);
        assert_eq!(rejected["state"], checkpoint["state"]);
        assert_eq!(rejected["events"], json!([]));
    }
    let result = judge(
        &state,
        json!([
            half("right", 1),
            apply(json!({
        "type":"move","subject":{"object":10},"zone":"hand"}))
        ]),
        "applied",
    );
    assert_eq!(face(&result["state"], 11)["manaValue"], 3);
    assert_eq!(result["state"]["stack"], json!([]));
}

#[test]
fn split_draw_discard_preserves_one_physical_card_and_combined_types() {
    let mut state = split();
    state["objects"][0]["zone"] = json!("library");
    state["objects"].as_array_mut().unwrap().push(
        json!({"id":2,"card":18,"owner":0,"zone":"exile","front":{
        "definitions":[{"kind":"stats","power":{"base":{"cardTypes":{"zone":"graveyard"}}},
            "toughness":{"base":{"cards":{"zone":"graveyard"}}}}]}}),
    );

    let result = judge(
        &state,
        json!([
            apply(json!({"type":"change","subject":"controller","kind":"draw","amount":1})),
            apply(json!({"type":"discard","subject":"controller","count":1}))
        ]),
        "applied",
    );

    assert_eq!(result["state"]["players"][0]["draws"], 1);
    assert_eq!(object(&result["state"], 11)["card"], 17);
    let stats = face(&result["state"], 2);
    assert_eq!(stats["power"], 2);
    assert_eq!(stats["toughness"], 1);
}

fn board() -> Value {
    json!({"players":[{"life":20,"mana":[3,0,0,0,0,0]},{"life":20}],
        "active":0,"priority":0,"turn":1,"nextId":10,
        "objects":[
            {"id":1,"card":41,"owner":0,"zone":"battlefield","controller":0,
                "front":{"name":"Base","types":["creature"],"power":1,"toughness":3,
                    "keywords":["flying"]},"status":{"plus":1,"tapped":true,"timestamp":4}},
            {"id":2,"card":42,"owner":0,"zone":"hand",
                "front":{"name":"Partner","types":["creature"],"power":4,"toughness":5,
                    "keywords":["haste"],"spell":{"cost":{"generic":6}},"mutate":{"generic":1}}},
            {"id":3,"card":43,"owner":0,"zone":"battlefield","controller":0,
                "front":{"types":["creature"],"power":2,"toughness":2}}]})
}

fn mutate() -> Value {
    command(json!({"type":"cast","card":2,"proposal":{
        "mutate":true,"payment":[1,0,0,0,0,0],"targets":[{"object":1}]}}))
}

fn merged(state: &Value, position: usize) -> Value {
    judge(
        state,
        json!([mutate(), pass(0), choose(pass(1), position)]),
        "applied",
    )
}

fn triggered(result: &Value) -> Vec<Value> {
    result["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "triggered")
        .map(|e| e["details"]["signal"].clone())
        .collect()
}

#[test]
fn mutate_top_or_bottom_retains_host_and_copies_only_copiable_values() {
    for (position, name, power, buried) in [(0, "Partner", 4, 41), (1, "Base", 1, 42)] {
        let mut state = board();
        state["objects"][1]["front"]["triggers"] = json!([
            {"event":"mutates","itself":true,"effects":[]},
            {"event":"enters","itself":true,"effects":[]}]);
        state["layers"] = json!([{"id":5,"timestamp":7,"selector":{"object":1},
            "changes":[{"copy":{"name":"Earlier","types":["creature"],"toughness":4}},
                {"adjust":{"power":2,"toughness":2}}]}]);

        let result = merged(&state, position);

        assert_eq!(triggered(&result), vec![json!("mutates")]);
        let host = object(&result["state"], 1);
        assert_eq!(host["status"]["merged"]["under"][0]["card"], buried);
        assert_eq!(host["status"]["timestamp"], 4);
        assert_eq!(host["status"]["tapped"], true);
        assert_eq!(host["status"]["sick"], false);
        assert_eq!(face(&result["state"], 1)["power"], power + 3);
        assert_eq!(result["state"]["stack"][0]["source"], 1);
        let copy = judge(
            &result["state"],
            json!([apply(json!({
            "type":"copy","subject":{"object":3},"from":{"object":1}}))]),
            "applied",
        );
        let copied = face(&copy["state"], 3);
        assert_eq!(copied["name"], name);
        assert_eq!(copied["power"], power);
        assert_eq!(copied["keywords"].as_array().unwrap().len(), 2);
        assert_eq!(copied["triggers"].as_array().unwrap().len(), 2);
        assert!(object(&copy["state"], 3)["status"].get("merged").is_none());
    }
}

#[test]
fn mutate_rechecks_owner_human_and_retired_target() {
    for (field, value) in [
        ("owner", json!(1)),
        (
            "front",
            json!({
        "types":["creature"],"subtypes":["Human"],"toughness":2}),
        ),
    ] {
        let mut state = board();
        state["objects"][0][field] = value;
        let result = judge(&state, json!([mutate()]), "illegal");
        assert_eq!(result["reason"], "mutateTarget");
        assert_eq!(result["state"]["nextId"], 10);
        assert_eq!(result["events"], json!([]));
    }
    let mut state = board();
    state["objects"][1]["front"]["triggers"] =
        json!([{"event":"enters","itself":true,"effects":[]}]);

    let result = judge(
        &state,
        json!([
            mutate(),
            apply(json!({"type":"blink","subject":{"object":1}})),
            pass(0),
            pass(1)
        ]),
        "applied",
    );

    assert_eq!(object(&result["state"], 12)["card"], 41);
    assert_eq!(object(&result["state"], 13)["card"], 42);
    assert_eq!(triggered(&result), vec![json!("enters")]);
}

#[test]
fn merged_blink_returns_separately_and_does_not_reuse_object_ids() {
    let mut state = board();
    state["objects"][0]["front"]["triggers"] =
        json!([{"event":"leaves","itself":true,"effects":[]}]);
    let pile = merged(&state, 0);
    let blink = apply(json!({"type":"blink","subject":{"object":1}}));
    let pending = judge(&pile["state"], json!([blink]), "choiceRequired");
    assert_eq!(pending["state"], pile["state"]);
    assert_eq!(pending["rule"], "731.3b");

    let result = judge(&pile["state"], json!([choose(blink, 1)]), "applied");

    assert_eq!(triggered(&result), vec![json!("leaves")]);
    for (id, card) in [(13, 42), (14, 41)] {
        let o = object(&result["state"], id);
        assert_eq!(o["card"], card);
        assert_eq!(o["zone"], "battlefield");
        assert_eq!(o["status"]["plus"], 0);
        assert_eq!(o["status"]["sick"], true);
        assert!(o["status"].get("merged").is_none());
    }
    assert_eq!(result["state"]["stack"][0]["lastKnown"]["name"], "Partner");
    assert_eq!(result["state"]["stack"][0]["source"], 1);
}

#[test]
fn merged_sba_dies_once_and_returns_only_still_current_successors() {
    let mut state = board();
    state["objects"][0]["front"]["triggers"] = json!([{"event":"dies","itself":true,
        "effects":[{"type":"move","subject":"related","zone":"battlefield"}]}]);
    let pile = merged(&state, 1);
    let lethal = apply(json!({"type":"change","subject":{"object":1},"kind":"damage","amount":9}));
    let dead = judge(&pile["state"], json!([choose(lethal, 1)]), "applied");
    assert_eq!(triggered(&dead), vec![json!("dies")]);
    assert_eq!(dead["state"]["stack"][0]["relatedComponents"], json!([12]));
    assert_eq!(dead["state"]["objects"][0]["card"], 42);

    let result = judge(
        &dead["state"],
        json!([
            command(json!({"type":"move","object":11,"zone":"hand","player":0})),
            pass(0),
            pass(1)
        ]),
        "applied",
    );

    assert_eq!(object(&result["state"], 13)["zone"], "hand");
    assert_eq!(object(&result["state"], 14)["card"], 42);
    assert_eq!(object(&result["state"], 14)["zone"], "battlefield");
}

#[test]
fn token_component_tracks_top_and_ceases_after_departure() {
    for position in [0, 1] {
        let mut state = board();
        state["objects"][0]["token"] = json!(true);
        let pile = merged(&state, position);
        assert_eq!(object(&pile["state"], 1)["token"], position == 1);

        let result = judge(
            &pile["state"],
            json!([command(json!({
            "type":"move","object":1,"player":0,"zone":"hand"}))]),
            "applied",
        );

        assert_eq!(result["state"]["objects"].as_array().unwrap().len(), 2);
        assert_eq!(result["state"]["objects"][0]["zone"], "hand");
        assert_eq!(result["state"]["objects"][0]["card"], 42);
    }
}

#[test]
fn unsupported_or_invalid_layouts_leave_no_speculative_merge() {
    let mut state = board();
    state["objects"][0]["status"]["faceDown"] = json!(true);
    let checkpoint = judge(&state, json!([mutate(), pass(0)]), "applied");
    let blocked = judge(&checkpoint["state"], json!([pass(1)]), "unsupported");
    assert_eq!(blocked["state"], checkpoint["state"]);
    assert_eq!(blocked["events"], json!([]));
    assert_eq!(blocked["rule"], "731.2e");

    let mut pile = merged(&board(), 1);
    pile["state"]["objects"][0]["status"]["merged"]["under"][0]["card"] = json!(43);
    let duplicate = judge(&pile["state"], json!([]), "invalidState");
    assert_eq!(duplicate["reason"], "objectIdentity");

    let mut split = split();
    split["objects"][0]["status"] = json!({"half":"right"});
    assert_eq!(
        judge(&split, json!([]), "invalidState")["reason"],
        "splitHalf"
    );
}

#[test]
fn repeated_mutation_orders_all_pieces_privately_and_rolls_back_bad_choice() {
    let mut state = board();
    let mut next = state["objects"][1].clone();
    next["id"] = json!(4);
    next["card"] = json!(44);
    next["front"]["name"] = json!("Last");
    state["objects"].as_array_mut().unwrap().push(next);
    let mut again = mutate();
    again["action"]["card"] = json!(4);
    let pile = judge(
        &merged(&state, 0)["state"],
        json!([again, pass(0), choose(pass(1), 1)]),
        "applied",
    );
    let under = &object(&pile["state"], 1)["status"]["merged"]["under"];
    assert_eq!(under[0]["card"], 41);
    assert_eq!(under[1]["card"], 44);
    let mut movement = command(json!({"type":"move","object":1,"zone":"library","player":1}));
    movement["choices"] = json!([2, 2]);
    let rejected = judge(&pile["state"], json!([movement]), "illegal");
    assert_eq!(rejected["state"], pile["state"]);
    assert_eq!(rejected["events"], json!([]));
    movement["choices"] = json!([2, 1]);

    let result = judge(&pile["state"], json!([movement]), "applied");

    let library: Vec<_> = result["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["zone"] == "library")
        .map(|o| o["card"].as_u64().unwrap())
        .collect();
    assert_eq!(library, vec![44, 41, 42]);
    for viewer in [0, 1] {
        let view = run(
            json!({"version":8,"operation":"view","state":result["state"],"viewer":viewer}),
            "applied",
        );
        assert_eq!(view["view"]["players"][0]["libraryCount"], 3);
        assert!(!view.to_string().contains("Last"));
    }
}

#[test]
fn split_search_matches_either_name_and_combined_mana_value() {
    let mut state = split();
    state["objects"][0]["zone"] = json!("library");
    for filter in [
        json!({"name":"First"}),
        json!({"name":"Second"}),
        json!({"manaValueAtMost":3}),
    ] {
        let search = apply(json!({"type":"special","instruction":{"kind":"search",
            "filter":filter,"subject":"controller","permutation":[0]}}));
        let found = judge(&state, json!([choose(search, 1)]), "applied");
        assert_eq!(object(&found["state"], 10)["zone"], "hand");
    }
    let search = apply(json!({"type":"special","instruction":{"kind":"search",
        "filter":{"manaValueAtMost":2},"subject":"controller","permutation":[0]}}));
    let result = judge(&state, json!([search]), "applied");
    assert_eq!(object(&result["state"], 1)["zone"], "library");
}

#[test]
fn split_setup_preserves_the_right_half_and_checks_both_names() {
    let land = json!({"basic":true,"front":{"name":"Basic","types":["land"]}});
    let mut deck =
        json!({"cards":vec![land;60],"shuffle":(0..60).collect::<Vec<_>>(),"mulligans":[]});
    let card = &split()["objects"][0];
    deck["cards"][0] = json!({"front":card["front"],"split":card["split"]});
    let mut request = json!({"version":8,"operation":"setup","format":"constructed",
        "startingPlayer":0,"players":[deck,deck]});

    let setup = run(request.clone(), "applied");

    assert_eq!(
        face(&setup["state"], 1)["names"],
        json!(["First", "Second"])
    );
    for i in 1..5 {
        request["players"][0]["cards"][i] = json!({"front":card["split"]});
    }
    assert_eq!(run(request, "illegal")["reason"], "copies");
}

#[test]
fn mutate_under_another_controller_preserves_control_and_observes_its_trigger() {
    let mut state = board();
    state["objects"][0]["controller"] = json!(1);
    state["objects"][1]["front"]["triggers"] = json!([{"event":"mutates","itself":true,
        "effects":[{"type":"change","subject":"controller","kind":"gainLife","amount":2}]}]);
    let checkpoint = judge(&state, json!([mutate(), pass(0)]), "applied");
    let pending = judge(&checkpoint["state"], json!([pass(1)]), "choiceRequired");
    assert_eq!(pending["actor"], 0);
    assert_eq!(pending["state"], checkpoint["state"]);

    let result = judge(
        &checkpoint["state"],
        json!([choose(pass(1), 0), pass(0), pass(1)]),
        "applied",
    );

    assert_eq!(object(&result["state"], 1)["controller"], 1);
    assert_eq!(result["state"]["players"][1]["life"], 22);
}

#[test]
fn one_shot_death_listener_follows_both_halves_after_either_merge_order() {
    for top in [0, 1] {
        for grave_order in [0, 1] {
            let pile = merged(&board(), top);
            let schedule = apply(json!({"type":"schedule","instruction":{"kind":"nextDeath",
                "trigger":{"event":"dies","effects":[{"type":"move","subject":"related","zone":"exile"}]}}}));
            let damage =
                apply(json!({"type":"change","subject":{"object":1},"kind":"damage","amount":9}));
            let waiting = judge(
                &pile["state"],
                json!([schedule, choose(damage, grave_order)]),
                "applied",
            );
            assert_eq!(waiting["state"]["stack"].as_array().unwrap().len(), 1);
            assert_eq!(
                waiting["state"]["stack"][0]["relatedComponents"],
                json!([12])
            );

            let out = judge(&waiting["state"], json!([pass(0), pass(1)]), "applied");

            let mut cards: Vec<_> = out["state"]["objects"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["zone"] == "exile")
                .map(|o| o["card"].as_u64().unwrap())
                .collect();
            cards.sort_unstable();
            assert_eq!(cards, vec![41, 42]);
            assert_eq!(out["state"]["stack"], json!([]));
        }
    }
}
