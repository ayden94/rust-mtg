fn equipment(kind: &str, doubled: bool) -> Value {
    let mut g = game(vec![obj(
        1,
        "hand",
        json!({"types":["artifact"],"subtypes":["Equipment"],"links23":[{"kind":kind}]}),
    )]);
    if doubled {
        g["players"][0]["doubleTokensOfType"] = json!("creature");
    }
    resolved(
        &g,
        movement(1, "battlefield"),
        if doubled { &[0] } else { &[] },
    )
}
#[test]
fn living_weapon_attaches_before_zero_toughness_actions() {
    let out = equipment("livingWeapon", false);
    assert!(out["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "attached" && e["details"]["host"] == 101));
    assert!(objects(&out).iter().all(|o| o["token"] != true));
    assert!(card(&out, 1)["status"]["attachedTo"].is_null());
}
#[test]
fn for_mirrodin_attaches_one_of_the_created_rebels() {
    for doubled in [false, true] {
        let out = equipment("forMirrodin", doubled);
        let rebels: Vec<_> = objects(&out)
            .iter()
            .filter(|o| o["token"] == true)
            .collect();
        assert_eq!(rebels.len(), if doubled { 2 } else { 1 });
        assert!(rebels
            .iter()
            .any(|o| o["id"] == card(&out, 1)["status"]["attachedTo"]));
        for r in rebels {
            assert_eq!(r["front"]["subtypes"], json!(["Rebel"]));
            assert_eq!(r["front"]["colors"], json!([3]));
            assert_eq!(r["front"]["power"], 2);
        }
    }
}
#[test]
fn job_select_attaches_a_colorless_one_one_hero() {
    let out = equipment("jobSelect", false);
    let hero = objects(&out)
        .iter()
        .find(|o| o["id"] == card(&out, 1)["status"]["attachedTo"])
        .unwrap();
    assert_eq!(hero["front"]["subtypes"], json!(["Hero"]));
    assert_eq!(hero["front"]["colors"], json!([]));
    assert_eq!(hero["front"]["toughness"], 1);
}

#[test]
fn soulbond_pairs_on_another_entry_and_unpairs_on_departure() {
    let g = game(vec![
        obj(1, "battlefield", creature(json!({"kind":"soulbond"}))),
        obj(2, "hand", json!({"types":["creature"],"toughness":1})),
    ]);
    let prompt = run(
        &g,
        vec![movement(2, "battlefield"), pass(0, &[]), pass(1, &[])],
        "choiceRequired",
    );
    assert!(card(&prompt, 1)["status"]["links23"].is_null());
    assert_eq!(prompt["state"]["stack"].as_array().unwrap().len(), 1);
    let out = run(&prompt["state"], vec![pass(1, &[1])], "applied");
    assert_eq!(card(&out, 1)["status"]["links23"]["partner"], 100);
    assert_eq!(card(&out, 2)["status"]["links23"]["partner"], 1);
    let left = run(&out["state"], vec![movement(100, "hand")], "applied");
    assert!(card(&left, 1)["status"]["links23"].is_null());
}

#[test]
fn bestow_pays_alternative_cost_and_reverts_without_changing_identity() {
    let mut g = game(vec![
        obj(
            1,
            "hand",
            json!({"types":["creature","enchantment"],"power":1,"toughness":1,"manaCost":{"generic":7},"links23":[{"kind":"bestow","cost":{"generic":1}}]}),
        ),
        obj(
            2,
            "battlefield",
            json!({"types":["creature"],"toughness":1}),
        ),
    ]);
    g["players"][0]["mana"] = json!([0, 0, 0, 0, 0, 1]);
    let cast = step(
        0,
        json!({"type":"cast","card":1,"proposal":{"bestow":true,"targets":[{"object":2}],"payment":[0,0,0,0,0,1]}}),
        &[],
    );
    let out = resolved(&g, cast.clone(), &[]);
    assert_eq!(card(&out, 1)["status"]["attachedTo"], 2);
    let id = card(&out, 1)["id"].clone();
    let detached = run(&out["state"], vec![movement(2, "exile")], "applied");
    assert_eq!(card(&detached, 1)["id"], id);
    assert!(card(&detached, 1)["status"]["bestowed"].is_null());
    let lost = run(
        &g,
        vec![cast, movement(2, "exile"), pass(0, &[]), pass(1, &[])],
        "applied",
    );
    assert_eq!(card(&lost, 1)["zone"], "battlefield");
    assert!(card(&lost, 1)["status"]["attachedTo"].is_null());
}

#[test]
fn exploit_can_sacrifice_itself_and_trigger_the_rider() {
    let g = game(vec![obj(
        1,
        "hand",
        creature(json!({"kind":"exploit","effects":[gain()]})),
    )]);
    let out = resolved(&g, movement(1, "battlefield"), &[1]);
    assert_eq!(card(&out, 1)["zone"], "graveyard");
    let rider = run(&out["state"], vec![pass(0, &[]), pass(1, &[])], "applied");
    assert_eq!(rider["state"]["players"][0]["life"], 22);
}

#[test]
fn afterlife_sba_death_creates_counted_flying_white_black_spirits() {
    for n in 1..=3 {
        let g = game(vec![obj(
            1,
            "battlefield",
            json!({"types":["creature"],"toughness":0,"links23":[{"kind":"afterlife","count":n}]}),
        )]);
        let out = resolved(&g, step(0, json!({"type":"check"}), &[]), &[]);
        let tokens: Vec<_> = objects(&out)
            .iter()
            .filter(|o| o["token"] == true)
            .collect();
        assert_eq!(tokens.len(), n);
        for o in tokens {
            let f = &o["front"];
            assert_eq!(f["subtypes"], json!(["Spirit"]));
            assert_eq!(f["keywords"], json!(["flying"]));
            assert_eq!(f["colors"], json!([0, 2]));
            assert_eq!(f["power"], 1);
            assert_eq!(f["toughness"], 1);
        }
    }
}
