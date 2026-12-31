use super::*;

fn on_tap(attacker: Value, change: Value) -> Value {
    let mut game = state("declareAttackers", vec![attacker]);
    game["layers"] = json!([{"id":2,"timestamp":2,"selector":{"tapped":true},"changes":[change]}]);
    game
}

#[test]
fn attack_locks_life_cost_only_if_it_survives_tapping() {
    for vigilant in [false, true] {
        let mut a = creature(1, 0, if vigilant { &["vigilance"] } else { &[] });
        a["front"]["combat24"] = json!({"attackLife":3});
        let mut game = on_tap(a, json!("loseAbilities"));
        game["players"][0]["life"] = json!(3);

        let out = run(&game, vec![attack(&[1], player(1))]);

        assert_eq!(out["status"], if vigilant { "gameOver" } else { "applied" });
        assert_eq!(
            out["state"]["players"][0]["life"],
            if vigilant { 0 } else { 3 }
        );
        if !vigilant {
            assert_eq!(out["state"]["objects"][0]["status"]["tapped"], true);
        }
    }
}

#[test]
fn attack_pays_new_tax_after_tapping_or_rolls_back() {
    let mut game = on_tap(
        creature(1, 0, &[]),
        json!({"replaceText":{"combat24":{"attackTax":1}}}),
    );
    for mana in [0, 1] {
        game["players"][0]["mana"] = json!([mana, 0, 0, 0, 0, 0]);

        let out = run(&game, vec![attack(&[1], player(1))]);

        assert_eq!(out["committed"], mana);
        assert_eq!(out["state"]["players"][0]["mana"][0], 0);
        assert_eq!(out["state"]["objects"][0]["status"]["tapped"], mana == 1);
        if mana == 0 {
            assert_eq!(out["reason"], "declarationPayment");
            assert_eq!(out["events"], json!([]));
        }
    }
}

#[test]
fn attack_cannot_choose_optional_costs_removed_by_tapping() {
    let mut a = creature(1, 0, &["exertOnAttack"]);
    a["front"]["battle23"] = json!(["enlist"]);
    let mut game = on_tap(a, json!("loseAbilities"));
    game["objects"]
        .as_array_mut()
        .unwrap()
        .push(creature(3, 0, &[]));
    for (key, choice, reason) in [
        ("exert", json!(true), "noExertOption"),
        ("battle23", json!({"enlist":[3]}), "enlistCount"),
    ] {
        let mut request = attack(&[1], player(1));
        request["action"]["attacks"][0][key] = choice;

        let out = run(&game, vec![request]);

        assert_eq!(out["reason"], reason);
        assert_eq!(out["committed"], 0);
        assert_eq!(out["events"], json!([]));
    }
}

#[test]
fn losing_a_type_granting_source_preserves_former_walker_damage_on_replay() {
    let mut game = state(
        "declareAttackers",
        vec![
            creature(1, 0, &["trampleOverPlaneswalkers"]),
            json!({"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield",
                "front":{"types":["artifact"]},"status":{"loyalty":4}}),
            json!({"id":4,"card":4,"owner":1,"controller":1,"zone":"battlefield",
                "front":{"types":["enchantment"]}}),
        ],
    );
    game["layers"] = json!([{"id":5,"timestamp":5,"source":4,"selector":{"object":3},
        "changes":[{"addType":"planeswalker"}]}]);
    let out = run(
        &game,
        vec![
            attack(&[1], obj(3)),
            cmd(
                0,
                json!({"type":"move","object":4,"player":1,"zone":"graveyard"}),
            ),
            pass(0),
            pass(1),
            block(&[]),
            pass(0),
            pass(1),
        ],
    );
    assert_eq!(out["status"], "applied");
    let checkpoint = &out["state"];

    let spill = run(checkpoint, vec![assign(vec![hit(1, player(1), 3)])]);

    assert_eq!(spill["status"], "applied");
    assert_eq!(spill["state"]["players"][1]["life"], 17);
    assert_eq!(
        run(checkpoint, vec![assign(vec![])])["reason"],
        "assignedPower"
    );
}

#[test]
fn attack_restriction_accepts_only_permanent_types_even_without_attackers() {
    for kind in [
        "instant",
        "sorcery",
        "kindred",
        "conspiracy",
        "artifact",
        "battle",
        "creature",
        "enchantment",
        "land",
        "planeswalker",
    ] {
        let mut a = creature(1, 0, &[]);
        a["front"]["combat24"] = json!({"attackRequiresControl":kind});
        let game = state("declareAttackers", vec![a]);

        let out = run(&game, vec![attack(&[], player(1))]);

        match kind {
            "instant" | "sorcery" | "kindred" | "conspiracy" => {
                assert_eq!(out["status"], "invalidRequest", "{kind}");
            }
            _ => assert_eq!(out["status"], "applied", "{kind}"),
        }
    }
}
