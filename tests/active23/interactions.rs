fn leave(id: u64) -> Value {
    json!({"actor":0,"action":{"type":"move","object":id,"zone":"exile","player":0}})
}

#[test]
fn designation_layers_reapply_after_keyword_resolution() {
    for (profile, proposal, marker) in [
        (json!("station"), tap(), json!({"chargeAtLeast":2})),
        (json!("levelUp"), json!({}), json!({"levelAtLeast":1})),
        (json!({"saddle":2}), tap(), json!("saddled")),
    ] {
        let mut s = state("battlefield", profile);
        s["layers"] = json!([{"id":20,"timestamp":1,"source":1,"selector":{"active23":marker},"changes":[{"set":{"power":5,"toughness":6}}]}]);
        let out = resolve(&s, proposal, json!([]));
        assert_eq!(out["evaluated"][0]["front"]["power"], 5);
        assert_eq!(out["evaluated"][1]["front"]["power"], 2);
    }
}

#[test]
fn malformed_history_cannot_redirect_an_unrelated_spell() {
    let mut s = state("hand", json!("cycling"));
    s["objects"][0]["status"] = json!({"active23":{"beamed":true}});
    let out = run(&s, json!([]), "invalidState");
    assert_eq!(out["reason"], "keywordHistory");
}

#[test]
fn keyword_mana_payment_and_timing_are_enforced_before_costs() {
    let mut s = state("battlefield", json!("outlast"));
    s["objects"][0]["front"]["abilities"][0]["cost"] = json!({"generic":1});
    s["objects"][1]["front"]["manaLane"] = json!(3);
    s["objects"][1]["status"]["sick"] = json!(false);
    let denied = run(&s, json!([activate(json!({"manaSources":[2]}))]), "illegal");
    assert_eq!(denied["reason"], "manaPayment");
    assert_eq!(card(&denied, 2)["status"]["tapped"], false);
    assert_eq!(denied["events"], json!([]));
    let paid = json!({"manaSources":[2],"payment":[0,0,0,1,0,0]});
    let out = resolve(&s, paid.clone(), json!([]));
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
    assert_eq!(card(&out, 1)["status"]["plus"], 1);
    s["step"] = json!("upkeep");
    assert_eq!(
        run(&s, json!([activate(paid)]), "illegal")["reason"],
        "timing"
    );
}

#[test]
fn generated_crew_sums_signed_power_and_settles_zero_toughness() {
    for power in [-3, -1, 0, 2, i64::MAX] {
        for threshold in [1, 3] {
            for toughness in [0, 2] {
                let mut s = vehicle(threshold);
                s["objects"][0]["front"]["toughness"] = json!(toughness);
                s["objects"].as_array_mut().unwrap().push(json!({"id":6,"card":6,"owner":0,"controller":0,
                    "zone":"battlefield","front":{"types":["creature"],"power":power,"toughness":1}}));
                let proposal = json!({"active23":{"tap":[2,6]}});
                if i128::from(power) + 2 < i128::from(threshold) {
                    let denied = run(&s, json!([activate(proposal)]), "illegal");
                    assert_eq!(denied["reason"], "insufficientPower");
                    assert_eq!(denied["events"], json!([]));
                    assert_eq!(card(&denied, 2)["status"]["tapped"], false);
                } else {
                    let out = resolve(&s, proposal, json!([]));
                    assert_eq!(card(&out, 6)["status"]["tapped"], true);
                    assert_eq!(
                        card(&out, 1)["zone"],
                        if toughness == 0 {
                            "graveyard"
                        } else {
                            "battlefield"
                        }
                    );
                }
            }
        }
    }
}

#[test]
fn generated_reinforce_and_scavenge_apply_replacements_before_counter_sba() {
    for (zone, profile) in [
        ("hand", json!({"reinforce":3})),
        ("graveyard", json!("scavenge")),
    ] {
        for multiplier in [1, 2, 3] {
            for minus in 0..=2 {
                let mut s = state(zone, profile.clone());
                s["objects"][1]["status"]["minus"] = json!(minus);
                s["replacements"] =
                    json!([{"id":42,"kind":"plus","rewrite":{"multiply":multiplier},"once":true}]);
                let out = resolve(&s, target(), json!([]));
                assert_eq!(card(&out, 2)["status"]["plus"], 3 * multiplier - minus);
                assert_eq!(card(&out, 2)["status"]["minus"], 0);
                assert_eq!(out["state"]["replacements"], json!([]));
            }
        }
    }
}

