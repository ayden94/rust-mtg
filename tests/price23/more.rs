#[test]
fn undaunted_excludes_teammates() {
    let mut g = game(json!({"kind":"undaunted"}));
    g["variant"] = json!("teams");
    g["players"] = json!([{"life":20,"team":0,"mana":[2,0,0,0,0,0]},{"life":20,"team":1},{"life":20,"team":0}]);
    spell(&mut g)["cost"] = json!({"generic":2});
    let out = applied(g, vec![cast(json!({"payment":[1,0,0,0,0,0]}))]);
    assert_eq!(mana(&out)[0], 1);
}

#[test]
fn improvise_taps_artifact_after_reduction() {
    let mut g = game(json!({"kind":"improvise"}));
    spell(&mut g)["cost"] = json!({"generic":2});
    spell(&mut g)["reduction"] = json!(1);
    let out = resolve(
        g,
        json!({"price23":{"substitute":[{"kind":"improvise","object":2}]}}),
    );
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
}

#[test]
fn assist_replays_helper_choice_and_debits_both_pools() {
    let mut g = game(json!({"kind":"assist"}));
    spell(&mut g)["cost"] = json!({"generic":2});
    g["objects"][2]["front"]["manaLane"] = json!(3);
    let mut cmd = cast(json!({"payment":[1,0,0,0,0,0],"price23":{"assist":{
        "player":1,"manaSources":[3],"payment":[0,0,0,1,0,0]}}}));
    let pending = run(g, vec![cmd.clone()]);
    assert_eq!(pending["status"], "choiceRequired");
    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["events"], json!([]));
    cmd["choices"] = json!([1]);
    let out = applied(pending["state"].clone(), vec![cmd]);
    assert_eq!(mana(&out)[0], 3);
    assert_eq!(card(&out, 3)["status"]["tapped"], true);
    assert_eq!(out["state"]["players"][1]["mana"][3], 0);
}

#[test]
fn spectacle_survives_later_life_gain() {
    let g = game(json!({"kind":"spectacle","cost":{"life":3}}));
    let effects = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"change","kind":"loseLife","subject":{"player":1},"amount":2},
        {"type":"change","kind":"gainLife","subject":{"player":1},"amount":2}]}});
    let out = applied(g, vec![effects, cast(pick())]);
    assert_eq!(life(&out), 17);
}

#[test]
fn cleave_omits_bracketed_payment_effect() {
    let g = game(json!({"kind":"cleave","cost":{"life":1},"bracketed":{
        "effects":[{"type":"change","kind":"loseLife","subject":"controller","amount":5}]}}));
    assert_eq!(life(&resolve(g.clone(), json!({}))), 15);
    assert_eq!(life(&resolve(g, pick())), 19);
}

#[test]
fn compleated_counts_only_life_paid_symbols() {
    let mut g = game(json!({"kind":"compleated","symbols":[0,1]}));
    g["objects"][0]["front"]["types"] = json!(["planeswalker"]);
    g["objects"][0]["front"]["loyalty"] = json!(5);
    let out = resolve(
        g,
        json!({"payment":[0,1,0,0,0,0],"price23":{"lifeSymbols":[0]}}),
    );
    assert_eq!(card(&out, 1)["status"]["loyalty"], 3);
    assert_eq!(life(&out), 18);
}

#[test]
fn squad_triggers_once_creating_two_copies() {
    let mut g = game(json!({"kind":"squad","cost":{"life":1}}));
    g["objects"][0]["front"]["types"] = json!(["creature"]);
    g["objects"][0]["front"]["toughness"] = json!(3);
    let p = json!({"price23":{"take":[{"index":0,"times":2}]}});
    let out = applied(g, vec![cast(p), pass(0), pass(1), pass(0), pass(1)]);
    assert_eq!(life(&out), 18);
    assert_eq!(
        out["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["token"] == true && o["front"]["toughness"] == 3)
            .count(),
        2
    );
    assert_eq!(out["state"]["stack"], json!([]));
}

#[test]
fn bargain_sacrifices_artifact_and_gets_linked_effect() {
    let g = game(json!({"kind":"bargain","linked":{"effects":[
        {"type":"change","subject":"controller","kind":"gainLife","amount":3}]}}));
    let out = resolve(g, sacrifice());
    assert_eq!(card(&out, 2)["zone"], "graveyard");
    assert_eq!(life(&out), 23);
}

#[test]
fn spree_requires_and_charges_selected_modes() {
    let g = modes(json!({"kind":"spree"}), 1);
    let out = resolve(g, json!({"selection":{"modes":[0,1]}}));
    assert_eq!(life(&out), 21);
}

#[test]
fn freerunning_accepts_assassin_combat_hit() {
    let out = applied(combat("freerunning"), vec![hit(), cast(pick())]);
    assert_eq!(life(&out), 19);
}

#[test]
fn gift_draws_for_opponent_before_spell_discards() {
    let mut g = game(json!({"kind":"gift","gift":"card"}));
    g["objects"][3]["owner"] = json!(1);
    g["objects"][3]["zone"] = json!("library");
    spell(&mut g)["effects"] = json!([{"type":"discard","subject":{"player":1},"count":1}]);
    let out = resolve(g, json!({"price23":{"take":[{"index":0,"player":1}]}}));
    assert_eq!(out["state"]["players"][1]["draws"], 1);
    assert_eq!(card(&out, 4)["zone"], "graveyard");
}

#[test]
fn tiered_requires_one_priced_mode() {
    let g = modes(json!({"kind":"tiered"}), 2);
    let bad = run(g.clone(), vec![cast(json!({"selection":{"modes":[0,1]}}))]);
    assert_eq!(bad["reason"], "modeCount");
    let out = resolve(g, json!({"selection":{"modes":[1]}}));
    assert_eq!(life(&out), 17);
}

#[test]
fn web_slinging_returns_borrowed_tapped_creature_to_owner() {
    let mut g = game(json!({"kind":"webSlinging","cost":{"life":1}}));
    g["objects"][1]["owner"] = json!(1);
    g["objects"][1]["status"] = json!({"tapped":true});
    let out = resolve(g, sacrifice());
    assert_eq!(card(&out, 2)["owner"], 1);
    assert_eq!(card(&out, 2)["zone"], "hand");
    assert_eq!(life(&out), 19);
}
