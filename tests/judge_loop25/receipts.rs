use super::*;

#[test]
fn nested_intervention_checks_the_sacrificed_commander_only_once() {
    let mut game = board();
    game["variant"] = json!("commander");
    game["objects"][1]["commander"] = json!(true);
    game["objects"][1]["front"] = json!({"name":"Leader","types":["creature"],
        "legendary":true,"power":2,"toughness":2,"abilities":[{"cost":{"sacrifice":true}}]});
    let segment = &drivers()[..3];
    for (answer, zone) in [(0, "graveyard"), (1, "command")] {
        let mut intervention = activate(1);
        intervention["choices"] = json!([answer]);
        let mut flat: Vec<_> = segment.iter().cycle().take(11).cloned().collect();
        flat.push(intervention.clone());
        let direct = run(&game, &flat, 4096);
        assert_eq!(direct["status"], "applied", "{direct}");
        let mut proposal = loop_cmd(json!({"type":"exact","rounds":2,
            "body":[{"times":2,"body":segment}],
            "responses":[{"type":"shorten","actor":1,"round":1,"index":5}],
            "intervention":intervention}));

        let out = run(&game, std::slice::from_ref(&proposal), 4096);

        assert_eq!(out["status"], "applied");
        assert_eq!(out["state"], direct["state"]);
        assert!(out["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["card"] == 2 && o["zone"] == zone));
        let choices: Vec<_> = out["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["event"] == "choice")
            .map(|e| &e["details"])
            .collect();
        assert_eq!(
            choices,
            [&json!({"rule":"903.9a","actor":1,"index":answer})]
        );

        proposal["choices"] = json!([1 - answer]);
        let conflict = run(&game, &[proposal], 4096);
        assert_eq!(conflict["reason"], "unusedChoices");
        assert_eq!(conflict["committed"], 0);
        assert_eq!(conflict["events"], json!([]));
        assert_eq!(conflict["state"], run(&game, &[], 4096)["state"]);
    }
}

#[test]
fn outside_search_rejects_both_witness_forms_before_private_options_escape() {
    let mut game = board();
    game["outsideCards"] =
        json!([{"owner":0,"card":21,"front":{"name":"Private","types":["land"]}}]);
    game["objects"][0]["front"]["abilities"][0]["effects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type":"lib22","instruction":{
            "kind":"searchOutside","subject":"controller","filter":"any"}}));
    let mut body = drivers()[..3].to_vec();
    let start = run(&game, &[], 4096);
    let prompt = run(&game, &body, 4096);
    assert_eq!(prompt["options"][1]["front"]["name"], "Private");
    let responses = json!([{"type":"accept","actor":1}]);
    for answer in [None, Some(0), Some(1)] {
        if let Some(pick) = answer {
            body[2]["choices"] = json!([pick]);
            let native = run(&game, &body, 4096);
            assert_eq!(native["status"], "applied");
            if pick == 0 {
                assert_eq!(native["state"], start["state"]);
            }
        }
        let cmd = loop_cmd(json!({"type":"exact","rounds":2,"body":body,"responses":responses}));
        let flat = json!({"version":8,"operation":"shortcut","state":game,
            "proposal":{"proposer":0,"rounds":2,"actions":body},"responses":responses});

        for out in [run(&game, &[cmd], 4096), invoke(&flat)] {
            assert_eq!(out["status"], "unsupported");
            assert_eq!(out["reason"], "unpredictableShortcut");
            assert_eq!(out["state"], start["state"]);
            assert_eq!(out["events"], json!([]));
            assert!(out.get("options").is_none());
            assert!(out.get("shown").is_none());
        }
    }
}
