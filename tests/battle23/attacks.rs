fn attackers(k: Value) -> Value {
    let mut other = creature(2, 0, json!([]));
    other["front"]["power"] = json!(2);
    state(
        "declareAttackers",
        json!([creature(1, 0, json!([k])), other]),
    )
}
fn both() -> Value {
    declare(json!([attack(1, 1), attack(2, 1)]))
}

#[test]
fn exalted_rewards_another_lone_attacker() {
    let out = resolve(attackers(json!("exalted")), declare(json!([attack(2, 1)])));
    assert_eq!(find(&out, 2)["front"]["power"], 3);
    assert_eq!(find(&out, 2)["front"]["toughness"], 4);
}
#[test]
fn battle_cry_only_buffs_other_attackers() {
    let out = resolve(attackers(json!("battleCry")), both());
    assert_eq!(find(&out, 2)["front"]["power"], 3);
    assert_eq!(find(&out, 1)["front"]["power"], 3);
}
#[test]
fn dethrone_counts_a_tied_player() {
    let out = resolve(attackers(json!("dethrone")), solo());
    assert_eq!(find(&out, 1)["status"]["plus"], 1);
}
#[test]
fn training_requires_stronger_companion() {
    let mut g = attackers(json!("training"));
    g["objects"][1]["front"]["power"] = json!(4);
    let out = resolve(g, both());
    assert_eq!(find(&out, 1)["status"]["plus"], 1);
}
#[test]
fn mentor_rechecks_power_on_resolution() {
    let game = attackers(json!("mentor"));
    let out = resolve(game.clone(), both());
    assert_eq!(find(&out, 2)["status"]["plus"], 1);
    let raise = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"modify","subject":{"object":2},"change":{"setPower":3}}]}});
    let stopped = run(game, json!([both(), raise, pass(0), pass(1)]), "applied");
    assert_eq!(find(&stopped, 2)["status"]["plus"], 0);
}
#[test]
fn enlist_taps_a_nonattacker_for_its_power() {
    let mut action = solo();
    action["action"]["attacks"][0]["battle23"] = json!({"enlist":[2]});
    let out = resolve(attackers(json!("enlist")), action);
    assert_eq!(find(&out, 1)["front"]["power"], 5);
    assert_eq!(find(&out, 2)["status"]["tapped"], true);
}
#[test]
fn melee_counts_distinct_attacked_opponents() {
    let mut game = attackers(json!("melee"));
    game["players"]
        .as_array_mut()
        .unwrap()
        .push(json!({"life":20}));
    let attack = declare(json!([attack(1, 1), attack(2, 2)]));
    let out = run(game, json!([attack, pass(0), pass(1), pass(2)]), "applied");
    assert_eq!(find(&out, 1)["front"]["power"], 5);
}
#[test]
fn annihilator_lets_defender_choose_and_replays() {
    let mut game = attackers(json!({"annihilator":1}));
    game["objects"]
        .as_array_mut()
        .unwrap()
        .extend([creature(3, 1, json!([])), creature(4, 1, json!([]))]);
    let pending = run(game, json!([solo(), pass(0), pass(1)]), "choiceRequired");
    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["state"]["stack"].as_array().unwrap().len(), 1);
    assert_eq!(pending["options"], json!([3, 4]));
    let mut answer = pass(1);
    answer["choices"] = json!([1]);
    let out = run(pending["state"].clone(), json!([answer]), "applied");
    assert_eq!(out["state"]["objects"][0]["card"], 4);
    assert_eq!(out["state"]["objects"][0]["zone"], "graveyard");
}
#[test]
fn provoke_untaps_and_requires_specific_block() {
    let mut game = attackers(json!("provoke"));
    game["objects"]
        .as_array_mut()
        .unwrap()
        .push(creature(3, 1, json!([])));
    game["objects"][2]["status"] = json!({"tapped":true});
    let mut answer = pass(1);
    answer["choices"] = json!([1]);
    let out = run(
        game,
        json!([solo(), pass(0), answer, pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(find(&out, 3)["status"]["tapped"], false);
    let fail = run(out["state"].clone(), json!([block(&[])]), "illegal");
    assert_eq!(fail["reason"], "blockRequirement");
    let done = run(out["state"].clone(), json!([block(&[3])]), "applied");
    assert_eq!(done["state"]["combat"]["blocked"], json!([1]));
}
#[test]
fn firebending_retains_only_its_red_until_combat_ends() {
    let mut game = attackers(json!({"firebending":2}));
    game["players"][0]["mana"] = json!([0, 0, 0, 1, 0, 0]);
    let out = run(
        game,
        json!([solo(), pass(0), pass(1), pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(out["state"]["players"][0]["mana"][3], 2);
    let end = run(
        out["state"].clone(),
        json!([
            block(&[]),
            pass(0),
            pass(1),
            hit(),
            pass(0),
            pass(1),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    assert_eq!(end["state"]["step"], "postcombatMain");
    assert_eq!(end["state"]["players"][0]["mana"][3], 0);
}
#[test]
fn decayed_sacrifices_at_end_of_combat() {
    let game = attackers(json!("decayed"));
    let out = run(
        game,
        json!([
            solo(),
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            block(&[]),
            pass(0),
            pass(1),
            hit(),
            pass(0),
            pass(1),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    assert_eq!(out["state"]["step"], "endCombat");
    assert_eq!(out["state"]["objects"][0]["card"], 1);
    assert_eq!(out["state"]["objects"][0]["zone"], "graveyard");
}
#[test]
fn myriad_creates_attacking_copy_for_other_opponent() {
    let mut game = attackers(json!("myriad"));
    game["players"]
        .as_array_mut()
        .unwrap()
        .push(json!({"life":20}));
    game["objects"][0]["status"] = json!({"plus":2});
    let mut answer = pass(2);
    answer["choices"] = json!([1]);
    let out = run(game, json!([solo(), pass(0), pass(1), answer]), "applied");
    assert_eq!(find(&out, 100)["front"]["power"], 3);
    assert_eq!(find(&out, 100)["status"]["tapped"], true);
    assert_eq!(out["state"]["combat"]["attacks"][1], attack(100, 2));
    assert_eq!(out["state"]["delayed"][0]["trigger"]["event"], "endCombat");
}
#[test]
fn mobilize_creates_red_warriors_then_sacrifices() {
    let out = resolve(attackers(json!({"mobilize":2})), solo());
    assert_eq!(
        out["state"]["combat"]["attacks"].as_array().unwrap().len(),
        3
    );
    assert_eq!(find(&out, 101)["front"]["subtypes"], json!(["Warrior"]));
    assert_eq!(find(&out, 100)["front"]["colors"], json!([3]));
    let mut game = out["state"].clone();
    game["step"] = json!("postcombatMain");
    game["combat"] = json!({});
    let end = run(game, json!([pass(0), pass(1), pass(0), pass(1)]), "applied");
    assert_eq!(end["state"]["objects"].as_array().unwrap().len(), 2);
}
