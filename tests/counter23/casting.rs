#[test]
fn ravenous_preserves_announced_x_and_draws_at_five() {
    let mut a = hand(1, json!([{"kind":"ravenous"}]));
    a["front"]["spell"] = json!({"cost":{},"variable":true});
    let mut b = hand(2, json!([]));
    b["zone"] = json!("library");
    let mut s = game(json!([a, b]));
    s["players"][0]["mana"] = json!([0, 0, 0, 0, 0, 5]);

    let r = ok(
        &s,
        json!([
            cast(json!({"x":5,"payment":[0,0,0,0,0,5]})),
            pass(0),
            pass(1),
            pass(0),
            pass(1)
        ]),
    );

    assert_eq!(card(&r, 1)["status"]["plus"], 5);
    assert_eq!(card(&r, 2)["zone"], "hand");
}

#[test]
fn impending_alternative_suppresses_creature_until_end_step() {
    let mut a = hand(1, json!([{"kind":"impending","n":1,"alternative":0}]));
    a["front"]["types"] = json!(["enchantment", "creature"]);
    a["front"]["spell"] = json!({"cost":{"generic":4},"alternatives":[{"generic":1}]});
    let mut s = game(json!([a]));
    s["players"][0]["mana"] = json!([0, 0, 0, 0, 1, 0]);
    s["step"] = json!("postcombatMain");
    let paid = ok(
        &s,
        json!([
            cast(json!({"alternative":0,"payment":[0,0,0,0,1,0]})),
            pass(0),
            pass(1)
        ]),
    );

    let r = ok(&paid["state"], json!([pass(0), pass(1), pass(0), pass(1)]));

    assert_eq!(
        paid["evaluated"][0]["front"]["types"],
        json!(["enchantment"])
    );
    assert_eq!(
        r["evaluated"][0]["front"]["types"],
        json!(["enchantment", "creature"])
    );
}

#[test]
fn increment_counts_mana_paid_including_additional_cost() {
    let mut a = hand(1, json!([]));
    a["front"]["spell"] = json!({"cost":{},"additional":[{"generic":2}]});
    let mut s = game(json!([a, permanent(2, json!([{"kind":"increment"}]))]));
    s["players"][0]["mana"] = json!([0, 0, 0, 0, 0, 2]);

    let r = ok(
        &s,
        json!([
            cast(json!({"additional":[0],"payment":[0,0,0,0,0,2]})),
            pass(0),
            pass(1)
        ]),
    );

    assert_eq!(card(&r, 2)["status"]["plus"], 1);
    assert_eq!(card(&r, 1)["zone"], "stack");
}
