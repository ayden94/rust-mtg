#[path = "cast23/fixture.rs"]
mod fixture;
#[path = "cast23/interactions.rs"]
mod interactions;
mod ruling;
use fixture::*;
use serde_json::{json, Value};

#[test]
fn storm_counts_prior_casts_not_copies() {
    for n in 0..4 {
        let mut cards = vec![spell(1, json!(["storm"]))];
        let mut actions = Vec::new();
        for id in 2..2 + n {
            cards.push(spell(id, json!([])));
            actions.push(cast(id, json!({})));
        }
        actions.push(cast(1, json!({})));
        let s = resolve(&run(&board(cards), json!(actions)), json!([]));
        assert_eq!(s["stack"].as_array().unwrap().len() as u64, 1 + n * 2);
        assert_eq!(s["cast23"]["casts"], n + 1);
    }
}
#[test]
fn epic_forbids_casting_but_copies_on_upkeep() {
    let s = run(
        &board(vec![spell(1, json!(["epic"])), spell(2, json!([]))]),
        json!([cast(1, json!({}))]),
    );
    let mut s = resolve(&s, json!([]));
    assert_eq!(
        request(&s, json!([cast(2, json!({}))]))["reason"],
        "cannotCast"
    );
    s["active"] = json!(1);
    s["step"] = json!("endStep");
    let upkeep = resolve(&s, json!([]));
    assert_eq!(upkeep["step"], "upkeep");
    let copy = resolve(&upkeep, json!([]));
    assert_eq!(copy["stack"][0]["spell"], true);
    let done = resolve(&copy, json!([]));
    assert_eq!(done["players"][0]["life"], 24);
    assert_eq!(done["cast23"]["recurring"].as_array().unwrap().len(), 1);
}
#[test]
fn replicate_binds_payments_per_instance() {
    let card = spell(
        1,
        json!([{"replicate":{"life":1}},{"replicate":{"life":3}}]),
    );
    let s = run(
        &board(vec![card]),
        json!([cast(1, json!({"cast23":[1,1]}))]),
    );
    assert_eq!(s["players"][0]["life"], 14);
    let copies = resolve(&s, json!([]));
    assert_eq!(copies["stack"].as_array().unwrap().len(), 3);
}
#[test]
fn ripple_casts_matching_reveal_and_bottoms_others() {
    let mut hit = spell(2, json!([]));
    hit["front"]["name"] = json!("Spell1");
    hit["zone"] = json!("library");
    let mut miss = spell(3, json!([]));
    miss["zone"] = json!("library");
    let s = run(
        &board(vec![spell(1, json!([{"ripple":2}])), miss, hit]),
        json!([cast(1, json!({}))]),
    );
    let s = resolve(&s, json!([1, 1]));
    assert_eq!(by_card(&s, 2)["zone"], "stack");
    assert_eq!(s["objects"].as_array().unwrap().last().unwrap()["card"], 3);
}
#[test]
fn split_second_allows_mana_and_blocks_other_spells() {
    let mut land = creature(3, json!([]));
    land["front"]["manaLane"] = json!(3);
    let s = run(
        &board(vec![
            spell(1, json!(["splitSecond"])),
            spell(2, json!([])),
            land,
        ]),
        json!([cast(1,json!({})),{"actor":0,"action":{"type":"mana","source":3}}]),
    );
    assert_eq!(s["players"][0]["mana"][3], 1);
    let denied = request(&s, json!([cast(2, json!({}))]));
    assert_eq!(denied["rule"], "702.61a");
    assert_eq!(denied["state"], s);
}
#[test]
fn gravestorm_counts_sba_and_later_departure() {
    let mut dead = creature(2, json!([]));
    dead["front"]["toughness"] = json!(0);
    let s = run(
        &board(vec![
            spell(1, json!(["gravestorm"])),
            dead,
            creature(3, json!([])),
        ]),
        json!([cast(1,json!({})),{"actor":0,"action":{"type":"move","object":3,"zone":"graveyard","player":0}}]),
    );
    let s = resolve(&s, json!([]));
    assert_eq!(s["stack"].as_array().unwrap().len(), 3);
    assert_eq!(s["cast23"]["graves"], 2);
}
#[test]
fn conspire_taps_two_distinct_matching_creatures() {
    let mut card = spell(1, json!(["conspire"]));
    card["front"]["colors"] = json!([4]);
    let s = board(vec![card, creature(2, json!([])), creature(3, json!([]))]);
    let denied = request(
        &s,
        json!([cast(1, json!({"cast23":[0],"specialObjects":[2,2]}))]),
    );
    assert_eq!(denied["rule"], "702.78a");
    assert_eq!(by_card(&denied["state"], 2)["status"]["tapped"], false);
    let paid = run(
        &s,
        json!([cast(1, json!({"cast23":[0],"specialObjects":[2,3]}))]),
    );
    assert_eq!(by_card(&paid, 2)["status"]["tapped"], true);
    assert_eq!(
        resolve(&paid, json!([]))["stack"].as_array().unwrap().len(),
        2
    );
}
#[test]
fn cascade_skips_equal_value_then_casts_without_cost() {
    let mut card = spell(1, json!(["cascade"]));
    card["front"]["manaValue"] = json!(3);
    let mut miss = spell(2, json!([]));
    miss["zone"] = json!("library");
    miss["front"]["manaValue"] = json!(3);
    let mut hit = spell(3, json!([]));
    hit["zone"] = json!("library");
    hit["front"]["manaValue"] = json!(2);
    hit["front"]["spell"]["cost"] = json!({"generic":2});
    let s = run(&board(vec![card, miss, hit]), json!([cast(1, json!({}))]));
    let s = resolve(&s, json!([1]));
    assert_eq!(by_card(&s, 2)["zone"], "library");
    assert_eq!(by_card(&s, 3)["zone"], "stack");
    assert_eq!(s["cast23"]["casts"], 2);
}
#[test]
fn cipher_encodes_then_casts_after_combat_damage() {
    let s = run(
        &board(vec![spell(1, json!(["cipher"])), creature(2, json!([]))]),
        json!([cast(1, json!({}))]),
    );
    let mut s = resolve(&s, json!([1]));
    assert_eq!(by_card(&s, 1)["status"]["encodedOn"], 2);
    s["step"] = json!("combatDamage");
    s["combat"] = json!({"attacks":[{"attacker":2,"defender":{"player":1}}]});
    let s = run(
        &s,
        json!([{"actor":0,"action":{"type":"assign","hits":[{"source":2,"victim":{"player":1},"amount":2}]}}]),
    );
    let s = resolve(&s, json!([1]));
    assert_eq!(s["players"][1]["life"], 18);
    assert_eq!(s["cast23"]["casts"], 2);
    let s = resolve(&s, json!([]));
    assert_eq!(s["players"][0]["life"], 24);
    assert_eq!(s["objects"].as_array().unwrap().len(), 2);
}
#[test]
fn extort_uses_life_actually_lost() {
    for protected in [true, false] {
        let mut s = board(vec![creature(2, json!(["extort"])), spell(1, json!([]))]);
        s["players"][0]["mana"] = json!([0, 0, 1, 0, 0, 0]);
        s["players"][1]["cantLoseLife"] = json!(protected);
        let s = run(&s, json!([cast(1, json!({}))]));
        let s = resolve(&s, json!([1]));
        assert_eq!(s["players"][0]["life"], if protected { 20 } else { 21 });
        assert_eq!(s["players"][0]["mana"][2], 0);
    }
}
#[test]
fn prowess_creates_a_temporary_layer() {
    let s = run(
        &board(vec![spell(1, json!([])), creature(2, json!(["prowess"]))]),
        json!([cast(1, json!({}))]),
    );
    let out = request(&s, json!([pass(0, json!([])), pass(1, json!([]))]));
    assert_eq!(out["evaluated"][0]["front"]["toughness"], 3);
    assert_eq!(out["state"]["layers"][0]["untilEnd"], true);
}
#[test]
fn demonstrate_opponent_copy_resolves_first() {
    let s = start(json!(["demonstrate"]));
    let paused = request(&s, json!([pass(0, json!([])), pass(1, json!([]))]));
    assert_eq!(paused["status"], "choiceRequired");
    assert_eq!(paused["state"]["stack"], s["stack"]);
    let s = resolve(&s, json!([1]));
    assert_eq!(s["stack"][0]["controller"], 1);
    let s = resolve(&s, json!([]));
    assert_eq!(s["players"][1]["life"], 22);
    assert_eq!(s["players"][0]["life"], 20);
}
#[test]
fn casualty_checks_power_before_sacrifice() {
    for power in 1..=3 {
        let mut payer = creature(2, json!([]));
        payer["front"]["power"] = json!(power);
        let s = board(vec![spell(1, json!([{"casualty":2}])), payer]);
        let out = request(
            &s,
            json!([cast(1, json!({"cast23":[0],"specialObjects":[2]}))]),
        );
        if power < 2 {
            assert_eq!(out["rule"], "702.153a");
            assert_eq!(by_card(&out["state"], 2)["zone"], "battlefield");
        } else {
            assert_eq!(by_card(&out["state"], 2)["zone"], "graveyard");
            assert_eq!(
                resolve(&out["state"], json!([]))["stack"]
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
        }
    }
}
#[test]
fn offspring_creates_a_one_one_copy() {
    let mut card = creature(1, json!([{"offspring":{"life":2}}]));
    card["zone"] = json!("hand");
    card["controller"] = Value::Null;
    card["front"]["spell"] = json!({"cost":{}});
    let s = run(&board(vec![card]), json!([cast(1, json!({"cast23":[0]}))]));
    let s = resolve(&resolve(&s, json!([])), json!([]));
    let token = s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["token"] == true)
        .unwrap();
    assert_eq!(token["front"]["power"], 1);
    assert_eq!(token["front"]["toughness"], 1);
    assert_eq!(s["players"][0]["life"], 18);
}
#[test]
fn paradigm_registers_only_first_resolution() {
    let mut s = start(json!(["paradigm"]));
    s["step"] = json!("draw");
    let s = resolve(&s, json!([]));
    assert_eq!(by_card(&s, 1)["zone"], "exile");
    let main = resolve(&s, json!([]));
    assert_eq!(main["step"], "precombatMain");
    let copy = resolve(&main, json!([1]));
    assert_eq!(copy["cast23"]["casts"], 2);
    let done = resolve(&copy, json!([]));
    assert_eq!(done["cast23"]["recurring"].as_array().unwrap().len(), 1);
    assert_eq!(done["players"][0]["life"], 24);
}
