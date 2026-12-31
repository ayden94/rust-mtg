use super::*;

#[test]
fn new_main_sets_scheme_without_priority_and_all_schemes_wait_for_last_trigger() {
    let mut s = game();
    s["step"] = json!("draw");
    s["formats26"] = json!({"supplement":{"format":{"kind":"archenemy","archenemy":0,"deck":cards("scheme")},
        "scripts":[{"card":1,"event":[gain(2)]},{"card":2,"event":[gain(3)]}]}});
    let first = run(&s, json!([pass(0), pass(1)]), "applied");
    assert_eq!(first["state"]["step"], "precombatMain");
    assert_eq!(first["state"]["stack"][0]["source"], 11);
    let second = run(
        &first["state"],
        json!([
            apply(json!([effect(json!({"kind":"motion"}))])),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    assert_eq!(second["state"]["players"][0]["life"], 23);
    assert_eq!(
        view(&second["state"], 1)["exposed"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let pending = run(
        &second["state"],
        json!([pass(0), pass(1)]),
        "choiceRequired",
    );
    assert_eq!(pending["options"], json!([1, 2]));
    assert_eq!(pending["state"]["players"][0]["life"], 23);
    let mut complete = pass(1);
    complete["choices"] = json!([1]);
    let done = run(&pending["state"], json!([complete]), "applied");
    let deck = &done["state"]["formats26"]["supplement"]["format"]["deck"];
    assert_eq!(done["state"]["players"][0]["life"], 25);
    assert_eq!(deck[18]["id"], 2);
    assert_eq!(deck[19]["id"], 1);
    assert_eq!(view(&done["state"], 0)["exposed"], json!([]));
}

#[test]
fn ability_layer_uses_timestamps_and_only_exposed_text() {
    for (timestamp, expected) in [(3, json!([])), (5, json!(["flying"]))] {
        let mut s = planar();
        s["formats26"]["supplement"]["active"][0]["timestamp"] = json!(timestamp);
        s["formats26"]["supplement"]["scripts"][1]["text"] =
            json!({"continuous":[{"selector":"all","changes":[{"grant":"haste"}]}]});
        s["layers"] =
            json!([{"id":4,"timestamp":4,"selector":"all","changes":[{"remove":"flying"}]}]);
        let result = run(
            &s,
            json!([{"actor":0,"action":{"type":"check"}}]),
            "applied",
        );
        assert_eq!(result["evaluated"][0]["front"]["keywords"], expected);
        assert_eq!(
            view(&result["state"], 1),
            json!({"controller":0,"exposed":[{"name":"plane-1","cardType":"plane"}]})
        );
    }
}

#[test]
fn forged_source_or_external_trigger_override_is_not_a_checkpoint() {
    let mut s = planar();
    s["formats26"]["supplement"]["active"][0]["source"] = json!(1);
    assert_eq!(
        run(&s, json!([]), "invalidState")["reason"],
        "commandIdentity"
    );
    let mut s = planar();
    s["formats26"]["supplement"]["format"]["walkTrigger"] = json!(0);
    assert_eq!(
        run(&s, json!([]), "invalidState")["reason"],
        "planarCheckpoint"
    );
    let mut cmd = roll("planeswalker");
    cmd["action"]["sourceTriggerLive"] = json!(false);
    run(&planar(), json!([cmd]), "invalidRequest");
}