#[test]
fn typecycling_trigger_and_search_replay_do_not_duplicate_payment() {
    let mut s = state("hand", json!({"typecycling":[{"type":"land"}]}));
    s["objects"][0]["front"]["triggers"] =
        json!([{"event":"cycled","itself":true,"effects":[gain()]}]);
    let first = run(
        &s,
        json!([activate(search()), pass(0), pass(1), pass(0)]),
        "applied",
    );
    assert_eq!(first["state"]["players"][0]["life"], 22);
    let pending = run(&first["state"], json!([pass(1)]), "choiceRequired");
    assert_eq!(pending["rule"], "701.23b");
    assert_eq!(pending["options"], json!([null, 4]));
    assert_eq!(pending["state"], first["state"]);
    assert_eq!(pending["events"], json!([]));
    let mut answer = pass(1);
    answer["choices"] = json!([1]);
    let out = run(&pending["state"], json!([answer]), "applied");
    assert_eq!(card(&out, 4)["zone"], "hand");
    assert_eq!(out["state"]["players"][0]["draws"], 0);
    s["players"][0]["cantCycle"] = json!(true);
    assert_eq!(
        run(&s, json!([activate(search())]), "illegal")["reason"],
        "cantCycle"
    );
}

#[test]
fn cycle_or_discard_fires_once_even_with_library_replacement() {
    let mut s = state("hand", json!("cycling"));
    s["players"][0]["discardToLibrary"] = json!({"reveal":true});
    s["objects"][1]["front"]["triggers"] =
        json!([{"event":"cycledOrDiscarded","effects":[gain()]}]);
    let out = run(
        &s,
        json!([activate(json!({})), pass(0), pass(1), pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(out["state"]["players"][0]["life"], 22);
    assert_eq!(card(&out, 1)["zone"], "hand");
    assert_eq!(out["state"]["stack"], json!([]));
}

#[test]
fn countering_beam_still_exiles_and_prohibited_return_reverses_life() {
    let (mut s, cast) = beam();
    let counter = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"counter","subject":{"object":100}}]}});
    let out = run(&s, json!([cast, counter]), "applied");
    assert_eq!(card(&out, 1)["zone"], "exile");
    assert_eq!(out["state"]["players"][0]["life"], 19);
    s["objects"][1]["front"]["keywords"] = json!(["cantBeBeamedUp"]);
    let denied = run(&s, json!([cast]), "illegal");
    assert_eq!(denied["rule"], "702.196b");
    assert_eq!(denied["events"], json!([]));
    assert_eq!(denied["state"]["players"][0]["life"], 20);
    assert_eq!(card(&denied, 1)["zone"], "graveyard");
}

#[test]
fn station_uses_last_power_when_contributor_leaves() {
    let mut s = state("battlefield", json!("station"));
    s["layers"] = json!([{"id":10,"timestamp":1,"selector":{"tapped":true},"changes":[{"adjust":{"power":3,"toughness":0}}]}]);
    let out = run(
        &s,
        json!([activate(tap()), leave(2), pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(card(&out, 1)["status"]["counter23"]["charge"], 5);
    assert!(card(&out, 1)["status"]["active23"]["charge"].is_null());
}

#[test]
fn assisting_cannot_double_spend_or_ignore_crew_prohibitions() {
    for members in [json!([1]), json!([2, 2]), json!([2])] {
        let mut s = vehicle(1);
        if members == json!([2]) {
            s["objects"][1]["front"]["keywords"] = json!(["cantCrew"])
        }
        let out = run(
            &s,
            json!([activate(json!({"active23":{"tap":members}}))]),
            "illegal",
        );
        assert_eq!(out["committed"], 0);
        assert_eq!(out["events"], json!([]));
        assert_eq!(card(&out, 2)["status"]["tapped"], false);
    }
}

#[test]
fn countered_exhaust_remains_spent_but_blink_renews_it() {
    let mut s = state("battlefield", json!("exhaust"));
    s["objects"][0]["front"]["abilities"][0]["effects"] = json!([gain()]);
    let counter = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"counterAbility","source":1,"index":0}]}});
    let out = run(
        &s,
        json!([activate(json!({})), counter, activate(json!({}))]),
        "illegal",
    );
    assert_eq!(out["reason"], "alreadyExhausted");
    let blink = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"blink","subject":{"object":1}}]}});
    let mut activation = activate(json!({}));
    activation["action"]["source"] = json!(101);
    let after = run(
        &out["state"],
        json!([blink, activation, pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(after["state"]["players"][0]["life"], 22);
}
