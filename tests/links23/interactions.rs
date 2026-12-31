#[test]
fn stolen_hideaway_grants_inspection_without_revoking_the_first_viewer() {
    let g = game(vec![
        obj(1, "hand", creature(json!({"kind":"hideaway","count":1}))),
        obj(2, "library", json!({"name":"Secret"})),
    ]);
    let hidden = resolved(&g, movement(1, "battlefield"), &[]);
    let steal = step(
        0,
        json!({"type":"apply","effects":[{"type":"modify","subject":{"object":100},"change":{"control":1}}]}),
        &[],
    );
    let departed = run(
        &hidden["state"],
        vec![steal, movement(100, "graveyard")],
        "applied",
    );
    for viewer in [0, 1] {
        let view =
            cli(json!({"version":8,"operation":"view","viewer":viewer,"state":departed["state"]}));
        let card = view["view"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["zone"] == "exile")
            .unwrap();
        assert_eq!(card["front"]["name"], "Secret");
        assert_eq!(card["characteristics"]["name"], "");
    }
}

#[test]
fn malformed_hideaway_randomness_rolls_back_exile_and_disclosure() {
    let mut cards = vec![obj(
        1,
        "hand",
        creature(json!({"kind":"hideaway","count":3})),
    )];
    cards.extend((2..=4).map(|i| obj(i, "library", json!({"name":format!("card{i}")}))));
    let pending = run(
        &game(cards),
        vec![movement(1, "battlefield"), pass(0, &[])],
        "applied",
    );
    let mut finish = pass(1, &[0]);
    finish["links23Random"] = json!([[0, 0]]);
    let rejected = run(&pending["state"], vec![finish], "illegal");
    assert_eq!(rejected["state"], pending["state"]);
    assert_eq!(rejected["events"], json!([]));
}

#[test]
fn recover_reserves_colored_symbols_and_pays_the_chosen_generic_lane() {
    let mut g = game(vec![
        obj(
            1,
            "graveyard",
            creature(json!({"kind":"recover","required":[1,0,0,0,0,0],"generic":1,"life":2})),
        ),
        obj(
            2,
            "battlefield",
            json!({"types":["creature"],"toughness":1}),
        ),
    ]);
    g["players"][0]["mana"] = json!([1, 1, 1, 0, 0, 0]);
    let out = resolved(&g, movement(2, "graveyard"), &[1, 1]);
    assert_eq!(card(&out, 1)["zone"], "hand");
    assert_eq!(out["state"]["players"][0]["life"], 18);
    assert_eq!(
        out["state"]["players"][0]["mana"],
        json!([0, 1, 0, 0, 0, 0])
    );
}

#[test]
fn resolving_haunt_spell_exiles_only_its_graveyard_successor() {
    let g = game(vec![
        obj(
            1,
            "hand",
            json!({"types":["instant"],"spell":{"cost":{}},"links23":[{"kind":"haunt"}]}),
        ),
        obj(
            2,
            "battlefield",
            json!({"types":["creature"],"toughness":1}),
        ),
    ]);
    let cast = step(0, json!({"type":"cast","card":1,"proposal":{}}), &[]);
    let waiting = resolved(&g, cast, &[]);
    let grave = card(&waiting, 1)["id"].as_u64().unwrap();
    assert_eq!(card(&waiting, 1)["zone"], "graveyard");
    let legal = run(
        &waiting["state"],
        vec![pass(0, &[]), pass(1, &[])],
        "applied",
    );
    assert_eq!(
        card(&legal, 1)["status"]["links23"],
        json!({"kind":"haunted","host":2})
    );
    let relocated = run(
        &waiting["state"],
        vec![movement(grave, "hand"), pass(0, &[]), pass(1, &[])],
        "applied",
    );
    assert_eq!(card(&relocated, 1)["zone"], "hand");
}

#[test]
fn temporarily_losing_control_breaks_pair_even_if_control_returns_before_priority() {
    let g = game(vec![
        obj(1, "battlefield", creature(json!({"kind":"soulbond"}))),
        obj(2, "hand", json!({"types":["creature"],"toughness":1})),
    ]);
    let pair = resolved(&g, movement(2, "battlefield"), &[1]);
    for id in [1, 100] {
        let swap =
            |seat| json!({"type":"modify","subject":{"object":id},"change":{"control":seat}});
        let out = run(
            &pair["state"],
            vec![step(
                0,
                json!({"type":"apply","effects":[swap(1),swap(0)]}),
                &[],
            )],
            "applied",
        );
        assert!(card(&out, 1)["status"]["links23"].is_null());
        assert!(card(&out, 2)["status"]["links23"].is_null());
    }
}
