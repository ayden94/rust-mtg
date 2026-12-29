mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(input: &Value, expected: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), input).unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = ruling::response(&output.stdout);
    assert_eq!(response["status"], expected, "{}", response["reason"]);
    let error = matches!(expected, "illegal" | "invalidState" | "invalidRequest");
    assert_eq!(output.status.code(), Some(i32::from(error)));
    assert_eq!(response["version"], 8);
    if expected != "applied" {
        assert!(response.get("state").is_none());
    }
    response
}

fn request(format: &str, seats: usize) -> Value {
    let land = json!({"basic":true,"identity":[],"produces":[0],
        "front":{"name":"Plains","types":["land"],"subtypes":["Plains"],"manaLane":0}});
    let size = match format {
        "limited" => 40,
        "commander" => 99,
        _ => 60,
    };
    let mut deck = json!({"cards":vec![land;size],"shuffle":(0..size).collect::<Vec<_>>(),
        "mulligans":[]});
    if format == "commander" {
        deck["commander"] = json!(99);
        deck["cards"].as_array_mut().unwrap().push(json!({
            "identity":[0],"front":{"name":"Captain","types":["creature"],
            "legendary":true,"colors":[0],"power":2,"toughness":2}
        }));
    }
    json!({"version":8,"operation":"setup","format":format,
        "players":vec![deck;seats],"startingPlayer":1})
}

fn cards(state: &Value, owner: u8, zone: &str) -> Vec<u64> {
    state["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["zone"] == zone && o["owner"] == owner)
        .map(|o| o["card"].as_u64().unwrap())
        .collect()
}

fn pass_around(state: &Value, players: &[u8]) -> Value {
    let actions: Vec<_> = players
        .iter()
        .map(|actor| json!({"actor":actor,"action":{"type":"pass"}}))
        .collect();
    run(
        &json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
        "applied",
    )
}

#[test]
fn constructed_redraws_restore_whole_deck_and_preserve_bottom_order() {
    let mut input = request("constructed", 2);
    let reverse: Vec<_> = (0..60).rev().collect();
    input["players"][0]["mulligans"] = json!([
        {"shuffle":reverse,"bottom":[59]},
        {"shuffle":reverse,"bottom":[54,59]}
    ]);

    let response = run(&input, "applied");

    let state = &response["state"];
    assert_eq!(cards(state, 0, "hand"), [59, 58, 57, 56, 54]);
    let library = cards(state, 0, "library");
    assert_eq!(library.len(), 55);
    assert_eq!(&library[53..], &[55, 60]);
    assert_eq!(state["players"][0]["life"], 20);
    assert_eq!(state["players"][0]["draws"], 0);
    assert_eq!(state["turn"], 1);
    assert_eq!(state["priority"], 1);
    assert_eq!(state["step"], "upkeep");
    assert_eq!(state["nextId"], 121);
    let next = pass_around(state, &[1, 0]);
    assert_eq!(next["state"]["step"], "precombatMain");
    assert_eq!(cards(&next["state"], 1, "hand").len(), 7);
}

#[test]
fn multiplayer_free_mulligan_keeps_seven_and_starter_draws() {
    let mut input = request("limited", 3);
    input["players"][1]["mulligans"] =
        json!([{"shuffle":(0..40).rev().collect::<Vec<_>>(),"bottom":[]}]);

    let response = run(&input, "applied");

    let actors: Vec<_> = response["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "mulliganDeclared")
        .map(|e| e["details"]["player"].as_u64().unwrap())
        .collect();
    assert_eq!(actors, [1, 2, 0, 1]);
    let state = &response["state"];
    assert_eq!(cards(state, 1, "hand").len(), 7);
    let next = pass_around(state, &[1, 2, 0]);
    assert_eq!(next["state"]["step"], "draw");
    assert_eq!(next["state"]["players"][1]["draws"], 1);
    assert!(cards(&next["state"], 1, "hand").contains(&73));
}

#[test]
fn commander_excluded_from_shuffle_starts_in_command_with_forty_life() {
    let input = request("commander", 2);

    let response = run(&input, "applied");

    let state = &response["state"];
    assert_eq!(state["variant"], "commander");
    assert_eq!(state["players"][1]["life"], 40);
    assert_eq!(cards(state, 0, "command"), [100]);
    assert_eq!(cards(state, 1, "command"), [200]);
    assert_eq!(state["objects"][0]["commander"], true);
    assert_eq!(cards(state, 1, "library").len(), 92);
}

#[test]
fn commander_checks_identity_land_production_and_designation() {
    let input = request("commander", 2);
    for (index, field, replacement, rule) in [
        (0, "identity", json!([1]), "903.5c"),
        (0, "produces", json!([0, 2]), "903.5d"),
        (
            99,
            "front",
            json!({"name":"X","types":["creature"]}),
            "903.3",
        ),
    ] {
        let mut modified = input.clone();
        modified["players"][0]["cards"][index][field] = replacement;

        let response = run(&modified, "illegal");

        assert_eq!(response["rule"], rule);
    }
}

#[test]
fn setup_rejects_duplicates_bad_sizes_and_nonpermutations() {
    let mut copies = request("constructed", 2);
    copies["players"][0]["cards"] = json!(vec![json!({"front":{"name":"X","types":["land"]}}); 60]);
    let mut short = request("limited", 2);
    short["players"][1]["cards"].as_array_mut().unwrap().pop();
    let mut repeated = request("commander", 2);
    repeated["players"][0]["shuffle"][0] = json!(99);
    let mut duplicate = request("constructed", 2);
    duplicate["players"][0]["shuffle"][0] = json!(1);

    for input in [copies, short, repeated, duplicate] {
        run(&input, "illegal");
    }
}

#[test]
fn mulligan_requires_distinct_drawn_cards_even_before_another_redraw() {
    for bottom in [json!([0, 0]), json!([0, 7]), json!([])] {
        let mut input = request("limited", 2);
        let order: Vec<_> = (0..40).collect();
        input["players"][0]["mulligans"] = json!([
            {"shuffle":order,"bottom":[0]},
            {"shuffle":order,"bottom":bottom},
            {"shuffle":order,"bottom":[0,1,2]}
        ]);

        let response = run(&input, "illegal");

        assert_eq!(response["rule"], "103.5");
    }
}

#[test]
fn zero_card_hand_is_legal_but_another_redraw_is_not() {
    for seats in [2, 3] {
        let mut input = request("limited", seats);
        let order: Vec<_> = (0..40).collect();
        let rounds: Vec<_> = (usize::from(seats == 2)..=7)
            .map(|n| json!({"shuffle":order,"bottom":(0..n).collect::<Vec<_>>()}))
            .collect();
        input["players"][0]["mulligans"] = json!(rounds);

        let response = run(&input, "applied");

        assert!(cards(&response["state"], 0, "hand").is_empty());
        input["players"][0]["mulligans"]
            .as_array_mut()
            .unwrap()
            .push(json!({"shuffle":order,"bottom":[]}));
        run(&input, "illegal");
    }
}

#[test]
fn missing_inputs_unknown_formats_and_exhausted_fuel_never_return_a_game() {
    let mut input = request("commander", 2);
    input["players"][0]["cards"][0]["identity"] = Value::Null;
    run(&input, "unsupported");
    for key in ["mulligans", "shuffle", "cards"] {
        let mut input = request("limited", 2);
        input["players"][1].as_object_mut().unwrap().remove(key);
        run(&input, "unsupported");
    }
    run(&request("brawl", 2), "unsupported");
    let mut empty = request("limited", 2);
    empty["fuel"] = json!(0);
    run(&empty, "suspended");
}
