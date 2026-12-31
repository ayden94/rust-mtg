fn damage(traits: Value) -> Value {
    state("combatDamage", json!([creature(1, 0, traits)]))
}
#[test]
fn banding_defender_controls_damage_split() {
    let mut game = damage(json!([]));
    game["objects"].as_array_mut().unwrap().extend([
        creature(2, 1, json!(["banding"])),
        creature(3, 1, json!([])),
    ]);
    game["combat"]["blocked"] = json!([1]);
    game["combat"]["blocks"] = json!([{"attacker":1,"blocker":2},{"attacker":1,"blocker":3}]);
    let mut action = json!({"actor":0,"action":{"type":"assign","hits":[
        {"source":1,"chooser":1,"victim":{"object":2},"amount":1},
        {"source":1,"chooser":1,"victim":{"object":3},"amount":2},
        {"source":2,"victim":{"object":1},"amount":3},
        {"source":3,"victim":{"object":1},"amount":3}
    ]}});
    let done = run(game.clone(), json!([action]), "applied");
    assert_eq!(find(&done, 2)["status"]["damage"], 1);
    assert_eq!(find(&done, 3)["status"]["damage"], 2);
    action["action"]["hits"][0]["chooser"] = json!(0);
    let rejected = run(game, json!([action]), "illegal");
    assert_eq!(rejected["reason"], "bandDamageChooser");
}
#[test]
fn enlist_remembers_departure_power_after_an_intervening_effect() {
    let game = attackers(json!("enlist"));
    let mut a = solo();
    a["action"]["attacks"][0]["battle23"] = json!({"enlist":[2]});
    let pump = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"modify","subject":{"object":2},"change":{"setPower":7}},
        {"type":"destroy","subject":{"object":2}}
    ]}});
    let out = run(game, json!([a, pump, pass(0), pass(1)]), "applied");
    assert_eq!(find(&out, 1)["front"]["power"], 10);
}
#[test]
fn protected_red_cannot_exceed_the_imported_mana_pool() {
    let mut g = damage(json!([]));
    g["players"][0]["battle23"] = json!(1);
    let out = run(g, json!([hit()]), "invalidState");
    assert_eq!(out["reason"], "combatHistory");
}
#[test]
fn decayed_block_ban_and_shadow_are_removed_by_losing_abilities() {
    for restriction in ["decayed", "shadow"] {
        let mut game = duel(json!("banding"));
        game["objects"][1]["front"]["battle23"] = json!([restriction]);
        let denied = run(game.clone(), json!([block(&[2])]), "illegal");
        assert_eq!(denied["reason"], "ineligibleBlock");
        game["layers"] =
            json!([{"id":6,"timestamp":1,"selector":{"object":2},"changes":["loseAbilities"]}]);
        let allowed = run(game, json!([block(&[2])]), "applied");
        assert_eq!(allowed["state"]["combat"]["blocked"], json!([1]));
    }
}
#[test]
fn poisonous_uses_stack_after_combat_damage() {
    let pending = run(damage(json!([{"poisonous":2}])), json!([hit()]), "applied");
    assert_eq!(pending["state"]["players"][1]["poison"], 0);
    let out = run(
        pending["state"].clone(),
        json!([pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(out["state"]["players"][1]["poison"], 2);
}
#[test]
fn renown_only_first_resolving_instance_counts() {
    let mut h = hit();
    h["choices"] = json!([0]);
    let out = run(
        damage(json!([{"renown":1},{"renown":3}])),
        json!([h, pass(0), pass(1), pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(find(&out, 1)["status"]["plus"], 3);
    assert_eq!(find(&out, 1)["status"]["battle23"]["renowned"], true);
}
#[test]
fn ingest_exiles_damaged_players_top_card() {
    let mut game = damage(json!(["ingest"]));
    game["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":2,"card":2,"zone":"library","owner":1,"front":{"types":["land"]}}));
    let out = resolve(game, hit());
    assert_eq!(out["state"]["objects"][0]["zone"], "exile");
    assert_eq!(out["state"]["objects"][0]["card"], 2);
}
#[test]
fn toxic_sums_instances_before_priority() {
    let game = damage(json!([{"toxic":2},{"toxic":3}]));
    let out = run(game, json!([hit()]), "applied");
    assert_eq!(out["state"]["players"][1]["life"], 17);
    assert_eq!(out["state"]["players"][1]["poison"], 5);
    assert_eq!(out["state"]["stack"], json!([]));
}
#[test]
fn generated_infect_toxic_and_prevention_reach_poison_sba() {
    for infect in [false, true] {
        for prevented in 0..=3 {
            for toxic in [1, 2, 4] {
                let mut game = damage(json!([{"toxic":toxic}]));
                game["players"][1]["poison"] = json!(6);
                if infect {
                    game["objects"][0]["front"]["keywords"] = json!(["infect"]);
                }
                game["replacements"] =
                    json!([{"id":45,"kind":"damage","rewrite":{"reduce":prevented}}]);
                let dealt = 3 - prevented;
                let poison = 6 + if dealt == 0 {
                    0
                } else {
                    toxic + if infect { dealt } else { 0 }
                };
                let status = if poison >= 10 { "gameOver" } else { "applied" };
                let out = run(game, json!([hit()]), status);
                assert_eq!(out["state"]["players"][1]["poison"], poison);
                assert_eq!(out["state"]["players"][1]["lost"], poison >= 10);
                assert_eq!(
                    out["state"]["players"][1]["life"],
                    if infect { 20 } else { 20 - dealt }
                );
            }
        }
    }
}
