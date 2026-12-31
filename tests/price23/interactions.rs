#[test]
fn web_slinging_can_return_the_creature_that_produced_mana() {
    let mut g = game(json!({"kind":"webSlinging","cost":{"generic":1}}));
    g["objects"][1]["front"]["manaLane"] = json!(3);
    let mut p = sacrifice();
    p["manaSources"] = json!([2]);
    p["payment"] = json!([0, 0, 0, 1, 0, 0]);
    let out = resolve(g, p);
    assert_eq!(card(&out, 2)["zone"], "hand");
    assert_eq!(mana(&out)[3], 0);
}

#[test]
fn spectacle_drawn_after_a_loss_uses_history_from_before_the_draw() {
    let mut state = game(json!({"kind":"spectacle","cost":{"life":1}}));
    state["objects"][0]["zone"] = json!("library");
    let draw = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"change","kind":"loseLife","subject":{"player":1},"amount":2},
        {"type":"change","kind":"gainLife","subject":{"player":1},"amount":2},
        {"type":"change","kind":"draw","subject":"controller","amount":1}]}});
    let checkpoint = applied(state, vec![draw]);
    let mut command = cast(pick());
    command["action"]["card"] = card(&checkpoint, 1)["id"].clone();

    let cast = applied(checkpoint["state"].clone(), vec![command]);

    assert_eq!(life(&cast), 19);
    assert_eq!(cast["state"]["players"][1]["life"], 20);
    assert_eq!(card(&cast, 1)["zone"], "stack");
}

#[test]
fn missing_history_forbids_discount_but_not_normal_payment() {
    for kind in ["surge", "spectacle", "prowl", "freerunning"] {
        let g = game(json!({"kind":kind,"cost":{"life":1}}));
        let bad = run(g.clone(), vec![cast(pick())]);
        assert_eq!(bad["reason"], "missingTurnHistory", "{kind}");
        assert_eq!(bad["events"], json!([]));
        assert_eq!(life(&resolve(g, json!({}))), 20);
    }
}

#[test]
fn two_alternatives_do_not_move_cost_permanent() {
    let mut g = game(json!({"kind":"emerge","cost":{}}));
    spell(&mut g)["price23"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"cleave","cost":{},"bracketed":{}}));
    let out = run(
        g,
        vec![cast(
            json!({"price23":{"take":[{"index":0,"object":2},{"index":1}]}}),
        )],
    );
    assert_eq!(out["reason"], "multipleAlternativeCosts");
    assert_eq!(card(&out, 2)["zone"], "battlefield");
    assert_eq!(out["state"]["nextId"], 100);
}

#[test]
fn duplicate_tap_after_delve_rolls_back_all_payments() {
    let mut g = game(json!({"kind":"convoke"}));
    spell(&mut g)["price23"] = json!([{"kind":"convoke"},{"kind":"improvise"},{"kind":"delve"}]);
    spell(&mut g)["cost"] = json!({"generic":3});
    let out = run(
        g,
        vec![cast(
            json!({"price23":{"substitute":[{"kind":"delve","object":4},
        {"kind":"convoke","object":2},{"kind":"improvise","object":2}]}}),
        )],
    );
    assert_eq!(out["reason"], "tapSubstitute");
    assert_eq!(card(&out, 4)["zone"], "graveyard");
    assert_eq!(card(&out, 2)["status"]["tapped"], false);
    assert_eq!(out["events"], json!([]));
}

#[test]
fn illegal_last_target_prevents_gift_and_buyback() {
    let mut g = game(json!({"kind":"buyback","cost":{}}));
    spell(&mut g)["price23"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"gift","gift":"treasure",
        "linked":{"targets":["creature"]}}));
    let p =
        json!({"targets":[{"object":2}],"price23":{"take":[{"index":0},{"index":1,"player":1}]}});
    let leave =
        json!({"actor":0,"action":{"type":"move","object":2,"zone":"graveyard","player":0}});
    let out = applied(g, vec![cast(p), leave, pass(0), pass(1)]);
    assert_eq!(card(&out, 1)["zone"], "graveyard");
    assert!(!out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["token"] == true));
}

#[test]
fn generated_compleated_kicker_payments_feed_loyalty_sba() {
    for base in 1..=5 {
        for count in 0..=2 {
            let mut g = game(json!({"kind":"compleated","symbols":[0,0]}));
            let symbols: Vec<_> = (0..count).collect();
            g["objects"][0]["front"]["types"] = json!(["planeswalker"]);
            g["objects"][0]["front"]["loyalty"] = json!(base);
            spell(&mut g)["price23"]
                .as_array_mut()
                .unwrap()
                .push(json!({"kind":"kicker","cost":{"life":1}}));
            let p = json!({"payment":[2-count,0,0,0,0,0],"price23":{"take":[{"index":1}],"lifeSymbols":symbols}});
            let out = resolve(g, p);
            assert_eq!(life(&out), 19 - 2 * count);
            let zone = if base <= 2 * count {
                "graveyard"
            } else {
                "battlefield"
            };
            assert_eq!(card(&out, 1)["zone"], zone, "{base} {count}");
            assert_eq!(
                card(&out, 1)["status"]["loyalty"],
                (base - 2 * count).max(0)
            );
        }
    }
}

#[test]
fn permanent_gift_enters_tapped_and_doubles_at_trigger_resolution() {
    let mut g = game(json!({"kind":"gift","gift":"tappedFish"}));
    g["objects"][0]["front"]["types"] = json!(["artifact"]);
    g["players"][1]["doubleTokensOfType"] = json!("creature");
    let out = resolve(g, json!({"price23":{"take":[{"index":0,"player":1}]}}));
    assert_eq!(out["state"]["stack"][0]["spell"], false);
    let done = applied(out["state"].clone(), vec![pass(0), pass(1)]);
    assert_eq!(
        done["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["token"] == true
                && o["controller"] == 1
                && o["status"]["tapped"] == true
                && o["front"]["subtypes"] == json!(["Fish"]))
            .count(),
        2
    );
}

#[test]
fn generated_affinity_then_convoke_never_overpays_locked_cost() {
    for reductions in 0..=3 {
        for base in 0..=3 {
            let mut g = game(json!({"kind":"convoke"}));
            for _ in 0..reductions {
                spell(&mut g)["price23"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({"kind":"affinity","quality":{"type":"artifact"}}));
            }
            spell(&mut g)["cost"] = json!({"generic":base});
            let rest = (base - reductions - 1).max(0);
            let out = run(
                g,
                vec![cast(json!({"payment":[rest,0,0,0,0,0],
                "price23":{"substitute":[{"kind":"convoke","object":2}]}}))],
            );
            assert_eq!(
                out["status"],
                if base > reductions {
                    "applied"
                } else {
                    "illegal"
                }
            );
            assert_eq!(card(&out, 2)["status"]["tapped"], base > reductions);
            assert_eq!(mana(&out)[0], 4 - rest);
        }
    }
}
