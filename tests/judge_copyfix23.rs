#[path = "cast23/fixture.rs"]
mod fixture;
mod ruling;
use fixture::*;
use serde_json::{json, Value};

fn runner(origin: Value) -> Value {
    json!({"id":1,"card":1,"owner":0,"zone":"hand","front":{
        "name":"Runner","types":["creature"],"power":2,"toughness":3,
        "cast23":[{"replicate":{"life":1}}],"spell":{"cost":{"generic":4}},
        "origin23":origin}})
}

fn counter_original() -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"counter","subject":{"object":20}}]}})
}

fn front_copy() -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[{"type":"identity22",
        "instruction":{"kind":"copyFrontSpell","subject":{"object":20}}}]}})
}

#[test]
fn replicated_evoke_sacrifices_only_the_copy_before_original_resolves() {
    let card = runner(json!({"kind":"evoke","cost":{"life":2}}));
    let paid = cast(1, json!({"origin23":"cast","cast23":[0]}));
    let next = |actor| pass(actor, json!([]));

    let s = run(
        &board(vec![card]),
        json!([paid, next(0), next(1), next(0), next(1)]),
    );

    assert_eq!(s["players"][0]["life"], 17);
    assert_eq!(s["cast23"]["casts"], 1);
    assert_eq!(s["stack"].as_array().unwrap().len(), 2);
    assert_eq!(s["stack"][0]["source"], 22);
    let done = resolve(&s, json!([]));
    assert_eq!(done["objects"].as_array().unwrap().len(), 1);
    assert_eq!(by_card(&done, 1)["zone"], "stack");
}

#[test]
fn front_copy_squad_uses_the_paid_count_without_recursive_triggers() {
    let mut card = runner(Value::Null);
    card["front"]["cast23"] = json!([]);
    card["front"]["spell"] = json!({"cost":{},"price23":[{"kind":"squad","cost":{"life":1}}]});
    card["back"] = json!({"types":["creature"],"toughness":4});
    let paid = cast(1, json!({"price23":{"take":[{"index":0,"times":2}]}}));
    let stack = run(&board(vec![card]), json!([paid, front_copy()]));

    let entered = resolve(&stack, json!([]));

    assert_eq!(entered["stack"].as_array().unwrap().len(), 2);
    assert_eq!(entered["stack"][0]["source"], 22);
    assert_eq!(by_card(&entered, 21)["back"]["toughness"], 4);
    let done = resolve(&entered, json!([]));
    assert_eq!(done["players"][0]["life"], 18);
    assert_eq!(done["cast23"]["casts"], 1);
    assert_eq!(done["stack"].as_array().unwrap().len(), 1);
    assert_eq!(done["stack"][0]["source"], 20);
    assert_eq!(done["objects"].as_array().unwrap().len(), 4);
    for id in [23, 24] {
        assert_eq!(by_card(&done, id)["back"]["toughness"], 4);
    }
}

#[test]
fn front_copy_keeps_paid_dash_but_departed_squad_makes_fresh_double_faced_tokens() {
    let mut card = runner(json!({"kind":"dash","cost":{"life":2}}));
    card["front"]["cast23"] = json!([]);
    card["front"]["spell"]["price23"] = json!([
        {"kind":"squad","cost":{"life":5}},{"kind":"squad","cost":{"life":1}}]);
    card["back"] = json!({"types":["creature"],"toughness":6});
    let paid = cast(
        1,
        json!({"origin23":"cast","price23":{"take":[{"index":1}]}}),
    );
    let stack = run(&board(vec![card]), json!([paid, front_copy()]));
    let entered = resolve(&stack, json!([]));
    assert_eq!(by_card(&entered, 21)["status"]["origin23"], "dash");
    let destroy = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"destroy","subject":{"object":22}}]}});
    let pending = run(&entered, json!([destroy]));

    let done = resolve(&pending, json!([]));

    let token = by_card(&done, 24);
    assert_eq!(token["back"]["toughness"], 6);
    assert!(token["status"]["origin23"].is_null());
    assert!(token["status"]["price23"].is_null());
    assert_eq!(done["stack"].as_array().unwrap().len(), 1);
    assert_eq!(done["players"][0]["life"], 17);
}

#[test]
fn departed_original_still_gives_replicas_the_paid_end_step_exit() {
    for (kind, destination) in [("dash", "hand"), ("blitz", "graveyard"), ("warp", "exile")] {
        let card = runner(json!({"kind":kind,"cost":{"life":2}}));
        let mut initial = board(vec![card]);
        initial["step"] = json!("postcombatMain");
        let paid = cast(1, json!({"origin23":"cast","cast23":[0]}));
        let pending = run(&initial, json!([paid, counter_original()]));
        let copied = resolve(&pending, json!([]));

        let out = request(&copied, json!([pass(0, json!([])), pass(1, json!([]))]));

        assert_eq!(out["status"], "applied", "{out}");
        let token = &out["evaluated"][0];
        assert_eq!(token["status"]["origin23"], kind);
        assert_eq!(
            token["front"]["keywords"]
                .as_array()
                .unwrap()
                .contains(&json!("haste")),
            kind != "warp"
        );
        let end = resolve(&out["state"], json!([]));
        let exit = request(&end, json!([pass(0, json!([])), pass(1, json!([]))]));
        assert_eq!(exit["status"], "applied", "{exit}");
        assert!(exit["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["event"] == "moved"
                && e["details"]["oldId"] == token["id"]
                && e["details"]["to"] == destination));
        assert_eq!(exit["evaluated"], json!([]));
    }
}

