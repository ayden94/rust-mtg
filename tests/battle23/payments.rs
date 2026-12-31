fn swap_game(sneak: bool) -> Value {
    let mut game = duel(json!("banding"));
    game["combat"]["declared"] = json!(true);
    game["players"][0]["mana"] = json!([0, 1, 0, 0, 0, 0]);
    let mut card = creature(3, 0, json!([]));
    card["zone"] = json!("hand");
    card["controller"] = Value::Null;
    if sneak {
        card["front"]["battle23"] = json!([{"sneak":{"generic":1}}]);
        card["front"]["spell"] = json!({"cost":{"generic":5}});
    } else {
        card["front"]["abilities"] = json!([{"battle23":"ninjutsu","cost":{"generic":1}}]);
    }
    game["objects"].as_array_mut().unwrap().push(card);
    game
}
fn swap(sneak: bool) -> Value {
    let mut action = if sneak {
        json!({"type":"cast","card":3})
    } else {
        json!({"type":"activate","source":3,"ability":0})
    };
    action["proposal"] = json!({"battle23":1,"payment":[0,1,0,0,0,0]});
    json!({"actor":0,"action":action})
}
#[test]
fn ninjutsu_reveals_until_resolution_then_enters_attacking() {
    let out = run(swap_game(false), json!([swap(false)]), "applied");
    assert_eq!(out["state"]["stack"][0]["revealed"], json!([3]));
    assert_eq!(out["state"]["objects"][0]["zone"], "hand");
    let end = run(out["state"].clone(), json!([pass(0), pass(1)]), "applied");
    assert_eq!(end["state"]["combat"]["attacks"], json!([attack(101, 1)]));
    assert_eq!(find(&end, 101)["status"]["tapped"], true);
}
#[test]
fn sneak_replaces_spell_cost_and_keeps_defender() {
    let out = resolve(swap_game(true), swap(true));
    assert_eq!(out["state"]["players"][0]["mana"][1], 0);
    assert_eq!(out["state"]["combat"]["attacks"], json!([attack(102, 1)]));
    assert_eq!(find(&out, 102)["status"]["tapped"], true);
}
#[test]
fn blocked_returns_restore_paid_mana_and_identity() {
    for sneak in [false, true] {
        let mut game = swap_game(sneak);
        game["combat"]["blocked"] = json!([1]);
        let out = run(game, json!([swap(sneak)]), "illegal");
        assert_eq!(out["reason"], "notUnblocked");
        assert_eq!(out["events"], json!([]));
        assert_eq!(out["state"]["nextId"], 100);
        assert_eq!(out["state"]["players"][0]["mana"][1], 1);
    }
}
#[test]
fn boast_activates_only_after_attacking_and_once() {
    let mut game = attackers(json!("banding"));
    game["objects"][0]["front"]["abilities"] = json!([{"battle23":"boast","cost":{},"effects":[{"type":"change","kind":"gainLife","subject":"controller","amount":3}]}]);
    let boast =
        json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}});
    let early = run(game.clone(), json!([declare(json!([])), boast]), "illegal");
    assert_eq!(early["reason"], "boastWindow");
    let out = run(game, json!([solo(), boast, pass(0), pass(1)]), "applied");
    assert_eq!(out["state"]["players"][0]["life"], 23);
    let twice = run(out["state"].clone(), json!([boast]), "illegal");
    assert_eq!(twice["reason"], "boastWindow");
}
