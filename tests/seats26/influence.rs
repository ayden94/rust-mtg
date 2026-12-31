use super::*;

fn passes() -> impl Iterator<Item = Value> {
    (0..5).map(|p| json!({"actor":p,"action":{"type":"pass"}}))
}

#[test]
fn fight_uses_spell_range_for_both_hits_but_each_fighter_for_lifelink() {
    let mut first = creature(1);
    first["front"]["keywords"] = json!(["lifelink"]);
    let mut second = creature(4);
    second["id"] = json!(2);
    second["card"] = json!(2);
    let mut game = table(5);
    game["objects"] = json!([first,second,{"id":3,"card":3,"owner":0,"zone":"hand",
        "front":{"types":["instant"],"spell":{"targetKind":"creature","minTargets":2,
        "maxTargets":2,"cost":{},"effects":[{"type":"fight","first":{"target":0},
        "second":{"target":1}}]}}}]);
    let mut actions = vec![json!({"actor":0,"action":{"type":"cast","card":3,
        "proposal":{"targets":[{"object":1},{"object":2}]}}})];
    actions.extend(passes());

    for left in 1..=2 {
        for right in 1..=2 {
            game["seats26"] = json!({"kind":"unequal","radii":[1,left,1,1,right]});

            let out = play(&game, json!(actions), "applied");

            assert_eq!(out["state"]["players"][0]["life"], 20);
            assert_eq!(out["state"]["players"][1]["life"], 22);
            for card in [1, 2] {
                assert!(out["state"]["objects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|o| o["card"] == card && o["zone"] == "graveyard"));
            }
        }
    }
    game["seats26"]["radii"][0] = json!(0);
    let rejected = play(&game, json!(actions), "illegal");
    assert_eq!(rejected["committed"], 0);
    assert_eq!(rejected["events"], json!([]));
}

#[test]
fn dethrone_counts_only_life_totals_in_the_attackers_range() {
    let mut game = table(5);
    game["step"] = json!("declareAttackers");
    game["objects"] = json!([creature(0)]);
    game["objects"][0]["front"]["battle23"] = json!(["dethrone"]);
    let mut actions = attack(0, 1);
    actions.as_array_mut().unwrap().extend(passes());
    for (radius, life, counters) in [(1, 30, 1), (2, 30, 0), (2, 20, 1)] {
        game["seats26"] = json!({"kind":"unequal","radii":[radius,1,2,1,1]});
        game["players"][2]["life"] = json!(life);

        let out = play(&game, actions.clone(), "applied");

        assert_eq!(out["state"]["objects"][0]["status"]["plus"], counters);
    }
}
