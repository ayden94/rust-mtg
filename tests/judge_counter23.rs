#[path = "counter23/fixture.rs"]
mod fixture;
#[path = "counter23/interactions.rs"]
mod interactions;
mod ruling;
use fixture::*;
use serde_json::json;

#[test]
fn cumulative_upkeep_charges_all_age_counters() {
    let mut o = permanent(1, json!([{"kind":"cumulativeUpkeep","cost":{"life":2}}]));
    o["status"] = json!({"counter23":{"age":2}});
    let mut s = game(json!([o]));
    s["step"] = json!("untap");

    let r = ok(&s, json!([upkeep(), pass(0), answer(&[1])]));

    assert_eq!(r["state"]["players"][0]["life"], 14);
    assert_eq!(card(&r, 1)["status"]["counter23"]["age"], 3);
}

#[test]
fn echo_new_controller_pays_only_once() {
    let s = game(json!([hand(1, json!([{"kind":"echo","cost":{"life":3}}]))]));
    let entered = ok(&s, json!([enter(&[])]));
    let paid = ok(
        &next_upkeep(&entered),
        json!([upkeep(), pass(0), answer(&[1])]),
    );

    let r = ok(&next_upkeep(&paid), json!([upkeep()]));

    assert_eq!(r["state"]["players"][0]["life"], 17);
    assert_eq!(r["state"]["stack"], json!([]));
}

#[test]
fn fading_survives_last_counter_until_next_upkeep() {
    let s = game(json!([hand(1, json!([{"kind":"fading","n":1}]))]));
    let entered = ok(&s, json!([enter(&[])]));
    let actions = json!([upkeep(), pass(0), pass(1)]);
    let first = ok(&next_upkeep(&entered), actions.clone());

    let r = ok(&next_upkeep(&first), actions);

    assert_eq!(card(&first, 1)["zone"], "battlefield");
    assert_eq!(card(&r, 1)["zone"], "graveyard");
}

