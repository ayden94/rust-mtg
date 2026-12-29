mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(request: Value, code: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let response = ruling::response(&output.stdout);
    assert_eq!(output.status.code(), Some(code), "{response}");
    assert_eq!(response["version"], 8);
    response
}

fn table(n: usize) -> Value {
    json!({"players":vec![json!({"life":20});n],"active":0,"priority":0,"turn":2,
        "range":1,"nextId":10,"objects":[]})
}

fn ask(game: &Value, question: Value) -> Value {
    run(
        json!({"version":8,"operation":"range","state":game,"question":question}),
        0,
    )
}

fn play(game: &Value, actions: Value, code: i32) -> Value {
    run(
        json!({"version":8,"operation":"adjudicate","state":game,"actions":actions}),
        code,
    )
}

#[test]
fn range_wraps_and_keeps_active_order_without_double_counting() {
    let mut game = table(6);
    game["active"] = json!(4);
    let question = json!({"kind":"affected","controller":0});

    for (radius, expected) in [
        (json!(0), json!([0])),
        (json!(1), json!([5, 0, 1])),
        (json!(2), json!([4, 5, 0, 1, 2])),
        (json!(3), json!([4, 5, 0, 1, 2, 3])),
        (json!(255), json!([4, 5, 0, 1, 2, 3])),
        (Value::Null, json!([4, 5, 0, 1, 2, 3])),
    ] {
        game["range"] = radius;
        let answer = ask(&game, question.clone());

        assert_eq!(answer["players"], expected);
    }
}

#[test]
fn concession_leaves_a_gap_until_the_next_turn_even_when_untap_is_skipped() {
    let mut game = table(5);
    game["step"] = json!("cleanup");
    game["skipSteps"] = json!(["untap"]);
    let question = json!({"kind":"affected","controller":0});

    let left = play(&game, json!([{"actor":1,"action":{"type":"concede"}}]), 0);
    let next = play(
        &left["state"],
        json!([{"actor":0,"action":{"type":"cleanup","discard":[]}}]),
        0,
    );

    assert_eq!(left["state"]["players"][1]["lost"], true);
    assert_eq!(
        ask(&left["state"], question.clone())["players"],
        json!([0, 4])
    );
    assert_eq!(next["state"]["turn"], 3);
    assert_eq!(next["state"]["active"], 2);
    assert_eq!(ask(&next["state"], question)["players"], json!([2, 4, 0]));
}

#[test]
fn ring_rejects_reordering_duplicates_missing_live_seats_and_unknown_seats() {
    for ring in [
        json!([0, 2, 1, 3]),
        json!([0, 1, 1, 3]),
        json!([0, 1, 2]),
        json!([0, 1, 2, 4]),
    ] {
        let mut game = table(4);
        game["rangeSeats"] = ring;

        let result = play(&game, json!([]), 1);

        assert_eq!(result["status"], "invalidState");
        assert_eq!(result["reason"], "rangeSeats");
    }
}

#[test]
fn departed_player_still_occupies_a_seat_but_cannot_be_chosen() {
    let mut game = table(6);
    game["players"][1]["lost"] = json!(true);
    game["players"][3]["lost"] = json!(true);
    game["rangeSeats"] = json!([4, 5, 0, 1, 2]);

    let gone = ask(
        &game,
        json!({"kind":"choose","actor":0,"subject":{"player":1}}),
    );
    let neighbors = ask(&game, json!({"kind":"affected","controller":2}));

    assert_eq!(gone["allowed"], false);
    assert_eq!(neighbors["players"], json!([2, 4]));
}

#[test]
fn target_uses_current_controller_and_intersects_the_choosers_range() {
    let mut game = table(5);
    game["objects"] = json!([{"id":1,"card":1,"owner":2,"controller":4,
        "zone":"battlefield","front":{"types":["artifact"]}}]);
    let mut question = json!({"kind":"target","controller":0,"subject":{"object":1}});

    let alone = ask(&game, question.clone());
    question["chooser"] = json!(1);
    let delegated = ask(&game, question);

    assert_eq!(alone["allowed"], true);
    assert_eq!(delegated["allowed"], false);
    assert_eq!(delegated["rule"], "801.5a");
}

#[test]
fn activation_uses_the_controller_but_graveyard_card_range_uses_the_owner() {
    let mut game = table(5);
    game["objects"] = json!([
        {"id":1,"card":1,"owner":1,"controller":2,"zone":"battlefield","front":{}},
        {"id":2,"card":2,"owner":1,"zone":"graveyard","front":{}}
    ]);

    let activation = ask(&game, json!({"kind":"activate","actor":0,"object":1}));
    let card = ask(
        &game,
        json!({"kind":"target","controller":0,"subject":{"object":2}}),
    );

    assert_eq!(activation["allowed"], false);
    assert_eq!(card["allowed"], true);
}

