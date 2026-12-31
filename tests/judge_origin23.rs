#[path = "judge_origin23/interactions.rs"]
mod interactions;
mod ruling;
#[path = "judge_origin23/support.rs"]
mod support;
use serde_json::{json, Value};
use support::*;

#[test]
fn flashback_counter_exiles_instead_of_burying() {
    let s = instant("flashback", "graveyard");
    let out = play(&s, json!([cast(1, 1), counter()]));
    assert_eq!(zone(&out), "exile");
    assert_eq!(out["state"]["players"][0]["mana"][0], 7);
}

#[test]
fn madness_discard_offers_paid_cast_or_graveyard() {
    let s = creature("madness", "hand");
    let waiting = play(&s, json!([discard(), pass(0)]));
    assert_eq!(zone(&waiting), "exile");
    let old = &waiting["state"];
    rollback(old, pass(1), "choiceRequired");
    let out = play(old, json!([pay_trigger(1), pass(0), pass(1)]));
    assert_eq!(zone(&out), "battlefield");
    let declined = play(old, json!([decline()]));
    assert_eq!(zone(&declined), "graveyard");
}

#[test]
fn suspend_last_counter_creates_free_hasty_cast() {
    let mut s = creature("suspend", "hand");
    s["objects"][0]["front"]["origin23"]["counters"] = json!(1);
    s["extraTurns"] = json!([0]);
    let ready = play(&s, json!([prepare(1), pass(0), pass(1), pass(0), pass(1)]));
    assert_eq!(object(&ready["state"], 1)["status"]["time"], 1);
    let out = play(
        &ready["state"],
        json!([pass(0), pass(1), pass(0), accept(), pass(0), pass(1)]),
    );
    haste(&out);
}

#[test]
fn evoke_entry_trigger_sacrifices_permanent() {
    let pending = enter(&creature("evoke", "hand"));
    assert_eq!(zone(&pending), "battlefield");
    let out = resolve(&pending["state"]);
    assert_eq!(zone(&out), "graveyard");
}

#[test]
fn retrace_discards_land_and_can_repeat() {
    let mut s = state("sorcery", "graveyard", json!({"kind":"retrace"}));
    add(&mut s, "land", "hand");
    add(&mut s, "land", "hand");
    let mut c = cast(1, 4);
    c["action"]["proposal"]["specialObjects"] = json!([2]);
    let first = play(&s, json!([c, pass(0), pass(1)]));
    c["action"]["card"] = json!(12);
    c["action"]["proposal"]["specialObjects"] = json!([3]);
    let out = play(&first["state"], json!([c]));
    assert_eq!(zone(&out), "stack");
    assert_eq!(object(&out["state"], 3)["zone"], "graveyard");
}

#[test]
fn unearth_haste_replaces_destruction_with_exile() {
    let s = creature("unearth", "graveyard");
    let active = play(&s, json!([prepare(1), pass(0), pass(1)]));
    haste(&active);
    let out = play(
        &active["state"],
        json!([effect(json!({"type":"destroy","subject":{"object":10}}))]),
    );
    assert_eq!(zone(&out), "exile");
    assert_eq!(zone(&end(&active["state"])), "exile");
}

#[test]
fn rebound_resolves_twice_only_from_hand() {
    let mut s = state("instant", "hand", json!({"kind":"rebound"}));
    s["extraTurns"] = json!([0]);
    s["objects"][0]["front"]["spell"]["effects"] =
        json!([{"type":"change","kind":"gainLife","subject":"controller","amount":3}]);
    let once = play(&s, json!([normal(1), pass(0), pass(1)]));
    assert_eq!(zone(&once), "exile");
    let upkeep = end(&once["state"]);
    let out = play(
        &upkeep["state"],
        json!([pass(0), accept(), pass(0), pass(1)]),
    );
    assert_eq!(out["state"]["players"][0]["life"], 26);
    assert_eq!(zone(&out), "graveyard");
}

