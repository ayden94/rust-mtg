#[path = "seats26/influence.rs"]
mod influence;
#[path = "seats26/melee.rs"]
mod melee;
mod ruling;
use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn play(game: &Value, actions: Value, status: &str) -> Value {
    let mut process = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = json!({"version":8,"operation":"adjudicate","state":game,"actions":actions});
    serde_json::to_writer(process.stdin.take().unwrap(), &input).unwrap();
    let output = process.wait_with_output().unwrap();
    let response = ruling::response(&output.stdout);
    assert_eq!(response["status"], status, "{response}");
    assert_eq!(
        output.status.code(),
        Some(i32::from(matches!(
            status,
            "illegal" | "invalidState" | "invalidRequest"
        )))
    );
    response
}

fn table(n: usize) -> Value {
    json!({"players":vec![json!({"life":20});n],"active":0,"priority":0,"turn":2,"nextId":50,"objects":[]})
}

fn emperor() -> Value {
    let mut game = table(6);
    game["variant"] = json!("teams");
    game["active"] = json!(1);
    game["priority"] = json!(1);
    game["seats26"] = json!({"kind":"emperor","emperors":[1,4]});
    for i in 0..6 {
        game["players"][i]["team"] = json!(i / 3)
    }
    game
}

fn creature(seat: usize) -> Value {
    json!({"id":1,"card":1,"owner":seat,"controller":seat,"zone":"battlefield",
        "front":{"types":["creature"],"power":2,"toughness":2}})
}

fn attack(actor: usize, defender: usize) -> Value {
    json!([{"actor":actor,"action":{"type":"attack","attacks":[{"attacker":1,"defender":{"player":defender}}]}}])
}

#[test]
fn unequal_reach_filters_each_damage_packet_before_simultaneous_loss() {
    for n in 3..=9 {
        let mut game = table(n);
        let radii: Vec<_> = (0..n).map(|i| i % 4).collect();
        game["seats26"] = json!({"kind":"unequal","radii":radii});
        for (actor, &radius) in radii.iter().enumerate() {
            let effects: Vec<_> = (0..n)
                .filter(|&i| i != actor)
                .map(
                    |i| json!({"type":"change","kind":"damage","subject":{"player":i},"amount":20}),
                )
                .collect();
            let all = radius >= n / 2;
            let result = play(
                &game,
                json!([{"actor":actor,"action":{"type":"apply","effects":effects}}]),
                if all { "gameOver" } else { "applied" },
            );
            let mut expected = vec![false; n];
            for step in 1..=radius {
                expected[(actor + step) % n] = true;
                expected[(actor + n - step) % n] = true;
            }
            expected[actor] = false;
            for (i, lost) in expected.iter().enumerate() {
                assert_eq!(
                    result["state"]["players"][i]["lost"], *lost,
                    "{n}/{actor}/{i}"
                );
            }
        }
    }
}

#[test]
fn emperor_deployment_taps_then_resolves_as_a_reversible_control_layer() {
    let mut game = emperor();
    game["objects"] = json!([creature(1)]);
    let deploy = json!({"actor":1,"action":{"type":"activate","source":1,"ability":0,
        "proposal":{"targets":[{"player":2}]}}});
    let mut commands = vec![deploy];
    commands.extend([1, 2, 3, 4, 5, 0].map(|p| json!({"actor":p,"action":{"type":"pass"}})));
    let result = play(&game, json!(commands), "applied");
    assert_eq!(
        result["state"]["seats26"]["radii"],
        json!([1, 2, 1, 1, 2, 1])
    );
    assert_eq!(result["evaluated"][0]["controller"], 2);
    assert_eq!(result["evaluated"][0]["status"]["tapped"], true);
    assert_eq!(result["evaluated"][0]["status"]["sick"], true);
    let left = play(
        &result["state"],
        json!([{"actor":2,"action":{"type":"concede"}}]),
        "applied",
    );
    assert_eq!(left["evaluated"][0]["controller"], 1);
    assert_eq!(left["state"]["players"][1]["lost"], false);
}

#[test]
fn emperor_cannot_deploy_to_opponent_or_attack_a_distant_general() {
    let mut game = emperor();
    game["objects"] = json!([creature(1)]);
    let rejected = play(
        &game,
        json!([{"actor":1,"action":{"type":"activate","source":1,"ability":0,
        "proposal":{"targets":[{"player":3}]}}}]),
        "illegal",
    );
    assert_eq!(rejected["rule"], "601.2c");
    assert_eq!(rejected["state"]["objects"][0]["status"]["tapped"], false);
    game["step"] = json!("declareAttackers");
    let blocked = play(&game, attack(1, 3), "illegal");
    assert_eq!(blocked["rule"], "809.3c");
    game["players"][2]["lost"] = json!(true);
    game["rangeSeats"] = json!([0, 1, 3, 4, 5]);
    let legal = play(&game, attack(1, 3), "applied");
    assert_eq!(
        legal["state"]["combat"]["attacks"][0]["defender"],
        json!({"player":3})
    );
}

