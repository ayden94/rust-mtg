#[path = "cast23/fixture.rs"]
mod fixture;
mod ruling;
use fixture::*;
use serde_json::{json, Value};

fn permanent_spell(casting: Value, counters: Value) -> Value {
    let mut card = spell(1, casting);
    card["front"]["types"] = json!(["creature"]);
    card["front"]["power"] = json!(2);
    card["front"]["toughness"] = json!(2);
    card["front"]["spell"] = json!({"cost":{}});
    card["front"]["counter23"] = counters;
    card
}

#[test]
fn replicated_squad_copies_the_choice_but_the_resulting_tokens_do_not() {
    let mut card = permanent_spell(json!([{"replicate":{"life":1}}]), json!([]));
    card["front"]["spell"]["price23"] = json!([{"kind":"squad","cost":{"life":1}}]);
    let initial = board(vec![card]);
    let command = json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{
        "cast23":[0],"price23":{"take":[{"index":0,"times":2}]}}}});
    let paid = request(&initial, json!([command]));
    let pass = |actor| json!({"actor":actor,"action":{"type":"pass"}});
    let resolve_two = json!([pass(0), pass(1), pass(0), pass(1)]);

    let copied = request(&paid["state"], resolve_two.clone());

    assert_eq!(copied["status"], "applied", "{copied}");
    assert_eq!(copied["state"]["players"][0]["life"], 17);
    assert_eq!(copied["state"]["stack"].as_array().unwrap().len(), 2);
    assert_eq!(copied["state"]["stack"][0]["spell"], false);
    let original = request(&copied["state"], resolve_two);
    let done = request(&original["state"], json!([pass(0), pass(1)]));
    assert_eq!(done["status"], "applied", "{done}");
    assert_eq!(done["state"]["stack"], json!([]));
    assert_eq!(done["state"]["players"][0]["life"], 17);
    assert_eq!(done["evaluated"].as_array().unwrap().len(), 6);
}