#[test]
fn miracle_revealed_first_draw_casts_during_resolution() {
    let mut s = state("sorcery", "library", json!({"kind":"miracle","cost":{}}));
    let mut action = draw();
    action["choices"] = json!([1]);
    let out = play(&s, json!([action, pass(0), accept()]));
    assert_eq!(zone(&out), "stack");
    s["players"][0]["draws"] = json!(1);
    assert_eq!(play(&s, json!([draw()]))["state"]["stack"], json!([]));
}

#[test]
fn fuse_pays_both_and_runs_left_before_right() {
    let mut s = state("instant", "hand", json!({"kind":"fuse"}));
    s["objects"][0]["front"]["spell"]["effects"] =
        json!([{"type":"change","kind":"draw","subject":"controller","amount":1}]);
    s["objects"][0]["split"] = json!({"types":["instant"],"manaValue":1,"spell":{"cost":{"generic":1},"effects":[{"type":"discard","subject":"controller","count":1}]}});
    add(&mut s, "land", "library");
    let fused = play(&s, json!([cast(1, 5)]));
    assert_eq!(
        fused["state"]["stack"][0]["lastKnown"]["manaCost"]["generic"],
        5
    );
    let out = resolve(&fused["state"]);
    assert_eq!(object(&out["state"], 2)["zone"], "graveyard");
    assert_eq!(out["state"]["players"][0]["mana"][0], 3);
}

#[test]
fn dash_grants_haste_and_returns_to_hand() {
    let out = enter(&creature("dash", "hand"));
    haste(&out);
    assert_eq!(zone(&end(&out["state"])), "hand");
}

#[test]
fn aftermath_right_half_requires_graveyard_and_exiles() {
    let mut s = state("instant", "graveyard", Value::Null);
    s["objects"][0]["split"] =
        json!({"types":["instant"],"spell":{"cost":{}},"origin23":{"kind":"aftermath"}});
    let c = cmd(json!({"type":"cast","card":1,"proposal":{"half":"right"}}));
    assert_eq!(zone(&play(&s, json!([c, pass(0), pass(1)]))), "exile");
    s["objects"][0]["zone"] = json!("hand");
    assert_eq!(judge(&s, json!([c]), "illegal")["rule"], "702.127a");
}

#[test]
fn jump_start_discards_and_exiles_spell() {
    let mut s = state("instant", "graveyard", json!({"kind":"jumpStart"}));
    add(&mut s, "creature", "hand");
    let mut c = cast(1, 4);
    c["action"]["proposal"]["discard"] = json!([2]);
    let out = play(&s, json!([c, pass(0), pass(1)]));
    assert_eq!(zone(&out), "exile");
    assert_eq!(object(&out["state"], 2)["zone"], "graveyard");
}

#[test]
fn escape_exiles_other_card_and_adds_entry_counters() {
    let mut s = state(
        "creature",
        "graveyard",
        json!({"kind":"escape","cost":{"special":[{"type":"exileGraveyard"}]},"plus":2}),
    );
    add(&mut s, "instant", "graveyard");
    let mut c = cast(1, 0);
    c["action"]["proposal"]["specialObjects"] = json!([2]);
    let out = play(&s, json!([c, pass(0), pass(1)]));
    assert_eq!(object(&out["state"], 2)["zone"], "exile");
    assert_eq!(out["evaluated"][0]["front"]["power"], 7);
}

#[test]
fn foretell_hides_until_later_cast() {
    let s = state("instant", "hand", json!({"kind":"foretell","cost":{}}));
    let out = play(&s, json!([prepare(2)]));
    private(&out["state"]);
    let later = next_main(out["state"].clone());
    assert_eq!(zone(&play(&later, json!([cast(10, 0)]))), "stack");
}

#[test]
fn disturb_enters_back_face_from_graveyard() {
    let out = transform("disturb", "graveyard");
    assert_eq!(object(&out["state"], 1)["status"]["transformed"], true);
}

