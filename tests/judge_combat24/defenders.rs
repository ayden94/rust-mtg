use super::*;

#[test]
fn loyalty_uses_simultaneous_assignments_but_not_deathtouch() {
    let walker = json!({"id":3,"card":3,"zone":"battlefield","owner":1,"controller":1,"front":{"types":["planeswalker"]},"status":{"loyalty":4}});
    let g = state(
        "declareAttackers",
        vec![
            creature(1, 0, &["trampleOverPlaneswalkers", "deathtouch"]),
            creature(2, 0, &[]),
            walker,
        ],
    );
    let out = run(
        &g,
        vec![
            attack(&[1, 2], obj(3)),
            pass(0),
            pass(1),
            block(&[]),
            pass(0),
            pass(1),
        ],
    );
    let g = &out["state"];
    for paid in 0..=3 {
        let mut hits = vec![hit(2, obj(3), 3)];
        if paid > 0 {
            hits.push(hit(1, obj(3), paid));
        }
        if paid < 3 {
            hits.push(hit(1, player(1), 3 - paid));
        }
        let out = run(g, vec![assign(hits)]);
        if paid == 0 {
            assert_eq!(out["rule"], "702.19c", "{out}");
        } else {
            assert_eq!(out["status"], "applied", "{out}");
            assert_eq!(out["state"]["players"][1]["life"], 17 + paid);
            assert!(out["state"]["objects"]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["card"] == 3 && o["zone"] == "graveyard"));
        }
    }
}

#[test]
fn a_life_tax_can_be_declined_even_when_mandatory_attack_would_otherwise_be_feasible() {
    let mut a = creature(1, 0, &["mustAttack"]);
    a["front"]["combat24"] = json!({"attackLife":2});
    for life in 1..=3 {
        let mut g = state("declareAttackers", vec![a.clone()]);
        g["players"][0]["life"] = json!(life);
        let declined = run(&g, vec![attack(&[], player(1))]);
        assert_eq!(declined["status"], "applied");
        assert_eq!(declined["committed"], 1);
        assert_eq!(declined["state"]["players"][0]["life"], life);
        let out = run(&g, vec![attack(&[1], player(1))]);
        if life < 2 {
            assert_eq!(out["rule"], "119.4");
            assert_eq!(out["state"]["objects"][0]["status"]["tapped"], false);
        } else {
            assert_eq!(
                out["status"],
                if life == 2 { "gameOver" } else { "applied" },
                "{out}"
            );
            assert_eq!(out["state"]["players"][0]["lost"], life == 2);
            assert_eq!(out["state"]["players"][0]["life"], life - 2);
        }
    }
}

#[test]
fn failed_block_tax_can_retain_only_the_requested_independent_mana_activation() {
    let mut b = creature(2, 1, &[]);
    b["front"]["combat24"] = json!({"blockTax":2});
    let mut source = creature(3, 1, &[]);
    source["front"] = json!({"types":["land"],"manaLane":2});
    let mut g = state("declareBlockers", vec![creature(1, 0, &[]), b, source]);
    g["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}]});
    let mut attempt = block(&[(2, 1)]);
    attempt["action"]["combat24"] = json!({"manaSources":[3]});
    for keep in [false, true] {
        attempt["keepMana"] = if keep { json!([3]) } else { json!([]) };
        let out = run(&g, vec![attempt.clone()]);
        assert_eq!(out["rule"], "509.1f", "{out}");
        assert_eq!(out["state"]["combat"]["blocks"], json!([]));
        assert_eq!(out["state"]["objects"][2]["status"]["tapped"], keep);
        assert_eq!(out["state"]["players"][1]["mana"][2], u8::from(keep));
        assert_eq!(out["state"]["priority"], 0);
    }
}

#[test]
fn only_protector_can_block_a_siege_and_its_controller_never_takes_excess() {
    let siege = json!({"id":3,"card":3,"owner":0,"controller":0,"zone":"battlefield","front":{"types":["battle"],"subtypes":["Siege"]},"status":{"defense":3,"protector":1}});
    let mut a = creature(1, 0, &["trampleOverPlaneswalkers"]);
    a["front"]["power"] = json!(5);
    let g = state("declareAttackers", vec![a, creature(2, 1, &[]), siege]);
    let out = run(&g, vec![attack(&[1], obj(3)), pass(0), pass(1)]);
    let g = &out["state"];
    let mut wrong = block(&[(2, 1)]);
    wrong["actor"] = json!(0);
    assert_eq!(run(g, vec![wrong])["rule"], "802.4");
    let out = run(g, vec![block(&[(2, 1)]), pass(0), pass(1)]);
    assert_eq!(out["status"], "applied", "{out}");
    let g = &out["state"];
    let hits = vec![hit(1, obj(2), 3), hit(2, obj(1), 3)];
    for victim in [player(0), player(1), obj(3)] {
        let mut hits = hits.clone();
        hits.push(hit(1, victim.clone(), 2));
        let out = run(g, vec![assign(hits)]);
        if victim == obj(3) {
            assert_eq!(out["status"], "applied", "{out}");
            assert_eq!(out["state"]["players"][1]["life"], 20);
            assert!(
                out["state"]["objects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|o| o["card"] == 3)
                    .unwrap()["status"]["defense"]
                    == 1
            );
            let mut lethal = g.clone();
            lethal["objects"][2]["status"]["defense"] = json!(2);
            let stop = run(
                &lethal,
                vec![assign(vec![
                    hit(1, obj(2), 3),
                    hit(2, obj(1), 3),
                    hit(1, obj(3), 2),
                ])],
            );
            assert_eq!(stop["rule"], "310.12b");
            assert_eq!(stop["state"]["objects"][2]["status"]["defense"], 2);
        } else {
            assert_eq!(out["rule"], "510.1");
        }
    }
}

#[test]
fn former_walker_controller_gets_spill_but_former_battle_protector_does_not() {
    for walker in [false, true] {
        for change_control in [false, true] {
            let mut target = creature(3, 1, &[]);
            target["front"] = if walker {
                json!({"types":["planeswalker"]})
            } else {
                json!({"types":["battle"],"subtypes":["Siege"]})
            };
            target["status"] = if walker {
                json!({"loyalty":4})
            } else {
                json!({"defense":4,"protector":1})
            };
            if !walker {
                target["controller"] = json!(0);
            }
            let g = state(
                "declareAttackers",
                vec![creature(1, 0, &["trampleOverPlaneswalkers"]), target],
            );
            let leave = if change_control {
                json!({"type":"apply","effects":[{"type":"modify","subject":{"object":3},"change":{"control":if walker {0} else {1}}}]})
            } else {
                json!({"type":"move","object":3,"player":1,"zone":"exile"})
            };
            let out = run(
                &g,
                vec![
                    attack(&[1], obj(3)),
                    cmd(0, leave),
                    pass(0),
                    pass(1),
                    block(&[]),
                    pass(0),
                    pass(1),
                ],
            );
            assert_eq!(out["status"], "applied", "{out}");
            let g = &out["state"];
            let spill = run(g, vec![assign(vec![hit(1, player(1), 3)])]);
            if walker {
                assert_eq!(spill["state"]["players"][1]["life"], 17, "{spill}");
            } else {
                assert_eq!(spill["rule"], "510.1", "{spill}");
                assert_eq!(run(g, vec![assign(vec![])])["status"], "applied");
            }
        }
    }
}
