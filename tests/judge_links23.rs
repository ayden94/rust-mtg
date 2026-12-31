mod ruling;
use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn cli(input: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    ruling::response(&child.wait_with_output().unwrap().stdout)
}
fn obj(id: u64, zone: &str, face: Value) -> Value {
    json!({"id":id,"card":id,"owner":0,"controller":(zone=="battlefield").then_some(0),"zone":zone,"front":face})
}
fn creature(profile: Value) -> Value {
    json!({"types":["creature"],"toughness":2,"power":1,"links23":[profile]})
}
fn game(objects: Vec<Value>) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,"nextId":100,"objects":objects})
}
fn step(actor: u8, action: Value, choices: &[usize]) -> Value {
    json!({"actor":actor,"action":action,"choices":choices})
}
fn pass(actor: u8, choices: &[usize]) -> Value {
    step(actor, json!({"type":"pass"}), choices)
}
fn movement(id: u64, zone: &str) -> Value {
    step(
        0,
        json!({"type":"move","player":0,"object":id,"zone":zone}),
        &[],
    )
}
fn run(state: &Value, actions: Vec<Value>, expected: &str) -> Value {
    let out = cli(json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}));
    assert_eq!(out["status"], expected, "{out}");
    out
}
fn resolved(state: &Value, first: Value, choices: &[usize]) -> Value {
    run(
        state,
        vec![first, pass(0, &[]), pass(1, choices)],
        "applied",
    )
}
fn objects(out: &Value) -> &Vec<Value> {
    out["state"]["objects"].as_array().unwrap()
}
fn card(out: &Value, id: u64) -> &Value {
    objects(out).iter().find(|o| o["card"] == id).unwrap()
}
fn gain() -> Value {
    json!({"type":"change","subject":"controller","kind":"gainLife","amount":2})
}

#[test]
fn soulshift_returns_only_an_eligible_spirit() {
    let spirit = |id, value| {
        obj(
            id,
            "graveyard",
            json!({"subtypes":["Spirit"],"types":["kindred"],"manaValue":value}),
        )
    };
    let g = game(vec![
        obj(
            1,
            "battlefield",
            creature(json!({"kind":"soulshift","limit":2})),
        ),
        spirit(2, 2),
        spirit(3, 3),
    ]);
    let out = resolved(&g, movement(1, "graveyard"), &[1]);
    assert_eq!(card(&out, 2)["zone"], "hand");
    assert_eq!(card(&out, 3)["zone"], "graveyard");
}

#[test]
fn dredge_replaces_one_draw_only_with_a_full_library_payment() {
    for n in 0..=3 {
        let mut cards = vec![obj(
            1,
            "graveyard",
            creature(json!({"kind":"dredge","count":2})),
        )];
        cards.extend((0..n).map(|i| obj(i + 2, "library", json!({}))));
        let choices: &[usize] = if n >= 2 { &[1, 0] } else { &[] };
        let out = run(
            &game(cards),
            vec![step(
                0,
                json!({"type":"apply","effects":[{"type":"change","subject":"controller","kind":"draw","amount":1}]}),
                choices,
            )],
            if n == 0 { "gameOver" } else { "applied" },
        );
        if n == 0 {
            assert!(out["events"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["event"] == "failedDraw" && e["details"]["player"] == 0));
            assert_eq!(out["state"]["outcome"], json!({"winners":[1]}));
            continue;
        }
        assert_eq!(
            card(&out, 1)["zone"],
            if n >= 2 { "hand" } else { "graveyard" }
        );
        assert_eq!(out["state"]["players"][0]["draws"], u64::from(n == 1));
        if n >= 2 {
            assert_eq!(card(&out, 2)["zone"], "graveyard");
            assert_eq!(card(&out, 3)["zone"], "graveyard");
        }
    }
}

#[test]
fn haunt_tracks_the_haunted_incarnation_from_exile() {
    let g = game(vec![
        obj(
            1,
            "battlefield",
            creature(json!({"kind":"haunt","effects":[gain()]})),
        ),
        obj(
            2,
            "battlefield",
            json!({"types":["creature"],"toughness":2}),
        ),
    ]);
    let haunted = resolved(&g, movement(1, "graveyard"), &[]);
    assert_eq!(card(&haunted, 1)["zone"], "exile");
    assert_eq!(card(&haunted, 1)["status"]["links23"]["host"], 2);
    let out = resolved(&haunted["state"], movement(2, "graveyard"), &[]);
    assert_eq!(out["state"]["players"][0]["life"], 22);
}

#[test]
fn recover_debits_the_pool_or_exiles_the_card() {
    for (mana, pick, zone, remaining) in [
        (1, vec![1], "hand", 0),
        (1, vec![0], "exile", 1),
        (0, vec![], "exile", 0),
    ] {
        let mut g = game(vec![
            obj(
                1,
                "graveyard",
                creature(json!({"kind":"recover","required":[1,0,0,0,0,0]})),
            ),
            obj(
                2,
                "battlefield",
                json!({"types":["creature"],"toughness":2}),
            ),
        ]);
        g["players"][0]["mana"] = json!([mana, 0, 0, 0, 0, 0]);
        let out = resolved(&g, movement(2, "graveyard"), &pick);
        assert_eq!(card(&out, 1)["zone"], zone);
        assert_eq!(out["state"]["players"][0]["mana"][0], remaining);
    }
}

#[test]
fn champion_exiles_another_permanent_then_returns_it_to_its_owner() {
    let mut other = obj(2, "battlefield", json!({"types":["artifact"]}));
    other["owner"] = json!(1);
    let g = game(vec![
        obj(
            1,
            "hand",
            creature(json!({"kind":"champion","selector":{"type":"artifact"}})),
        ),
        other,
    ]);
    let paired = resolved(&g, movement(1, "battlefield"), &[1]);
    assert_eq!(card(&paired, 2)["zone"], "exile");
    let out = resolved(&paired["state"], movement(100, "exile"), &[]);
    assert_eq!(card(&out, 2)["controller"], 1);
    assert_eq!(card(&out, 2)["zone"], "battlefield");
}

#[test]
fn hideaway_exiles_privately_and_bottoms_a_recorded_permutation() {
    let mut cards = vec![obj(
        1,
        "hand",
        creature(json!({"kind":"hideaway","count":3})),
    )];
    cards.extend((2..6).map(|i| obj(i, "library", json!({"name":format!("hidden{i}")}))));
    let mut finish = pass(1, &[1]);
    finish["links23Random"] = json!([[1, 0]]);
    let out = run(
        &game(cards),
        vec![movement(1, "battlefield"), pass(0, &[]), finish],
        "applied",
    );
    assert_eq!(card(&out, 3)["status"]["faceDown"], true);
    assert_eq!(
        objects(&out)
            .iter()
            .filter(|o| o["zone"] == "library")
            .map(|o| o["card"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [5, 4, 2]
    );
    for viewer in [0, 1] {
        let view =
            cli(json!({"version":8,"operation":"view","viewer":viewer,"state":out["state"]}));
        assert_eq!(view.to_string().contains("hidden3"), viewer == 0, "{view}");
    }
}

include!("links23/permanents.rs");
include!("links23/interactions.rs");