#[test]
fn blitz_sacrifice_draws_at_end_step() {
    let mut s = creature("blitz", "hand");
    add(&mut s, "instant", "library");
    let out = enter(&s);
    haste(&out);
    let dead = end(&out["state"]);
    assert_eq!(zone(&dead), "graveyard");
    let drawn = play(&dead["state"], json!([pass(0), pass(1)]));
    assert_eq!(object(&drawn["state"], 2)["zone"], "hand");
}

#[test]
fn prototype_changes_mana_color_and_stats() {
    let s = state(
        "creature",
        "hand",
        json!({"kind":"prototype","power":2,"toughness":3,"cost":{"required":[1,0,0,0,0,0]}}),
    );
    let out = enter(&s);
    let face = &out["evaluated"][0]["front"];
    assert_eq!(stats(face), json!([2, 3, 1, [0]]));
}

#[test]
fn converted_cast_uses_rear_characteristics() {
    let out = transform("moreThanMeetsTheEye", "hand");
    assert_eq!(out["evaluated"][0]["front"]["types"], json!(["artifact"]));
}

#[test]
fn disguise_ward_ends_on_turn_up() {
    let mut s = state("creature", "hand", Value::Null);
    s["objects"][0]["front"]["disguise"] = json!({"generic":1});
    let mut c = cast(1, 3);
    c["action"]["proposal"]["origin23"] = json!("disguise");
    let out = play(&s, json!([c, pass(0), pass(1)]));
    assert_eq!(out["evaluated"][0]["front"]["keywords"], json!(["wardTwo"]));
    let up = play(
        &out["state"],
        json!([cmd(
            json!({"type":"face","instruction":{"kind":"turnUp","object":11,"route":"disguise","payment":[1,0,0,0,0,0]}})
        )]),
    );
    assert_eq!(up["evaluated"][0]["front"]["power"], 5);
    assert_eq!(up["evaluated"][0]["front"]["keywords"], json!([]));
}

#[test]
fn plot_waits_until_later_main_phase() {
    let out = play(&creature("plot", "hand"), json!([prepare(1)]));
    let s = &out["state"];
    assert_eq!(judge(s, json!([cast(10, 0)]), "illegal")["state"], *s);
    assert_eq!(
        zone(&play(&next_main(s.clone()), json!([cast(10, 0)]))),
        "stack"
    );
}

#[test]
fn harmonize_reduces_by_layered_power_and_taps() {
    let mut s = state(
        "instant",
        "graveyard",
        json!({"kind":"harmonize","cost":{"generic":5}}),
    );
    add(&mut s, "creature", "battlefield");
    s["objects"][1]["status"] = json!({"plus":2,"sick":true});
    let c = cmd(
        json!({"type":"cast","card":1,"proposal":{"origin23":"tap","specialObjects":[2],"payment":[1,0,0,0,0,0]}}),
    );
    let out = play(&s, json!([c, pass(0), pass(1)]));
    assert_eq!(zone(&out), "exile");
    assert_eq!(object(&out["state"], 2)["status"]["tapped"], true);
}

#[test]
fn warp_delayed_exile_enables_normal_recast() {
    let active = enter(&creature("warp", "hand"));
    let exiled = end(&active["state"]);
    assert_eq!(zone(&exiled), "exile");
    let s = next_main(exiled["state"].clone());
    let out = play(&s, json!([mana(), normal(12)]));
    assert_eq!(zone(&out), "stack");
}

#[test]
fn mayhem_requires_discard_this_turn() {
    let s = creature("mayhem", "hand");
    let discarded = play(&s, json!([discard()]));
    let out = play(&discarded["state"], json!([cast(10, 1)]));
    assert_eq!(zone(&out), "stack");
    let later = next_main(discarded["state"].clone());
    let denied = judge(&later, json!([cast(10, 1)]), "illegal");
    assert_eq!(denied["reason"], "unavailableOrigin");
}