#[test]
fn distant_battle_requires_protector_and_local_protection_suffices() {
    let mut game = table(5);
    game["objects"] = json!([{"id":1,"card":1,"owner":2,"controller":2,
        "zone":"battlefield","front":{"types":["battle"]}}]);
    let mut question = json!({"kind":"influence","actor":0,"subject":{"object":1}});

    let unknown = ask(&game, question.clone());
    question["subject"] = json!({"battle":{"object":1,"protector":4}});
    let known = ask(&game, question);

    assert_eq!(unknown["status"], "unsupported");
    assert_eq!(unknown["rule"], "801.2d");
    assert_eq!(known["allowed"], true);
}

#[test]
fn chooser_falls_back_to_nearest_left_but_mode_references_need_not_be_local() {
    let game = table(7);
    let choices = json!({"kind":"choosers","controller":5,"eligible":[2,1,0]});
    let mode = json!({"kind":"mode","actor":0,"reference":{"player":5}});
    let pick = json!({"kind":"choose","actor":0,"subject":{"player":5}});

    let delegated = ask(&game, choices);
    let option = ask(&game, mode);
    let player = ask(&game, pick);

    assert_eq!(delegated["players"], json!([0]));
    assert_eq!(option["referenceInRange"], false);
    assert_eq!(option["allowed"], true);
    assert_eq!(player["allowed"], false);
}

#[test]
fn trigger_and_prevention_distinguish_an_event_from_its_local_recipient() {
    let mut game = table(5);
    game["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":2,
        "zone":"battlefield","front":{"types":["artifact"]}}]);
    let trigger =
        json!({"kind":"trigger","controller":0,"participants":[{"player":1},{"object":1}]});
    let prevent = |specified| {
        ask(
            &game,
            json!({"kind":"prevent","controller":0,"source":1,
                "recipient":{"player":1},"specified":specified}),
        )
    };

    let observed = ask(&game, trigger);

    assert_eq!(observed["allowed"], false);
    assert_eq!(prevent("source")["allowed"], false);
    assert_eq!(prevent("recipient")["allowed"], true);
    assert_eq!(prevent("neither")["allowed"], false);
    assert_eq!(prevent("both")["allowed"], false);
}

#[test]
fn mandatory_loop_unions_overlapping_ranges_while_restart_includes_everyone() {
    let mut game = table(7);
    game["objects"] = json!([
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield","front":{}},
        {"id":2,"card":2,"owner":2,"controller":2,"zone":"battlefield","front":{}}
    ]);

    let drawn = ask(&game, json!({"kind":"mandatoryLoop","objects":[1,2]}));
    let restart = ask(&game, json!({"kind":"restart"}));

    assert_eq!(drawn["players"], json!([0, 1, 2, 3, 6]));
    assert_eq!(restart["players"], json!([0, 1, 2, 3, 4, 5, 6]));
}

#[test]
fn limited_win_excludes_teammates_but_draw_includes_them() {
    let mut game = table(5);
    game["variant"] = json!("teams");
    for (seat, team) in [0, 0, 1, 1, 1].into_iter().enumerate() {
        game["players"][seat]["team"] = json!(team);
    }

    let win = ask(&game, json!({"kind":"win","player":0}));
    let draw = ask(&game, json!({"kind":"draw","controller":0}));

    assert_eq!(win["players"], json!([4]));
    assert_eq!(draw["players"], json!([0, 1, 4]));
}

#[test]
fn casting_against_a_distant_player_restores_the_precast_checkpoint() {
    let mut game = table(4);
    game["objects"] = json!([{"id":1,"card":1,"owner":0,"zone":"hand",
        "front":{"types":["instant"],"spell":{"cost":{},"targetKind":"opponent",
            "minTargets":1,"maxTargets":1}}}]);
    let cast = json!([{"actor":0,"action":{"type":"cast","card":1,
        "proposal":{"targets":[{"player":2}]}}}]);

    let result = play(&game, cast, 1);

    assert_eq!(result["status"], "illegal");
    assert_eq!(result["committed"], 0);
    assert_eq!(result["events"], json!([]));
    assert_eq!(result["state"]["objects"][0]["zone"], "hand");
    assert_eq!(result["state"]["nextId"], 10);
}

#[test]
fn attack_against_an_out_of_range_defender_does_not_tap_the_attacker() {
    let mut game = table(4);
    game["step"] = json!("declareAttackers");
    game["objects"] = json!([{"id":1,"card":1,"owner":0,"controller":0,
        "zone":"battlefield","front":{"types":["creature"],"toughness":2}}]);
    let attack = json!([{"actor":0,"action":{"type":"attack",
        "attacks":[{"attacker":1,"defender":{"player":2}}]}}]);

    let result = play(&game, attack, 1);

    assert_eq!(result["rule"], "801.3");
    assert_eq!(result["state"]["objects"][0]["status"]["tapped"], false);
}

#[test]
fn range_rejects_unknown_question_fields_and_ineligible_players() {
    for question in [
        json!({"kind":"restart","controller":0}),
        json!({"kind":"choosers","controller":0,"eligible":[9]}),
        json!({"kind":"choosers","controller":0,"eligible":[2,2]}),
    ] {
        let request = json!({"version":8,"operation":"range","state":table(4),"question":question});

        let result = run(request, 1);

        assert_eq!(result["status"], "invalidRequest");
    }
}
