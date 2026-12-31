mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn creature(id: u64, owner: u8, keywords: &[&str]) -> Value {
    json!({"id":id,"card":id,"owner":owner,"controller":owner,"zone":"battlefield",
        "front":{"types":["creature"],"power":3,"toughness":3,"keywords":keywords}})
}

fn state(step: &str, objects: Vec<Value>) -> Value {
    json!({"players":[{"life":20},{"life":20}],"objects":objects,"active":0,
        "priority":0,"nextId":100,"turn":1,"step":step})
}

fn run(state: Value, actor: u8, action: Value) -> Value {
    let input = json!({"version":8,"operation":"adjudicate","state":state,
        "actions":[{"actor":actor,"action":action}]});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let response: Value = ruling::response(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(
            if response["status"] == "illegal" || response["status"] == "invalidState" {
                1
            } else {
                0
            }
        )
    );
    response
}

fn attacks() -> Value {
    json!([{"attacker":1,"defender":{"player":1}}])
}

#[test]
fn hasty_required_attacker_must_attack_but_vigilance_keeps_it_untapped() {
    let mut a = creature(1, 0, &["mustAttack", "haste", "vigilance"]);
    a["status"] = json!({"sick":true});
    let game = state("declareAttackers", vec![a]);

    let omit = run(game.clone(), 0, json!({"type":"attack","attacks":[]}));
    let attack = run(game, 0, json!({"type":"attack","attacks":attacks()}));

    assert_eq!(omit["status"], "illegal");
    assert_eq!(attack["status"], "applied");
    assert_eq!(attack["state"]["combat"]["declared"], true);
    assert_eq!(attack["state"]["combat"]["hadAttackers"], true);
    assert_eq!(attack["state"]["objects"][0]["status"]["tapped"], false);
}

#[test]
fn defender_overrides_haste_and_a_requirement_to_attack() {
    let mut wall = creature(1, 0, &["defender", "haste", "mustAttack"]);
    wall["status"] = json!({"sick":true});
    let game = state("declareAttackers", vec![wall]);

    let attempt = run(
        game.clone(),
        0,
        json!({"type":"attack","attacks":attacks()}),
    );
    let stay = run(game, 0, json!({"type":"attack","attacks":[]}));

    assert_eq!(attempt["reason"], "ineligibleAttacker");
    assert_eq!(attempt["events"], json!([]));
    assert_eq!(stay["status"], "applied");
    assert_eq!(stay["state"]["combat"]["hadAttackers"], false);
}

#[test]
fn flying_and_menace_require_two_eligible_blockers() {
    let mut game = state(
        "declareBlockers",
        vec![
            creature(1, 0, &["flying", "menace"]),
            creature(2, 1, &["reach"]),
            creature(3, 1, &["flying"]),
            creature(4, 1, &[]),
        ],
    );
    game["combat"] = json!({"attacks":attacks()});
    let block = |ids: &[u64]| {
        let blocks: Vec<_> = ids
            .iter()
            .map(|id| json!({"blocker":id,"attacker":1}))
            .collect();
        run(game.clone(), 1, json!({"type":"block","blocks":blocks}))
    };

    assert_eq!(block(&[2])["reason"], "menace");
    assert_eq!(block(&[2, 4])["reason"], "ineligibleBlock");
    assert_eq!(block(&[2, 3])["state"]["combat"]["blocked"], json!([1]));
}

#[test]
fn second_damage_uses_first_step_history_and_current_double_strike() {
    for (grant, expected) in [("firstStrike", 17), ("doubleStrike", 14)] {
        let mut game = state("firstDamage", vec![creature(1, 0, &["firstStrike"])]);
        game["combat"] = json!({"attacks":attacks()});
        let hit = json!({"source":1,"victim":{"player":1},"amount":3});
        let first = run(game, 0, json!({"type":"assign","hits":[hit]}));
        assert_eq!(first["state"]["combat"]["firstStrikers"], json!([1]));
        assert_eq!(first["state"]["players"][1]["life"], 17);
        let change = json!({"type":"apply","effects":[{"type":"modify",
            "subject":{"object":1},"change":{"grant":grant}}]});
        let next = run(first["state"].clone(), 0, change);
        assert_eq!(next["status"], "applied");
        let passed = run(next["state"].clone(), 0, json!({"type":"pass"}));
        let second = run(passed["state"].clone(), 1, json!({"type":"pass"}));
        let hits = if grant == "doubleStrike" {
            json!([hit])
        } else {
            json!([])
        };

        let out = run(
            second["state"].clone(),
            0,
            json!({"type":"assign","hits":hits}),
        );

        assert_eq!(out["status"], "applied", "{out}");
        assert_eq!(out["state"]["players"][1]["life"], expected);
    }
}

