mod price23;
mod ruling;
use price23::*;
use serde_json::{json, Value};

#[test]
fn buyback_resolved_spell_returns_to_hand() {
    let g = game(json!({"kind":"buyback","cost":{"life":2}}));
    let out = resolve(g, pick());
    assert_eq!(card(&out, 1)["zone"], "hand");
    assert_eq!(life(&out), 18);
}

#[test]
fn multikicker_pays_twice_and_binds_linked_target() {
    let g = game(
        json!({"kind":"kicker","multi":true,"cost":{"life":2},"linked":{
        "targets":["opponent"],"effects":[{"type":"change","subject":{"target":0},"kind":"loseLife","amount":3}]}}),
    );
    let out = resolve(
        g,
        json!({"targets":[{"player":1}],"price23":{"take":[{"index":0,"times":2}]}}),
    );
    assert_eq!(life(&out), 16);
    assert_eq!(out["state"]["players"][1]["life"], 17);
}

#[test]
fn affinity_counts_controlled_artifacts_before_payment() {
    let mut g = game(json!({"kind":"affinity","quality":{"type":"artifact"}}));
    spell(&mut g)["cost"] = json!({"generic":2});
    let out = resolve(g, json!({"payment":[1,0,0,0,0,0]}));
    assert_eq!(mana(&out)[0], 3);
}

#[test]
fn entwine_pays_for_all_in_printed_order() {
    let g = modes(json!({"kind":"entwine","cost":{"life":3}}), 1);
    let mut p = pick();
    p["selection"] = json!({"modes":[1,0]});
    let out = resolve(g, p);
    let amounts: Vec<_> = out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "change")
        .map(|e| e["details"]["amount"].as_u64().unwrap())
        .collect();
    assert_eq!(amounts, [6, 5, 1]);
}

#[test]
fn splice_appends_text_without_moving_revealed_card() {
    let mut g = game(json!({"kind":"convoke"}));
    g["objects"][3]["zone"] = json!("hand");
    g["objects"][3]["front"]["spell"] = json!({"price23":[{"kind":"splice","quality":{"type":"instant"},"cost":{"life":1}}],
        "targetKind":"player","minTargets":1,"maxTargets":1,
        "effects":[{"type":"change","subject":{"target":0},"kind":"gainLife","amount":3}]});
    let out = resolve(
        g,
        json!({"price23":{"splice":[4]},"targets":[{"player":0}]}),
    );
    assert_eq!(card(&out, 4)["zone"], "hand");
    assert_eq!(life(&out), 22);
}

#[test]
fn offering_grants_flash_and_spills_extra_color() {
    let mut g = game(json!({"kind":"offering","quality":{"subtype":"Assassin"}}));
    g["active"] = json!(1);
    g["objects"][0]["front"]["types"] = json!(["artifact"]);
    spell(&mut g)["cost"] = json!({"generic":2,"required":[0,1,0,0,0,0]});
    let out = applied(g, vec![cast(sacrifice())]);
    assert_eq!(card(&out, 2)["zone"], "graveyard");
    assert_eq!(card(&out, 1)["zone"], "stack");
}

#[test]
fn convoke_uses_sick_blue_creature_for_blue() {
    let mut g = game(json!({"kind":"convoke"}));
    g["objects"][1]["status"]["sick"] = json!(true);
    spell(&mut g)["cost"] = json!({"required":[0,1,0,0,0,0]});
    let out = resolve(
        g,
        json!({"price23":{"substitute":[{"kind":"convoke","object":2,"color":1}]}}),
    );
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
    assert_eq!(mana(&out)[1], 2);
}

#[test]
fn delve_exiles_for_generic_not_colored() {
    let mut g = game(json!({"kind":"delve"}));
    spell(&mut g)["cost"] = json!({"generic":1,"required":[0,1,0,0,0,0]});
    let out = resolve(
        g,
        json!({"payment":[0,1,0,0,0,0],"price23":{"substitute":[{"kind":"delve","object":4}]}}),
    );
    assert_eq!(card(&out, 4)["zone"], "exile");
    assert_eq!(mana(&out)[1], 1);
}

#[test]
fn prowl_remembers_subtype_after_attacker_leaves() {
    let g = combat("prowl");
    let leave =
        json!({"actor":0,"action":{"type":"move","object":2,"zone":"graveyard","player":0}});
    let out = applied(g, vec![hit(), leave, cast(pick())]);
    assert_eq!(life(&out), 19);
}

#[test]
fn overload_taps_even_shrouded_creatures() {
    let mut g = game(json!({"kind":"overload","cost":{"life":2}}));
    spell(&mut g).as_object_mut().unwrap().extend(
        json!({"targetKind":"creature","minTargets":1,"maxTargets":1,
        "effects":[{"type":"tap","subject":{"target":0}}]})
        .as_object()
        .unwrap()
        .clone(),
    );
    let out = resolve(g, pick());
    assert_eq!(card(&out, 3)["status"]["tapped"], true);
    assert_eq!(card(&out, 5)["status"]["tapped"], false);
}

#[test]
fn awaken_animates_land_with_haste_and_counters() {
    let g = game(json!({"kind":"awaken","cost":{"life":1},"count":3}));
    let mut p = pick();
    p["targets"] = json!([{"object":5}]);
    let out = resolve(g, p);
    let land = out["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == 5)
        .unwrap();
    assert_eq!(land["front"]["types"], json!(["land", "creature"]));
    assert_eq!(land["front"]["keywords"], json!(["haste"]));
    assert_eq!(land["front"]["power"], 3);
}

#[test]
fn surge_uses_preceding_spell_on_stack() {
    let mut g = game(json!({"kind":"surge","cost":{"life":1}}));
    g["objects"][3]["zone"] = json!("hand");
    g["objects"][3]["front"] = json!({"types":["instant"],"spell":{"cost":{}}});
    let mut first = cast(json!({}));
    first["action"]["card"] = json!(4);
    let out = applied(g, vec![first, cast(pick())]);
    assert_eq!(life(&out), 19);
    assert_eq!(out["state"]["stack"].as_array().unwrap().len(), 2);
}

#[test]
fn emerge_reduces_alternative_by_sacrificed_value() {
    let g = game(json!({"kind":"emerge","cost":{"generic":4}}));
    let mut p = sacrifice();
    p["payment"] = json!([1, 0, 0, 0, 0, 0]);
    let out = resolve(g, p);
    assert_eq!(card(&out, 2)["zone"], "graveyard");
    assert_eq!(mana(&out)[0], 3);
}

#[test]
fn escalate_bills_only_second_mode() {
    let g = modes(json!({"kind":"escalate","cost":{"life":2}}), 2);
    let out = resolve(g, json!({"selection":{"modes":[1,0]}}));
    assert_eq!(life(&out), 19);
}

include!("price23/more.rs");
include!("price23/interactions.rs");
