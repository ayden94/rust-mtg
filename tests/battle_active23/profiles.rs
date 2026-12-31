#[test]
fn beam_cannot_lend_graveyard_access_to_sneak() {
    let mut s = after_blocks();
    s["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":3,"card":3,"owner":0,"zone":"graveyard",
        "front":{"types":["instant"],"active23":{"beamMeUp":{"generic":4}},
        "battle23":[{"sneak":{}}]}}));
    let cast = json!({"actor":0,"action":{"type":"cast","card":3,
        "proposal":{"active23":{"beam":2},"battle23":1}}});
    let denied = run(s, json!([cast]), "illegal");
    assert_eq!(denied["rule"], "118.9a");
    assert_eq!(denied["events"], json!([]));
    assert_eq!(denied["state"]["nextId"], 100);
}

#[test]
fn replacement_text_updates_both_keyword_lanes_before_subtype_rewriting() {
    let mut s = state("precombatMain");
    s["objects"][0]["front"]["battle23"] = json!(["decayed"]);
    s["layers"] = json!([
        {"id":20,"timestamp":1,"selector":{"object":1},"changes":[{"replaceText":{
            "battle23":[{"bandsWithOther":"Warrior"}],"active23":{"beamMeUp":{}},
            "abilities":[{"active23":{"saddle":2},"cost":{}}]}}]},
        {"id":21,"timestamp":2,"selector":{"object":1},"changes":[
            {"replaceSubtype":{"from":"Warrior","to":"Elf"}}]}]);
    let out = run(
        s,
        json!([
            activate(1, 0, json!({"active23":{"tap":[2]}})),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    assert_eq!(
        out["evaluated"][0]["front"]["battle23"],
        json!([{"bandsWithOther":"Elf"}])
    );
    assert!(out["evaluated"][0]["front"]["active23"]["beamMeUp"].is_object());
    assert_eq!(out["evaluated"][0]["status"]["active23"]["saddled"], true);
}

#[test]
fn ninjutsu_can_pay_an_additional_discard_with_its_revealed_source() {
    let mut s = after_blocks();
    s["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":3,"card":3,"owner":0,"zone":"hand",
        "front":{"types":["creature"],"power":1,"toughness":1,"abilities":[
            {"cost":{"discard":1},"battle23":"ninjutsu"},{"cost":{},"active23":"cycling"}]}}));
    let out = run(
        s,
        json!([
            activate(3, 0, json!({"battle23":1,"discard":[3]})),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    assert_eq!(out["state"]["combat"]["attacks"], json!([]));
    let cards = out["state"]["objects"].as_array().unwrap();
    assert_eq!(
        cards.iter().find(|o| o["card"] == 3).unwrap()["zone"],
        "graveyard"
    );
    assert_eq!(
        cards.iter().find(|o| o["card"] == 1).unwrap()["zone"],
        "hand"
    );
}

#[test]
fn one_activation_cannot_splice_a_hand_keyword_into_another() {
    for (profile, proposal) in [
        (
            json!({"active23":"cycling","battle23":"ninjutsu"}),
            json!({"battle23":1}),
        ),
        (json!({"active23":"cycling"}), json!({"battle23":1})),
        (
            json!({"battle23":"ninjutsu"}),
            json!({"battle23":1,"active23":{"tap":[2]}}),
        ),
    ] {
        let mut s = after_blocks();
        let mut ability = profile;
        ability["cost"] = json!({});
        s["objects"]
            .as_array_mut()
            .unwrap()
            .push(json!({"id":3,"card":3,"owner":0,"zone":"hand",
            "front":{"abilities":[ability]}}));
        let denied = run(s, json!([activate(3, 0, proposal)]), "illegal");
        assert_eq!(denied["rule"], "602.2a");
        assert_eq!(denied["events"], json!([]));
        assert_eq!(denied["state"]["nextId"], 100);
    }
}

#[test]
fn wrapped_exhaust_cannot_ignore_an_explicit_activation_zone() {
    let mut s = after_blocks();
    s["objects"][0]["front"]["battle23"] = json!(["shadow"]);
    s["objects"][0]["front"]["abilities"] = json!([{"cost":{},"active23":"exhaust",
        "selection":{"activationZones":["hand"]}}]);
    let denied = run(s, json!([activate(1, 0, json!({}))]), "illegal");
    assert_eq!(denied["reason"], "activationZone");
    assert_eq!(denied["events"], json!([]));
}

#[test]
fn copying_a_merged_face_transfers_both_lanes_but_not_its_saddle_marker() {
    let mut s = state("precombatMain");
    s["objects"][0]["status"] = json!({"active23":{"saddled":true},
        "merged":{"timestamp":1,"under":[{"card":3,"front":{"types":["creature"],
            "battle23":["shadow"],"active23":{"beamMeUp":{"generic":2}},
            "abilities":[{"cost":{},"active23":{"crew":2}}]}}]}});
    let copy = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"copy",
        "subject":{"object":2},"from":{"object":1}}]}});
    let out = run(s, json!([copy]), "applied");
    let recipient = &out["evaluated"][1];
    assert_eq!(recipient["front"]["battle23"], json!(["shadow"]));
    assert_eq!(recipient["front"]["active23"]["beamMeUp"]["generic"], 2);
    assert_eq!(
        recipient["front"]["abilities"][0]["active23"],
        json!({"crew":2})
    );
    assert!(recipient["status"].get("active23").is_none());
}

#[test]
fn ninjutsu_can_tap_its_returning_attacker_for_mana_first() {
    let mut s = after_blocks();
    s["objects"][0]["front"]["keywords"] = json!(["vigilance"]);
    s["objects"][0]["front"]["manaLane"] = json!(3);
    s["objects"][0]["front"]["abilities"] = json!([{"active23":{"saddle":1},"cost":{}}]);
    s["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":3,"card":3,"owner":0,"zone":"hand",
        "front":{"types":["creature"],"power":1,"toughness":1,
        "abilities":[{"cost":{"generic":1},"battle23":"ninjutsu"}]}}));
    let out = run(
        s,
        json!([activate(
            3,
            0,
            json!({"battle23":1,"manaSources":[1],"payment":[0,0,0,1,0,0]})
        )]),
        "applied",
    );
    assert_eq!(
        out["state"]["players"][0]["mana"],
        json!([0, 0, 0, 0, 0, 0])
    );
    assert_eq!(out["state"]["combat"]["attacks"], json!([]));
    assert_eq!(
        out["state"]["stack"][0]["battle23"],
        json!({"ninjutsu":{"player":1}})
    );
}
