fn tap() -> Value {
    json!({"active23":{"tap":[2]}})
}

fn vehicle(n: u64) -> Value {
    let mut s = state("battlefield", json!({"crew":n}));
    s["objects"][0]["front"]["types"] = json!(["artifact"]);
    s["objects"][0]["front"]["subtypes"] = json!(["Vehicle"]);
    s
}

fn types(out: &Value) -> &Value {
    &out["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == 1)
        .unwrap()["front"]["types"]
}

#[test]
fn crew_taps_sick_assistant_and_animates_vehicle() {
    let mut s = vehicle(2);
    s["objects"][0]["front"]["triggers"] =
        json!([{"event":"becomesCrewed","itself":true,"effects":[gain()]}]);
    let out = resolve(&s, tap(), json!([]));
    assert_eq!(types(&out), &json!(["artifact", "creature"]));
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
    assert_eq!(out["state"]["stack"][0]["source"], 1);
}

fn token(out: &Value) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["token"] == true)
        .unwrap()
}

#[test]
fn embalm_creates_white_costless_zombie_copy() {
    let mut s = state("graveyard", json!("embalm"));
    s["objects"][0]["front"]["subtypes"] = json!(["Cat"]);
    s["objects"][0]["front"]["manaCost"] = json!({"generic":3});
    let out = simple(&s);
    assert_eq!(card(&out, 1)["zone"], "exile");
    let copy = token(&out);
    assert_eq!(copy["front"]["subtypes"], json!(["Cat", "Zombie"]));
    assert_eq!(copy["front"]["colors"], json!([0]));
    assert!(copy["front"].get("manaCost").is_none());
    assert_eq!(copy["status"]["active23"]["embalmed"], true);
}

#[test]
fn eternalize_overrides_copied_stats_and_color() {
    let mut s = state("graveyard", json!("eternalize"));
    s["objects"][0]["front"]["definitions"] = json!([{"kind":"colors","colors":[4]}]);
    let out = simple(&s);
    let face = &token(&out)["front"];
    assert_eq!(face["power"], 4);
    assert_eq!(face["toughness"], 4);
    assert_eq!(face["manaValue"], 0);
    assert_eq!(face["colors"], json!([2]));
    assert_eq!(face["subtypes"], json!(["Zombie"]));
    assert_eq!(face["name"], "Origin");
}