#[test]
fn demonstrate_keeps_prototype_and_offspring_but_changes_owner_not_caster() {
    let mut card = runner(json!({"kind":"prototype","power":4,"toughness":5,"cost":{}}));
    card["front"]["cast23"] = json!(["demonstrate",{"offspring":{"life":2}}]);
    let paid = cast(1, json!({"origin23":"cast","cast23":[1]}));
    let pending = run(&board(vec![card]), json!([paid, counter_original()]));
    let copied = resolve(&pending, json!([1]));

    let out = request(&copied, json!([pass(0, json!([])), pass(1, json!([]))]));

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["evaluated"][0]["front"]["power"], 4);
    assert_eq!(out["evaluated"][0]["owner"], 1);
    assert_eq!(out["state"]["stack"][0]["controller"], 1);
    let child = resolve(&out["state"], json!([]));
    assert_eq!(child["objects"][0]["front"]["power"], 1);
    assert_eq!(child["objects"][0]["owner"], 1);
    assert_eq!(child["stack"].as_array().unwrap().len(), 1);
    assert_eq!(child["players"][0]["life"], 18);
    assert_eq!(child["players"][1]["life"], 20);
    assert!(child["players"][1]["price23"]["cast"].is_null());
    assert_eq!(child["cast23"]["casts"], 1);
}

#[test]
fn replicated_bestow_enters_attached_to_the_chosen_creature() {
    let mut card = runner(Value::Null);
    card["front"]["types"] = json!(["creature", "enchantment"]);
    card["front"]["links23"] = json!([{"kind":"bestow","cost":{}}]);
    let paid = cast(
        1,
        json!({"bestow":true,"targets":[{"object":2}],"cast23":[0]}),
    );
    let s = run(&board(vec![card, creature(2, json!([]))]), json!([paid]));

    let entered = resolve(&resolve(&s, json!([])), json!([]));

    assert_eq!(by_card(&entered, 21)["status"]["attachedTo"], 2);
}

#[test]
fn ordinary_cast_does_not_infer_evoke_and_missing_history_stops_atomically() {
    let mut card = runner(json!({"kind":"evoke","cost":{"life":2}}));
    card["front"]["spell"]["cost"] = json!({});
    let command = cast(1, json!({"cast23":[0]}));
    let pending = run(&board(vec![card]), json!([command, counter_original()]));

    let entered = resolve(&resolve(&pending, json!([])), json!([]));

    assert_eq!(entered["stack"], json!([]));
    assert_eq!(entered["players"][0]["life"], 19);
    assert_eq!(by_card(&entered, 22)["zone"], "battlefield");
    let mut legacy = pending;
    legacy["stack"][0]["cast23"]["paid"][0]
        .as_object_mut()
        .unwrap()
        .remove("permanentChoices");
    let paused = run(&legacy, json!([pass(0, json!([]))]));
    let rejected = request(&paused, json!([pass(1, json!([]))]));
    assert_eq!(rejected["reason"], "missingPermanentChoices");
    assert_eq!(rejected["state"], paused);
    assert_eq!(rejected["events"], json!([]));
}

#[test]
fn replicated_sneak_remembers_the_returned_attackers_defender_after_counter() {
    let mut card = runner(Value::Null);
    card["front"]["battle23"] = json!([{"sneak":{}}]);
    let mut initial = board(vec![card, creature(2, json!([]))]);
    initial["step"] = json!("declareBlockers");
    initial["combat"] = json!({"declared":true,"attacks":[{"attacker":2,"defender":{"player":1}}]});
    let paid = cast(1, json!({"battle23":2,"cast23":[0]}));
    let pending = run(&initial, json!([paid, counter_original()]));

    let entered = resolve(&resolve(&pending, json!([])), json!([]));

    assert_eq!(
        entered["combat"]["attacks"],
        json!([{"attacker":24,"defender":{"player":1}}])
    );
    assert_eq!(by_card(&entered, 23)["status"]["tapped"], true);
}

#[test]
fn storm_copy_uses_buyback_but_does_not_rebound_or_leave_a_card() {
    let mut initial = start(json!([]));
    let mut card = spell(2, json!(["storm"]));
    card["front"]["origin23"] = json!({"kind":"rebound"});
    card["front"]["spell"]["price23"] = json!([{"kind":"buyback","cost":{"life":1}}]);
    initial["objects"].as_array_mut().unwrap().push(card);
    let paid = cast(2, json!({"price23":{"take":[{"index":0}]}}));
    let copied = resolve(&run(&initial, json!([paid])), json!([]));

    let out = request(&copied, json!([pass(0, json!([])), pass(1, json!([]))]));

    assert_eq!(out["status"], "applied", "{out}");
    assert!(out["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "moved"
            && e["details"]["oldId"] == 22
            && e["details"]["to"] == "hand"));
    assert_eq!(out["state"]["objects"].as_array().unwrap().len(), 2);
    assert_eq!(out["state"]["players"][0]["life"], 21);
}