#[test]
fn station_and_sunburst_share_charge_replacements_and_thresholds() {
    for multiplier in [1, 2] {
        let mut ship = permanent_spell(json!([]), json!([{"kind":"sunburst"}]));
        ship["front"]["types"] = json!(["artifact"]);
        ship["front"]["subtypes"] = json!(["Spacecraft"]);
        ship["front"]["abilities"] = json!([{"active23":"station","cost":{}}]);
        ship["front"]["spell"]["cost"] = json!({"generic":1});
        let crew = json!({"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"types":["creature"],"power":1,"toughness":1}});
        let mut state = board(vec![ship, crew]);
        state["players"][0]["mana"] = json!([1, 0, 0, 0, 0, 0]);
        state["nextId"] = json!(10);
        state["layers"] = json!([{"id":20,"timestamp":1,
            "selector":{"active23":{"chargeAtLeast":2 * multiplier}},"changes":[{"addType":"creature"}]}]);
        state["replacements"] =
            json!([{"id":21,"kind":"charge","rewrite":{"multiply":multiplier}}]);
        let result = request(
            &state,
            json!([
                {"actor":0,"action":{"type":"cast","card":1,"proposal":{"payment":[1,0,0,0,0,0]}}},
                {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}},
                {"actor":0,"action":{"type":"activate","source":11,"ability":0,"proposal":{"active23":{"tap":[2]}}}},
                {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}
            ]),
        );

        assert_eq!(result["status"], "applied", "{result}");
        let ship = result["evaluated"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["card"] == 1)
            .unwrap();
        assert_eq!(ship["status"]["counter23"]["charge"], 2 * multiplier);
        assert!(ship["front"]["types"]
            .as_array()
            .unwrap()
            .contains(&json!("creature")));
    }
}

#[test]
fn foretell_rejects_spell_and_activation_choices_before_payment() {
    let mut card = spell(1, json!([]));
    card["front"]["origin23"] = json!({"kind":"foretell","cost":{}});
    let mut state = board(vec![card]);
    state["players"][0]["mana"] = json!([2, 0, 0, 0, 0, 0]);
    let prepare = |mut p: Value| {
        p["payment"] = json!([2, 0, 0, 0, 0, 0]);
        request(
            &state,
            json!([{"actor":0,"action":{"type":"origin23","card":1,"proposal":p}}]),
        )
    };
    for bad in [
        json!({"cast23":[999]}),
        json!({"battle23":1}),
        json!({"active23":{"tap":[1]}}),
        json!({"bestow":true}),
        json!({"teamwork":[1]}),
        json!({"price23":{}}),
    ] {
        let rejected = prepare(bad);
        assert_eq!(rejected["reason"], "unexpectedCastChoices", "{rejected}");
        assert_eq!(rejected["committed"], 0);
        assert_eq!(rejected["events"], json!([]));
        assert_eq!(rejected["state"]["players"][0]["mana"][0], 2);
        assert_eq!(rejected["state"]["objects"][0]["zone"], "hand");
    }
    let done = prepare(json!({}));
    assert_eq!(done["status"], "applied");
    assert_eq!(done["state"]["players"][0]["mana"][0], 0);
    assert_eq!(done["state"]["objects"][0]["zone"], "exile");
}

#[test]
fn offspring_makes_fresh_riot_and_fabricate_choices() {
    let mut card = permanent_spell(
        json!([{"offspring":{"life":1}}]),
        json!([{"kind":"ravenous"},{"kind":"riot"},{"kind":"fabricate","n":2}]),
    );
    card["front"]["spell"]["variable"] = json!(true);
    let mut s = board(vec![card]);
    s["players"][0]["mana"] = json!([1, 0, 0, 0, 0, 0]);
    let paid = run(
        &s,
        json!([cast(1, json!({"cast23":[0],"x":1,"payment":[1,0,0,0,0,0]}))]),
    );
    let entered = resolve(&paid, json!([1, 0]));
    let fabricated = resolve(&entered, json!([1]));
    let child = resolve(&fabricated, json!([0]));
    let result = request(&child, json!([pass(0, json!([])), pass(1, json!([0]))]));

    assert_eq!(result["status"], "applied");
    assert_eq!(by_card(&result["state"], 1)["status"]["plus"], 4);
    let field = result["evaluated"].as_array().unwrap();
    let copy = field
        .iter()
        .find(|o| o["token"] == true && o["front"]["name"] == "Spell1")
        .unwrap();
    assert_eq!(copy["front"]["power"], 1);
    assert_eq!(copy["front"]["keywords"], json!(["haste"]));
    assert_eq!(
        field
            .iter()
            .filter(|o| o["front"]["name"] == "Servo Token")
            .count(),
        2
    );
    assert_eq!(result["state"]["stack"], json!([]));
}

#[test]
fn replicate_copies_ravenous_x_but_neither_sunburst_spending_nor_increment() {
    let mut card = permanent_spell(
        json!([{"replicate":{"generic":1}}]),
        json!([{"kind":"ravenous"},{"kind":"sunburst"}]),
    );
    card["front"]["spell"]["variable"] = json!(true);
    let mut watcher = creature(2, json!([]));
    watcher["front"]["counter23"] = json!([{"kind":"increment"}]);
    let mut s = board(vec![card, watcher]);
    s["players"][0]["mana"] = json!([5, 0, 0, 0, 0, 0]);
    let mut action = cast(1, json!({"x":4,"cast23":[0],"payment":[5,0,0,0,0,0]}));
    action["choices"] = json!([0]);
    let mut s = run(&s, json!([action]));
    for _ in 0..4 {
        s = resolve(&s, json!([]));
    }

    assert_eq!(s["stack"], json!([]));
    assert_eq!(s["cast23"]["casts"], 1);
    assert_eq!(by_card(&s, 2)["status"]["plus"], 1);
    assert_eq!(by_card(&s, 1)["status"]["plus"], 5);
    let copy = s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["token"] == true)
        .unwrap();
    assert_eq!(copy["status"]["plus"], 4);
}

