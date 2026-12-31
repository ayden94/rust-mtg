use super::fixture::*;
use serde_json::json;

#[test]
fn impending_cannot_reference_missing_alternative() {
    let s = game(json!([hand(
        1,
        json!([{"kind":"impending","n":3,"alternative":1}])
    )]));

    let r = run(&s, json!([cast(json!({"alternative":1}))]));

    assert_eq!(r["status"], "invalidState");
    assert_eq!(r["reason"], "impendingAlternative");
}

#[test]
fn simultaneous_devour_tokens_cannot_eat_each_other() {
    let create = apply(json!([{"type":"token","subject":"controller","count":2,
        "face":{"types":["creature"],"toughness":1,"counter23":[{"kind":"devour","n":2}]}}]));

    let r = ok(&game(json!([])), json!([create]));

    assert_eq!(r["evaluated"].as_array().unwrap().len(), 2);
}

#[test]
fn generated_riot_modular_and_counter_replacement_cross_zero_toughness() {
    for base in 0..=2 {
        for accept in 0..=1 {
            for factor in 1..=3 {
                let mut a = hand(1, json!([{"kind":"modular","n":base},{"kind":"riot"}]));
                a["front"]["toughness"] = json!(0);
                let mut s = game(json!([a]));
                s["replacements"] = json!([{"id":5,"kind":"plus","rewrite":{"multiply":factor}}]);

                let r = ok(&s, json!([enter(&[accept])]));

                let n = (base + accept) * factor;
                if n == 0 {
                    assert_eq!(card(&r, 1)["zone"], "graveyard");
                } else {
                    assert_eq!(r["evaluated"][0]["front"]["toughness"], n);
                    assert_eq!(
                        r["evaluated"][0]["front"]["keywords"],
                        if accept == 0 {
                            json!(["haste"])
                        } else {
                            json!([])
                        }
                    );
                }
            }
        }
    }
}

#[test]
fn devour_then_missing_or_invalid_tribute_rolls_back_death_and_returns() {
    let s = game(json!([
        hand(
            1,
            json!([{"kind":"devour","n":1},{"kind":"tribute","n":2,"unpaid":[{"type":"change","subject":"controller","kind":"gainLife","amount":2}]}])
        ),
        permanent(2, json!([{"kind":"persist"}]))
    ]));
    let before = ok(&s, json!([]));
    for (answers, status) in [(vec![1], "choiceRequired"), (vec![1, 2], "illegal")] {
        let r = run(&s, json!([enter(&answers)]));

        assert_eq!(r["status"], status);
        assert_eq!(r["state"], before["state"]);
        assert_eq!(r["events"], json!([]));
    }
    let r = ok(
        &s,
        json!([enter(&[1, 0, 0]), pass(0), pass(1), pass(0), pass(1)]),
    );
    assert_eq!(r["state"]["players"][0]["life"], 22);
    assert_eq!(card(&r, 2)["status"]["minus"], 1);
}

#[test]
fn persist_does_not_follow_reexiled_card() {
    let s = game(json!([permanent(1, json!([{"kind":"persist"}]))]));
    let exile = apply(
        json!([{"type":"move","subject":{"object":100},"zone":"exile"},{"type":"move","subject":{"object":101},"zone":"graveyard"}]),
    );

    let r = ok(&s, json!([kill(1), exile, pass(0), pass(1)]));

    assert_eq!(card(&r, 1)["zone"], "graveyard");
    assert_eq!(card(&r, 1)["id"], 102);
}

#[test]
fn intervening_increment_fails_after_in_response_growth() {
    let mut a = hand(1, json!([]));
    a["front"]["spell"] = json!({"cost":{"generic":2}});
    let mut s = game(json!([a, permanent(2, json!([{"kind":"increment"}]))]));
    s["players"][0]["mana"] = json!([0, 0, 0, 0, 0, 2]);
    let grow = apply(json!([{"type":"change","subject":{"object":2},"kind":"plus","amount":1}]));

    let r = ok(
        &s,
        json!([
            cast(json!({"payment":[0,0,0,0,0,2]})),
            grow,
            pass(0),
            pass(1)
        ]),
    );

    assert_eq!(card(&r, 2)["status"]["plus"], 1);
    assert_eq!(card(&r, 1)["zone"], "stack");
}
