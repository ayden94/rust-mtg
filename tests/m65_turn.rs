use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn state(cursor: Value) -> Value {
    let pool = json!({"white":0,"blue":0,"black":0,"red":0,"green":0,"colorless":0});
    json!({
        "game":{"life":{"playerOneLife":20,"playerTwoLife":20},"nextObjectId":1,"objects":[]},
        "turn":{"number":1,"active":"p2","step":"upkeep","landPlayed":true},
        "cursor":cursor,"catalog":[],"mana":{"p1":pool,"p2":pool},
        "tapped":[],"stack":[],"failedDraw":null
    })
}

fn play(state: &Value, fuel: u8, pass: Option<&str>) -> Value {
    let mut request = json!({"version":3,"operation":"advance","state":state,"fuel":fuel});
    if let Some(actor) = pass {
        request["operation"] = json!("act");
        request["action"] = json!({"type":"pass","player":actor});
    }
    let mut cli = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    cli.stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let output = cli.wait_with_output().unwrap();
    let response = serde_json::from_slice(&output.stdout).unwrap();
    assert!(output.status.success(), "{response}");
    response
}

#[test]
fn first_turn_two_passes_skip_draw_and_preserve_ordered_trace() {
    let mut initial = state(json!({"type":"priority","player":"p2","passed":false}));
    let empty = initial["mana"].clone();
    initial["mana"]["p2"]["green"] = json!(3);

    let first = play(&initial, 0, Some("p2"));
    assert_eq!(
        first["state"]["cursor"],
        json!({"type":"checkSba","player":"p1","passed":true})
    );
    assert_eq!(
        first["events"],
        json!([
            {"event":{"priorityPassed":{"player":"p2"}},"rules":["117.3d","117.4"]}
        ])
    );
    let ready = play(&first["state"], 1, None);
    let second = play(&ready["state"], 0, Some("p1"));

    assert_eq!(second["state"]["mana"], empty);
    assert_eq!(second["state"]["cursor"], json!({"type":"beginStep"}));
    assert_eq!(
        second["state"]["turn"],
        json!({"number":1,"active":"p2","step":"precombatMain","landPlayed":true})
    );
    assert_eq!(
        second["events"],
        json!([
            {"event":{"priorityPassed":{"player":"p1"}},"rules":["117.3d","117.4"]},
            {"event":{"stepEnded":{"step":"upkeep"}},"rules":["500.2","500.3"]},
            {"event":{"manaEmptied":{"previous":initial["mana"]}},"rules":["106.4"]}
        ])
    );
}

#[test]
fn second_pass_advances_each_priority_step_on_later_turns() {
    for (before, after) in [
        ("upkeep", "draw"),
        ("draw", "precombatMain"),
        ("precombatMain", "beginningCombat"),
        ("beginningCombat", "declareAttackers"),
        ("declareAttackers", "endCombat"),
        ("endCombat", "postcombatMain"),
        ("postcombatMain", "endStep"),
        ("endStep", "cleanup"),
    ] {
        let mut initial = state(json!({"type":"priority","player":"p1","passed":true}));
        initial["turn"]["number"] = json!(2);
        initial["turn"]["step"] = json!(before);

        let result = play(&initial, 0, Some("p1"));

        let mut expected = initial;
        expected["turn"]["step"] = json!(after);
        expected["cursor"] = json!({"type":"beginStep"});
        assert_eq!(result["state"], expected, "{before}");
        assert_eq!(result["events"][1]["event"]["stepEnded"]["step"], before);
    }
}

#[test]
fn cleanup_carries_across_all_bytes_and_resets_turn() {
    let mut initial = state(json!({"type":"finishCleanup"}));
    initial["turn"]["step"] = json!("cleanup");
    initial["turn"]["number"] = json!(u128::MAX);
    let paused = play(&initial, 0, None);
    assert_eq!(
        paused,
        json!({"version":3,"state":initial,"status":"suspended","events":[]})
    );

    let next = play(&paused["state"], 1, None);

    let number: Value = serde_json::from_str("340282366920938463463374607431768211456").unwrap();
    assert_eq!(
        next["state"]["turn"],
        json!({"number":number,"active":"p1","step":"untap","landPlayed":false})
    );
    assert_eq!(next["status"], "suspended");
}

#[test]
fn failed_draw_and_opponent_life_loss_draw_before_priority() {
    let mut initial = state(json!({"type":"checkSba","player":"p2","passed":false}));
    initial["turn"]["number"] = json!(2);
    initial["turn"]["step"] = json!("draw");
    initial["failedDraw"] = json!("p2");
    initial["game"]["life"] = json!({"playerOneLife":i128::MIN,"playerTwoLife":u128::MAX});

    let next = play(&initial, 1, None);

    assert_eq!(
        next["state"]["cursor"],
        json!({"type":"gameOver","outcome":{"type":"draw"}})
    );
    assert_eq!(
        next["events"][0]["event"]["sbaChecked"]["outcome"],
        json!({"type":"draw"})
    );
    assert_eq!(
        next["events"][1]["event"]["gameEnded"]["outcome"],
        json!({"type":"draw"})
    );
}