#[test]
fn prowess_in_response_invalidates_evolve_at_resolution() {
    let mut watcher = creature(2, json!(["prowess"]));
    watcher["front"]["counter23"] = json!([{"kind":"evolve"}]);
    let mut entrant = permanent_spell(json!([]), json!([]));
    entrant["front"]["power"] = json!(3);
    let s = run(
        &board(vec![entrant, watcher, spell(3, json!([]))]),
        json!([cast(1, json!({}))]),
    );
    let pending = resolve(&s, json!([]));
    assert!(!pending["stack"][0]["counter23"]["evolve"].is_null());
    let mut s = run(&pending, json!([cast(3, json!({}))]));
    for _ in 0..3 {
        s = resolve(&s, json!([]));
    }
    assert_eq!(s["stack"], json!([]));
    assert_eq!(by_card(&s, 2)["status"]["plus"], 0);
    assert_eq!(s["layers"][0]["untilEnd"], true);
}

#[test]
fn simultaneous_deaths_feed_gravestorm_and_undying_once_each() {
    let mut a = creature(2, json!([]));
    a["status"] = json!({"damage":2});
    a["front"]["counter23"] = json!([{"kind":"undying"}]);
    let mut b = creature(3, json!([]));
    b["status"] = json!({"damage":2});
    let mut action = cast(1, json!({}));
    action["choices"] = json!([0]);
    let pending = run(
        &board(vec![spell(1, json!(["gravestorm"])), a, b]),
        json!([action]),
    );
    let copies = resolve(&pending, json!([]));
    assert_eq!(copies["stack"].as_array().unwrap().len(), 4);
    let mut s = copies;
    for _ in 0..4 {
        s = resolve(&s, json!([]));
    }
    assert_eq!(by_card(&s, 2)["status"]["plus"], 1);
    assert_eq!(by_card(&s, 3)["zone"], "graveyard");
    assert_eq!(s["cast23"]["graves"], 2);
    assert_eq!(s["players"][0]["life"], 26);
}

#[test]
fn admission_rejects_conflicting_payloads_in_stack_and_waiting() {
    let s = start(json!(["storm"]));
    for queue in ["stack", "waiting"] {
        let mut altered = s.clone();
        let mut frame = altered["stack"].as_array_mut().unwrap().remove(0);
        frame["counter23"] = json!("undying");
        if queue == "waiting" {
            altered[queue] = json!([frame]);
        } else {
            altered[queue].as_array_mut().unwrap().insert(0, frame);
        }
        let result = request(&altered, json!([]));
        assert_eq!(result["status"], "invalidState");
        assert_eq!(result["reason"], "keywordTriggerFrame");
    }
    let mut nested = s;
    let mut mixed = nested.clone();
    mixed["stack"][0]["battle23"] = json!("training");
    let invalid = request(&mixed, json!([]));
    assert_eq!(invalid["status"], "invalidState");
    assert_eq!(invalid["reason"], "keywordTriggerFrame");
    let saved = &mut mixed["stack"][0]["cast23"]["storm"][0]["frame"];
    saved["battle23"] = json!("training");
    mixed["stack"][0]["battle23"] = Value::Null;
    assert_eq!(request(&mixed, json!([]))["status"], "invalidRequest");
    nested["stack"][0]["cast23"]["storm"][0]["frame"]["counter23"] = json!("undying");
    assert_eq!(request(&nested, json!([]))["status"], "invalidRequest");
}

#[test]
fn replicated_impending_remembers_alternative_across_checkpoint() {
    let mut card = permanent_spell(
        json!([{"replicate":{}}]),
        json!([{"kind":"impending","n":3,"alternative":0}]),
    );
    card["front"]["types"] = json!(["enchantment", "creature"]);
    card["front"]["spell"]["alternatives"] = json!([{}]);
    for (proposal, time) in [
        (json!({"cast23":[0]}), 0),
        (json!({"cast23":[0],"alternative":0}), 3),
    ] {
        let s = run(&board(vec![card.clone()]), json!([cast(1, proposal)]));
        let mut legacy = s.clone();
        legacy["stack"][0]["cast23"]["paid"][0]
            .as_object_mut()
            .unwrap()
            .remove("impending");
        let out = request(&legacy, json!([pass(0, json!([])), pass(1, json!([]))]));
        assert_eq!(out["reason"], "missingImpendingChoice");
        let entered = resolve(&resolve(&s, json!([])), json!([]));
        let copy = entered["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["token"] == true)
            .unwrap();
        assert_eq!(copy["status"]["time"].as_u64().unwrap_or(0), time);
    }
}