#[test]
fn encore_attacks_designated_opponents_then_sacrifices() {
    let mut s = state("graveyard", json!("encore"));
    s["players"]
        .as_array_mut()
        .unwrap()
        .push(json!({"life":20}));
    let passes = json!([pass(0), pass(1), pass(2)]);
    let mut out = run(
        &s,
        json!([activate(json!({})), pass(0), pass(1), pass(2)]),
        "applied",
    );
    assert_eq!(card(&out, 101)["status"]["active23"]["encore"], 1);
    assert_eq!(card(&out, 102)["status"]["active23"]["encore"], 2);
    out["state"]["step"] = json!("declareAttackers");
    let attack = |seat| {
        json!([{"actor":0,"action":{"type":"attack","attacks":[
        {"attacker":101,"defender":{"player":seat}},{"attacker":102,"defender":{"player":2}}]}}])
    };
    assert_eq!(run(&out["state"], attack(2), "illegal")["rule"], "508.1d");
    assert_eq!(
        run(&out["state"], attack(1), "applied")["state"]["combat"]["attacks"][0]["attacker"],
        101
    );
    out["state"]["step"] = json!("postcombatMain");
    let end = run(&out["state"], passes.clone(), "applied");
    assert_eq!(
        end["state"]["stack"][0]["effects"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let done = run(&end["state"], passes, "applied");
    assert!(done["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .all(|o| o["token"] == false));
}

#[test]
fn reconfigure_removes_creature_type_until_detached() {
    let mut s = state("battlefield", json!("reconfigure"));
    s["objects"][0]["front"]["types"] = json!(["artifact", "creature"]);
    s["objects"][0]["front"]["subtypes"] = json!(["Equipment"]);
    let attached = resolve(&s, target(), json!([]));
    assert_eq!(types(&attached), &json!(["artifact"]));
    assert_eq!(card(&attached, 1)["status"]["attachedTo"], 2);
    let detached = resolve(&attached["state"], json!({"active23":"detach"}), json!([]));
    assert_eq!(types(&detached), &json!(["artifact", "creature"]));
    assert!(card(&detached, 1)["status"]["attachedTo"].is_null());
}

#[test]
fn craft_exiles_both_zones_and_returns_back_under_owner() {
    let mut s = state(
        "battlefield",
        json!({"craft":[{"type":"creature"},{"type":"land"}]}),
    );
    s["objects"][0]["owner"] = json!(1);
    s["objects"][0]["back"] = json!({"name":"Result","types":["artifact"]});
    s["objects"][3]["zone"] = json!("graveyard");
    let out = resolve(&s, json!({"active23":{"materials":[2,4]}}), json!([]));
    assert_eq!(card(&out, 1)["controller"], 1);
    assert_eq!(card(&out, 1)["status"]["transformed"], true);
    assert_eq!(
        card(&out, 1)["status"]["active23"]["materials"],
        json!([101, 102])
    );
    assert_eq!(card(&out, 2)["zone"], "exile");
    assert_eq!(card(&out, 4)["zone"], "exile");
    assert_eq!(out["evaluated"][0]["front"]["name"], "Result");
}

#[test]
fn saddle_marks_mount_and_taps_rider() {
    let out = resolve(&state("battlefield", json!({"saddle":2})), tap(), json!([]));
    assert_eq!(card(&out, 1)["status"]["active23"]["saddled"], true);
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
}

#[test]
fn exhaust_spends_ability_before_resolution() {
    let mut s = state("battlefield", json!("exhaust"));
    s["objects"][0]["front"]["abilities"][0]["effects"] = json!([gain()]);
    let first = run(&s, json!([activate(json!({}))]), "applied");
    let blocked = run(&first["state"], json!([activate(json!({}))]), "illegal");
    assert_eq!(blocked["reason"], "alreadyExhausted");
    assert_eq!(blocked["state"], first["state"]);
    let out = run(&blocked["state"], json!([pass(0), pass(1)]), "applied");
    assert_eq!(out["state"]["players"][0]["life"], 22);
}

#[test]
fn station_reads_power_at_resolution() {
    let s = state("battlefield", json!("station"));
    let pump = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"change","kind":"plus","amount":2,"subject":{"object":2}}]}});
    let out = run(
        &s,
        json!([activate(tap()), pump, pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(card(&out, 1)["status"]["counter23"]["charge"], 4);
    assert!(card(&out, 1)["status"]["active23"]["charge"].is_null());
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
}

#[test]
fn storied_counts_distinct_permanents_and_persists() {
    let mut s = vehicle(2);
    s["objects"][0]["front"]["keywords"] = json!(["storied"]);
    s["objects"][0]["front"]["legendary"] = json!(true);
    s["objects"][1]["front"]["legendary"] = json!(true);
    s["objects"][2]["front"] = json!({"types":["enchantment"],"subtypes":["Saga"],"triggers":[{"event":"enters","itself":true,"condition":{"kind":"enduringStory"},"effects":[gain()]}]});
    let enter = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"move","subject":{"object":3},"zone":"battlefield"},
        {"type":"move","subject":{"object":100},"zone":"graveyard"}]}});
    let out = run(&s, json!([enter, leave(1), pass(0), pass(1)]), "applied");
    assert_eq!(out["state"]["players"][0]["enduringStory"], true);
    assert_eq!(out["state"]["players"][0]["life"], 22);
    assert_eq!(card(&out, 3)["zone"], "graveyard");
    s["objects"][2]["front"]["types"] = json!(["artifact"]);
    s["objects"][2]["front"]["subtypes"] = json!([]);
    let stay =
        json!({"actor":0,"action":{"type":"move","object":3,"zone":"battlefield","player":0}});
    let retained = run(&s, json!([stay, leave(1), pass(0), pass(1)]), "applied");
    assert_eq!(retained["state"]["players"][0]["life"], 22);
    assert_eq!(retained["state"]["players"][0]["enduringStory"], true);
    assert!(run(
        &s,
        json!([{"actor":0,"action":{"type":"check"}}]),
        "applied"
    )["state"]["players"][0]
        .get("enduringStory")
        .is_none());
}

fn beam() -> (Value, Value) {
    let mut s = state("graveyard", json!("cycling"));
    s["objects"][0]["front"] = json!({"types":["instant"],"active23":{"beamMeUp":{"life":1}},"spell":{"cost":{"generic":9},"effects":[gain()]}});
    s["objects"][1]["owner"] = json!(1);
    (
        s,
        json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{"active23":{"beam":2}}}}),
    )
}

#[test]
fn beam_returns_controlled_creature_and_exiles_spell() {
    let (s, cast) = beam();
    let out = run(&s, json!([cast, pass(0), pass(1)]), "applied");
    assert_eq!(card(&out, 2)["zone"], "hand");
    assert_eq!(card(&out, 2)["owner"], 1);
    assert_eq!(card(&out, 1)["zone"], "exile");
    assert_eq!(out["state"]["players"][0]["life"], 21);
}
