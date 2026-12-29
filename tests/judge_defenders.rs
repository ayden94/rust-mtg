mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn creature(id: u64, seat: u8, keywords: &[&str]) -> Value {
    json!({"id":id,"card":id,"owner":seat,"controller":seat,"zone":"battlefield",
        "front":{"types":["creature"],"keywords":keywords,"power":3,"toughness":4}})
}

fn state(step: &str, objects: Vec<Value>, rules: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"nextId":100,
        "step":step,"turn":2,"objects":objects,"combatRules":rules})
}

fn cmd(actor: u8, action: Value) -> Value {
    json!({"actor":actor,"action":action})
}

fn run(game: &Value, actions: Vec<Value>) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":game,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let response = ruling::response(&output.stdout);
    let rejected = matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidRequest" | "invalidState")
    );
    assert_eq!(output.status.code(), Some(i32::from(rejected)));
    response
}

fn attack(ids: &[u64]) -> Value {
    let attacks: Vec<_> = ids
        .iter()
        .map(|id| json!({"attacker":id,"defender":{"player":1}}))
        .collect();
    cmd(0, json!({"type":"attack","attacks":attacks}))
}

#[test]
fn range_excludes_a_distant_planeswalker_and_its_controller() {
    let walker = json!({"id":2,"card":2,"owner":2,"controller":2,"zone":"battlefield",
        "front":{"types":["planeswalker"]},"status":{"loyalty":4}});
    let mut game = state(
        "declareAttackers",
        vec![creature(1, 0, &["mustAttack"]), walker],
        json!([]),
    );
    game["players"] = json!([{"life":20},{"life":20},{"life":20},{"life":20}]);
    game["range"] = json!(1);

    for defender in [json!({"object":2}), json!({"player":2})] {
        let declaration = cmd(
            0,
            json!({"type":"attack","attacks":[{"attacker":1,"defender":defender}]}),
        );
        assert_eq!(run(&game, vec![declaration])["rule"], "801.3");
    }
    assert_eq!(run(&game, vec![attack(&[1])])["status"], "applied");
}

#[test]
fn one_slot_requires_an_eligible_solo_attacker_not_a_volunteer() {
    let game = state(
        "declareAttackers",
        vec![
            creature(1, 0, &["mustAttack"]),
            creature(2, 0, &[]),
            creature(3, 0, &["mustAttack"]),
        ],
        json!([{"kind":"cantAttackAlone","attacker":1},
            {"kind":"attackerLimit","player":0,"maximum":1}]),
    );

    assert_eq!(run(&game, vec![attack(&[1])])["rule"], "508.1c");
    assert_eq!(run(&game, vec![attack(&[1, 3])])["rule"], "508.1c");
    assert_eq!(run(&game, vec![attack(&[2])])["rule"], "508.1d");
    assert_eq!(run(&game, vec![attack(&[3])])["status"], "applied");
}

#[test]
fn attack_alone_restriction_can_be_satisfied_by_a_voluntary_companion() {
    let rules = json!([{"kind":"cantAttackAlone","attacker":1}]);
    let lone = state(
        "declareAttackers",
        vec![creature(1, 0, &["mustAttack"])],
        rules.clone(),
    );
    let pair = state(
        "declareAttackers",
        vec![creature(1, 0, &["mustAttack"]), creature(2, 0, &[])],
        rules,
    );

    assert_eq!(run(&lone, vec![attack(&[])])["status"], "applied");
    assert_eq!(run(&pair, vec![attack(&[])])["rule"], "508.1d");
    assert_eq!(run(&pair, vec![attack(&[1, 2])])["status"], "applied");
}

#[test]
fn competing_menace_blocks_maximize_feasible_not_individual_requirements() {
    let mut game = state(
        "declareBlockers",
        vec![
            creature(1, 0, &["menace"]),
            creature(2, 0, &["menace"]),
            creature(3, 1, &["mustBlock"]),
            creature(4, 1, &["mustBlock"]),
            creature(5, 1, &[]),
        ],
        json!([{"kind":"cantBlockAttacker","blocker":3,"attacker":2},
            {"kind":"cantBlockAttacker","blocker":4,"attacker":1},
            {"kind":"mustBlockAttacker","blocker":5,"attacker":2}]),
    );
    game["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}},
        {"attacker":2,"defender":{"player":1}}]});
    let pair = |first, target| {
        cmd(
            1,
            json!({"type":"block","blocks":[{"blocker":first,"attacker":target},
                {"blocker":5,"attacker":target}]}),
        )
    };

    assert_eq!(run(&game, vec![pair(3, 2)])["rule"], "509.1b");
    assert_eq!(run(&game, vec![pair(3, 1)])["rule"], "509.1c");
    assert_eq!(run(&game, vec![pair(4, 2)])["status"], "applied");
}

#[test]
fn departed_planeswalkers_controller_may_block_but_is_not_a_damage_recipient() {
    let walker = json!({"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
        "front":{"types":["planeswalker"]},"status":{"loyalty":4}});
    let game = state(
        "declareAttackers",
        vec![creature(1, 0, &["trample"]), walker, creature(3, 1, &[])],
        json!([]),
    );
    let pass = |actor| cmd(actor, json!({"type":"pass"}));
    let departed = run(
        &game,
        vec![
            cmd(
                0,
                json!({"type":"attack","attacks":[{"attacker":1,"defender":{"object":2}}]}),
            ),
            cmd(
                1,
                json!({"type":"move","object":2,"zone":"graveyard","player":1,"bottom":false}),
            ),
            pass(0),
            pass(1),
        ],
    );
    assert_eq!(departed["state"]["combat"]["defenders"]["1"], 1);
    let block = |blocks| cmd(1, json!({"type":"block","blocks":blocks}));
    let state = &departed["state"];
    let blocked = run(state, vec![block(json!([{"attacker":1,"blocker":3}]))]);
    assert_eq!(blocked["state"]["combat"]["blocked"], json!([1]));

    let unblocked = run(state, vec![block(json!([])), pass(0), pass(1)]);
    let state = &unblocked["state"];
    let assign = |hits| cmd(0, json!({"type":"assign","hits":hits}));
    let spill = assign(json!([{"source":1,"victim":{"player":1},"amount":3}]));
    assert_eq!(run(state, vec![spill])["rule"], "510.1");
    let result = run(state, vec![assign(json!([]))]);
    assert_eq!(result["status"], "applied");
    assert_eq!(result["state"]["players"][1]["life"], 20);
}