#[test]
fn amplify_reveals_matching_hand_card() {
    let mut a = hand(1, json!([{"kind":"amplify","n":3}]));
    a["front"]["subtypes"] = json!(["Elf"]);
    let mut b = hand(2, json!([]));
    b["front"]["subtypes"] = json!(["Elf", "Druid"]);
    let s = game(json!([a, b, hand(3, json!([]))]));

    let r = ok(&s, json!([enter(&[1])]));

    assert_eq!(card(&r, 1)["status"]["plus"], 3);
    assert!(r["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "reveal" && e["details"]["object"] == 2));
}

#[test]
fn modular_transfers_last_known_counters_to_artifact_creature() {
    let mut target = permanent(2, json!([]));
    target["front"]["types"] = json!(["artifact", "creature"]);
    let s = game(json!([
        hand(1, json!([{"kind":"modular","n":2}])),
        target,
        permanent(3, json!([]))
    ]));

    let r = ok(&s, json!([enter(&[]), kill(100), pass(0), answer(&[1])]));

    assert_eq!(card(&r, 2)["status"]["plus"], 2);
}

#[test]
fn sunburst_counts_distinct_paid_colors_not_colorless() {
    let mut a = hand(1, json!([{"kind":"sunburst"}]));
    a["front"]["types"] = json!(["artifact"]);
    a["front"]["spell"] = json!({"cost":{"generic":4}});
    let mut s = game(json!([a]));
    let mana = json!([2, 1, 0, 0, 0, 1]);
    s["players"][0]["mana"] = mana.clone();

    let r = ok(&s, json!([cast(json!({"payment":mana})), pass(0), pass(1)]));

    assert_eq!(card(&r, 1)["status"]["counter23"]["charge"], 2);
}

#[test]
fn bloodthirst_counts_damage_after_prevention_not_life_loss() {
    let mut s = game(json!([hand(1, json!([{"kind":"bloodthirst"}]))]));
    s["replacements"] = json!([{"id":5,"kind":"damage","rewrite":{"reduce":1}}]);
    let hit = apply(
        json!([{"type":"change","subject":{"player":1},"kind":"damage","amount":4},
        {"type":"change","subject":{"player":1},"kind":"loseLife","amount":2}]),
    );

    let r = ok(&s, json!([hit, enter(&[])]));

    assert_eq!(card(&r, 1)["status"]["plus"], 3);
}

#[test]
fn graft_moves_last_counter_then_zero_toughness_dies() {
    let mut a = hand(1, json!([{"kind":"graft","n":1}]));
    a["front"]["toughness"] = json!(0);
    let s = game(json!([a, hand(2, json!([]))]));
    let mut second = enter(&[]);
    second["action"]["object"] = json!(2);

    let r = ok(&s, json!([enter(&[]), second, pass(0), answer(&[1])]));

    assert_eq!(card(&r, 2)["status"]["plus"], 1);
    assert_eq!(card(&r, 1)["zone"], "graveyard");
}

#[test]
fn vanishing_last_counter_stacks_separate_sacrifice() {
    let s = game(json!([hand(1, json!([{"kind":"vanishing","n":1}]))]));
    let entered = ok(&s, json!([enter(&[])]));
    let last = ok(&next_upkeep(&entered), json!([upkeep(), pass(0), pass(1)]));

    let r = ok(&last["state"], json!([pass(0), pass(1)]));

    assert_eq!(card(&last, 1)["zone"], "battlefield");
    assert_eq!(card(&r, 1)["zone"], "graveyard");
}

#[test]
fn persist_returns_to_owner_with_minus_counter() {
    let mut a = permanent(1, json!([{"kind":"persist"}]));
    a["controller"] = json!(1);

    let r = ok(&game(json!([a])), json!([kill(1), pass(0), pass(1)]));

    assert_eq!(card(&r, 1)["controller"], 0);
    assert_eq!(card(&r, 1)["status"]["minus"], 1);
}

#[test]
fn devour_counts_only_sacrificed_creatures() {
    let s = game(json!([
        hand(1, json!([{"kind":"devour","n":2}])),
        permanent(2, json!([])),
        permanent(3, json!([]))
    ]));

    let r = ok(&s, json!([enter(&[1, 1])]));

    assert_eq!(card(&r, 1)["status"]["plus"], 4);
    assert_eq!(card(&r, 2)["zone"], "graveyard");
    assert_eq!(card(&r, 3)["zone"], "graveyard");
}

#[test]
fn undying_returns_once_with_plus_counter() {
    let s = game(json!([permanent(1, json!([{"kind":"undying"}]))]));
    let back = ok(&s, json!([kill(1), pass(0), pass(1)]));

    let r = ok(&back["state"], json!([kill(101)]));

    assert_eq!(card(&back, 1)["status"]["plus"], 1);
    assert_eq!(r["state"]["stack"], json!([]));
}

#[test]
fn unleash_counter_prevents_blocking() {
    let mut s = game(json!([
        hand(1, json!([{"kind":"unleash"}])),
        permanent(2, json!([]))
    ]));
    s["step"] = json!("declareBlockers");
    s["combat"] = json!({"attacks":[{"attacker":2,"defender":{"player":1}}]});
    let mut arrival = enter(&[1]);
    arrival["action"]["player"] = json!(1);
    let entered = ok(&s, json!([arrival]));

    let r = run(
        &entered["state"],
        json!([{"actor":1,"action":{"type":"block","blocks":[{"blocker":100,"attacker":2}]}}]),
    );

    assert_eq!(card(&entered, 1)["status"]["plus"], 1);
    assert_eq!(r["reason"], "ineligibleBlock");
}

#[test]
fn evolve_rechecks_second_trigger_after_growth() {
    let a = hand(1, json!([{"kind":"modular","n":1}]));
    let s = game(json!([
        a,
        permanent(2, json!([{"kind":"evolve"},{"kind":"evolve"}]))
    ]));

    let r = ok(&s, json!([enter(&[0]), pass(0), pass(1), pass(0), pass(1)]));

    assert_eq!(card(&r, 2)["status"]["plus"], 1);
}

#[test]
fn tribute_opponent_pays_to_prevent_unpaid_trigger() {
    let s = game(json!([hand(
        1,
        json!([{"kind":"tribute","n":4,"unpaid":[{"type":"change","subject":"controller","kind":"gainLife","amount":3}]}])
    )]));
    let prompt = run(&s, json!([enter(&[])]));

    let r = ok(&prompt["state"], json!([enter(&[1])]));

    assert_eq!(prompt["actor"], 1);
    assert_eq!(card(&r, 1)["status"]["plus"], 4);
    assert_eq!(r["state"]["stack"], json!([]));
}

#[test]
fn fabricate_decline_creates_doubled_servos() {
    let mut s = game(json!([hand(1, json!([{"kind":"fabricate","n":2}]))]));
    s["players"][0]["doubleTokensOfType"] = json!("artifact");

    let r = ok(&s, json!([enter(&[]), pass(0), answer(&[0])]));

    assert_eq!(
        r["evaluated"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["token"] == true
                && o["front"]["subtypes"] == json!(["Servo"])
                && o["front"]["power"] == 1)
            .count(),
        4
    );
}

#[test]
fn riot_separate_choices_allow_immediate_attack_with_counter() {
    let mut s = game(json!([hand(1, json!([{"kind":"riot"},{"kind":"riot"}]))]));
    s["step"] = json!("declareAttackers");

    let r = ok(
        &s,
        json!([enter(&[1,0]),{"actor":0,"action":{"type":"attack","attacks":[{"attacker":100,"defender":{"player":1}}]}}]),
    );

    assert_eq!(card(&r, 1)["status"]["plus"], 1);
    assert_eq!(card(&r, 1)["status"]["tapped"], true);
}

#[test]
fn read_ahead_skips_chapter_then_sacrifices_after_final_resolution() {
    let gain = |amount| json!([{"type":"change","subject":"controller","kind":"gainLife","amount":amount}]);
    let mut a = hand(
        1,
        json!([{"kind":"readAhead","chapters":[gain(9),gain(2)]}]),
    );
    a["front"]["types"] = json!(["enchantment"]);
    a["front"]["subtypes"] = json!(["Saga"]);
    let pending = ok(&game(json!([a])), json!([enter(&[1])]));

    let r = ok(&pending["state"], json!([pass(0), pass(1)]));

    assert_eq!(card(&pending, 1)["zone"], "battlefield");
    assert_eq!(r["state"]["players"][0]["life"], 22);
    assert_eq!(card(&r, 1)["zone"], "graveyard");
}

include!("counter23/casting.rs");

#[test]
fn backup_other_target_gets_only_printed_suffix_until_cleanup() {
    let mut a = hand(1, json!([{"kind":"backup","n":2,"below":["flying"]}]));
    a["front"]["keywords"] = json!(["vigilance"]);
    let mut s = game(json!([a, permanent(2, json!([]))]));
    s["step"] = json!("endStep");
    let granted = ok(&s, json!([enter(&[1]), pass(0), pass(1)]));

    let r = ok(&granted["state"], json!([pass(0), pass(1)]));

    assert_eq!(
        granted["evaluated"][1]["front"]["keywords"],
        json!(["flying"])
    );
    assert_eq!(r["evaluated"][1]["front"]["keywords"], json!([]));
    assert_eq!(card(&r, 2)["status"]["plus"], 2);
}