#[test]
fn removing_last_attacker_preserves_that_attackers_were_declared() {
    let game = state("declareAttackers", vec![creature(1, 0, &[])]);
    let declared = run(game, 0, json!({"type":"attack","attacks":attacks()}));

    let moved = run(
        declared["state"].clone(),
        0,
        json!({"type":"move","object":1,
        "zone":"graveyard","player":0,"bottom":false}),
    );

    assert_eq!(moved["status"], "applied");
    assert_eq!(moved["state"]["combat"]["attacks"], json!([]));
    assert_eq!(moved["state"]["combat"]["hadAttackers"], true);
}

#[test]
fn menace_companion_makes_a_reach_block_requirement_feasible() {
    let mut game = state(
        "declareBlockers",
        vec![
            creature(1, 0, &["flying", "menace"]),
            creature(2, 1, &["reach", "mustBlock"]),
            creature(3, 1, &["flying"]),
        ],
    );
    game["combat"] = json!({"attacks":attacks()});

    let omit = run(game.clone(), 1, json!({"type":"block","blocks":[]}));
    let both = run(
        game,
        1,
        json!({"type":"block","blocks":[{"blocker":2,"attacker":1},{"blocker":3,"attacker":1}]}),
    );

    assert_eq!(omit["status"], "illegal");
    assert_eq!(both["status"], "applied");
    assert_eq!(both["state"]["combat"]["blocked"], json!([1]));
}

#[test]
fn deathtouch_trample_assigns_one_to_blocker_and_still_takes_return_damage() {
    let mut game = state(
        "combatDamage",
        vec![
            creature(1, 0, &["trample", "deathtouch"]),
            creature(2, 1, &[]),
        ],
    );
    game["combat"] =
        json!({"attacks":attacks(),"blocked":[1],"blocks":[{"blocker":2,"attacker":1}]});

    let out = run(
        game,
        0,
        json!({"type":"assign","hits":[
        {"source":1,"victim":{"player":1},"amount":2},{"source":1,"victim":{"object":2},"amount":1},
        {"source":2,"victim":{"object":1},"amount":3}]}),
    );

    assert_eq!(out["status"], "applied");
    assert_eq!(out["state"]["players"][1]["life"], 18);
    assert!(out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .all(|o| o["zone"] == "graveyard"));
}

#[test]
fn first_striker_that_loses_first_strike_assigns_nothing_in_second_step() {
    let mut game = state("combatDamage", vec![creature(1, 0, &[])]);
    game["combat"] = json!({"attacks":attacks(),"firstStrikers":[1]});

    let out = run(game, 0, json!({"type":"assign","hits":[]}));

    assert_eq!(out["status"], "applied");
    assert_eq!(out["state"]["combat"]["assigned"], true);
    assert_eq!(out["state"]["players"][1]["life"], 20);
}

#[test]
fn multiplayer_defenders_declare_separately_in_seat_order() {
    let mut game = state(
        "declareBlockers",
        vec![creature(1, 0, &[]), creature(2, 0, &[])],
    );
    game["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    game["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":2}},
        {"attacker":2,"defender":{"player":1}}]});
    let pass_blocks = json!({"type":"block","blocks":[]});

    let wrong = run(game.clone(), 2, pass_blocks.clone());
    let first = run(game, 1, pass_blocks.clone());
    let second = run(first["state"].clone(), 2, pass_blocks);

    assert_eq!(wrong["status"], "illegal");
    assert_eq!(first["state"]["combat"]["declared"], false);
    assert_eq!(second["status"], "applied");
    assert_eq!(second["state"]["combat"]["blockSeats"], json!([1, 2]));
    assert_eq!(second["state"]["combat"]["declared"], true);
}