#[test]
fn emperor_sba_loss_propagates_to_generals_even_after_a_prior_departure() {
    let mut game = emperor();
    game["players"][0]["lost"] = json!(true);
    game["players"][4]["poison"] = json!(10);
    let result = play(
        &game,
        json!([{"actor":1,"action":{"type":"check"}}]),
        "gameOver",
    );
    assert_eq!(result["state"]["outcome"], json!({"winners":[0,1,2]}));
    for i in 3..6 {
        assert_eq!(result["state"]["players"][i]["lost"], true)
    }
}

#[test]
fn local_trigger_asks_for_a_target_without_committing_speculative_deaths() {
    let mut game = table(5);
    game["seats26"] = json!({"kind":"unequal","radii":[2,1,0,1,1]});
    game["objects"] = json!([creature(2),{"id":2,"card":2,"owner":0,"controller":0,
        "zone":"battlefield","front":{"triggers":[{"event":"dies","target":"opponent","effects":[]}]}},
        {"id":3,"card":3,"owner":4,"controller":4,"zone":"battlefield",
        "front":{"triggers":[{"event":"dies","effects":[]}]}}]);
    let mut actions = json!([{"actor":0,"action":{"type":"apply","effects":[
        {"type":"change","kind":"damage","subject":{"object":1},"amount":2}]}}]);
    let prompt = play(&game, actions.clone(), "choiceRequired");
    assert_eq!(prompt["actor"], 0);
    assert_eq!(
        prompt["options"],
        json!([{"player":1},{"player":2},{"player":3},{"player":4}])
    );
    assert_eq!(prompt["state"]["objects"][0]["zone"], "battlefield");
    assert_eq!(prompt["events"], json!([]));
    actions[0]["choices"] = json!([2]);
    let replay = play(&prompt["state"], actions, "applied");
    assert_eq!(replay["state"]["stack"].as_array().unwrap().len(), 1);
    assert_eq!(
        replay["state"]["stack"][0]["targets"],
        json!([{"player":3}])
    );
}

#[test]
fn invalid_profiles_reject_before_execution() {
    let mut game = emperor();
    for profile in [
        json!({"kind":"emperor","emperors":[0,3]}),
        json!({"kind":"emperor","emperors":[1,4],"radii":[2,2,2,2,2,2]}),
        json!({"kind":"unequal","radii":[1,1]}),
    ] {
        game["seats26"] = profile;
        let result = play(&game, json!([]), "invalidState");
        assert!(result.get("state").is_none());
    }
}

#[test]
fn a_generals_draw_includes_the_whole_team_when_it_reaches_the_emperor() {
    let game = emperor();
    let result = play(
        &game,
        json!([{"actor":2,"action":{"type":"apply","effects":[{"type":"drawGame"}]}}]),
        "gameOver",
    );
    let players = result["state"]["players"].as_array().unwrap();
    let drawn: Vec<_> = players
        .iter()
        .enumerate()
        .filter_map(|(i, p)| (p["drewGame"] == true).then_some(i))
        .collect();
    assert_eq!(drawn, [0, 1, 2, 3]);
    assert_eq!(result["state"]["outcome"], json!({"winners":[3,4,5]}));
}

#[test]
fn asymmetric_world_and_static_effects_ignore_unreachable_permanents() {
    let mut game = table(5);
    game["seats26"] = json!({"kind":"unequal","radii":[1,1,2,1,1]});
    game["objects"] = json!([
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield","front":{"world":true},"status":{"timestamp":1}},
        {"id":2,"card":2,"owner":2,"controller":2,"zone":"battlefield","front":{"world":true},"status":{"timestamp":2}},
        {"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield","front":{"types":["creature"],"toughness":2}},
        {"id":4,"card":4,"owner":2,"controller":2,"zone":"battlefield","front":{"types":["creature"],"toughness":2}}
    ]);
    game["layers"] = json!([{"source":1,"id":9,"timestamp":3,"selector":{"type":"creature"},
        "changes":[{"adjust":{"power":0,"toughness":-2}}]}]);
    let result = play(
        &game,
        json!([{"actor":0,"action":{"type":"check"}}]),
        "applied",
    );
    let remaining: Vec<_> = result["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].clone())
        .collect();
    assert_eq!(remaining, json!([1, 2, 4]).as_array().unwrap().clone());
}

#[test]
fn damage_observer_must_reach_the_player_as_well_as_the_source() {
    let mut game = table(5);
    game["seats26"] = json!({"kind":"unequal","radii":[1,1,0,0,0]});
    game["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":0,
        "zone":"battlefield","front":{"triggers":[{"event":"damage","effects":[]}]}}]);
    for (recipient, count) in [(0, 1), (2, 0)] {
        let result = play(
            &game,
            json!([{"actor":1,"action":{"type":"apply","effects":[
            {"type":"change","subject":{"player":recipient},"kind":"damage","amount":3}]}}]),
            "applied",
        );
        assert_eq!(result["state"]["players"][recipient]["life"], 17);
        assert_eq!(result["state"]["stack"].as_array().unwrap().len(), count);
    }
}
