use super::*;

#[test]
fn cascade_nested_proposal_targets_and_replicate_charges_are_real() {
    let mut cascade = spell(1, json!(["cascade"]));
    cascade["front"]["manaValue"] = json!(4);
    let mut hit = spell(2, json!([{"replicate":{"life":1}}]));
    hit["zone"] = json!("library");
    hit["front"]["spell"] = json!({"cost":{"generic":7},"minTargets":1,"maxTargets":1,"targetKind":"player","effects":[{"type":"change","kind":"gainLife","amount":3,"subject":{"target":0}}]});
    let s = run(&board(vec![cascade, hit]), json!([cast(1, json!({}))]));
    let mut finish = pass(1, json!([1]));
    finish["cast23"] = json!([{"targets":[{"player":1}],"cast23":[0]}]);
    let paid = run(&s, json!([pass(0, json!([])), finish]));
    assert_eq!(paid["players"][0]["life"], 19);
    let redirected = resolve(&paid, json!([1]));
    let gained = resolve(&redirected, json!([]));
    assert_eq!(gained["players"][0]["life"], 22);
    assert_eq!(resolve(&gained, json!([]))["players"][1]["life"], 23);
}

#[test]
fn generated_sba_deaths_and_casualty_feed_gravestorm_only_once() {
    for dead in 0..=2 {
        for paid in [true, false] {
            let mut cards = vec![
                spell(1, json!(["gravestorm",{"casualty":1}])),
                creature(2, json!([])),
            ];
            for i in 0..dead {
                let mut c = creature(i + 3, json!([]));
                c["front"]["toughness"] = json!(0);
                cards.push(c);
            }
            let mut action = cast(
                1,
                if paid {
                    json!({"cast23":[1],"specialObjects":[2]})
                } else {
                    json!({})
                },
            );
            // Two simultaneous deaths require graveyard order before APNAP
            // orders the two cast triggers from the paid spell.
            action["choices"] = json!(vec![0; usize::from(dead == 2) + usize::from(paid)]);
            let s = run(&board(cards), json!([action]));
            let s = resolve(&s, json!([]));
            let s = if paid {
                resolve(&resolve(&s, json!([])), json!([]))
            } else {
                s
            };
            assert_eq!(
                s["stack"].as_array().unwrap().len() as u64,
                1 + dead + u64::from(paid)
            );
            assert_eq!(s["cast23"]["casts"], 1);
        }
    }
}
