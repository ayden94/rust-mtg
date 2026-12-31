mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn creature(id: u8, player: u8, kw: &[&str]) -> Value {
    json!({"id":id,"card":id,"owner":player,"controller":player,"zone":"battlefield",
        "front":{"types":["creature"],"power":3,"toughness":3,"keywords":kw}})
}

fn state(step: &str, objects: Vec<Value>) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":1,"nextId":100,"step":step,"objects":objects})
}

fn cmd(actor: u8, action: Value) -> Value {
    json!({"actor":actor,"action":action})
}

fn run(game: &Value, actions: Vec<Value>) -> Value {
    let input = json!({"version":8,"operation":"adjudicate","state":game,"actions":actions});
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
    let out = child.wait_with_output().unwrap();
    let result = ruling::response(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(i32::from(matches!(
            result["status"].as_str(),
            Some("illegal" | "invalidState" | "invalidRequest")
        ))),
        "{result}"
    );
    result
}

fn attack(ids: &[u8], target: Value) -> Value {
    let attacks: Vec<_> = ids
        .iter()
        .map(|id| json!({"attacker":id,"defender":target}))
        .collect();
    cmd(0, json!({"type":"attack","attacks":attacks}))
}

fn pass(seat: u8) -> Value {
    cmd(seat, json!({"type":"pass"}))
}
fn block(edges: &[(u8, u8)]) -> Value {
    let blocks: Vec<_> = edges
        .iter()
        .map(|(b, a)| json!({"attacker":a,"blocker":b}))
        .collect();
    cmd(1, json!({"type":"block","blocks":blocks}))
}
fn assign(hits: Vec<Value>) -> Value {
    cmd(0, json!({"type":"assign","hits":hits}))
}
fn hit(src: u8, victim: Value, n: u8) -> Value {
    json!({"source":src,"victim":victim,"amount":n})
}
fn obj(id: u8) -> Value {
    json!({"object":id})
}
fn player(id: u8) -> Value {
    json!({"player":id})
}

#[test]
fn choosing_a_taxed_companion_makes_an_otherwise_impossible_attack_required() {
    let mut taxed = creature(2, 0, &[]);
    taxed["front"]["combat24"] = json!({"attackTax":1,"attackRequiresControl":"artifact"});
    let mut mana = creature(3, 0, &[]);
    mana["front"] = json!({"types":["artifact"],"manaLane":1});
    let mut g = state(
        "declareAttackers",
        vec![creature(1, 0, &["mustAttack"]), taxed, mana],
    );
    g["players"][0]["mana"] = json!([1, 0, 0, 0, 0, 0]);
    g["combatRules"] = json!([{"kind":"cantAttackAlone","attacker":1}]);
    assert_eq!(run(&g, vec![attack(&[], player(1))])["status"], "applied");
    assert_eq!(run(&g, vec![attack(&[2], player(1))])["rule"], "508.1d");
    let mut pay = attack(&[1, 2], player(1));
    pay["action"]["combat24"] = json!({"manaSources":[3]});
    let missing = run(&g, vec![pay.clone()]);
    assert_eq!(missing["status"], "choiceRequired", "{missing}");
    assert_eq!(missing["state"]["objects"][2]["status"]["tapped"], false);
    assert_eq!(missing["state"]["objects"][0]["status"]["tapped"], false);
    pay["choices"] = json!([1]);
    let paid = run(&g, vec![pay.clone()]);
    assert_eq!(paid["status"], "applied", "{paid}");
    assert_eq!(
        paid["state"]["players"][0]["mana"],
        json!([1, 0, 0, 0, 0, 0])
    );
    assert_eq!(paid["state"]["objects"][2]["status"]["tapped"], true);
    g["objects"][2]["front"]["types"] = json!(["land"]);
    assert_eq!(run(&g, vec![pay])["status"], "illegal");
}

#[test]
fn a_shared_blocker_pays_once_and_divides_power_in_either_packet_order() {
    let mut b = creature(3, 1, &["mustBlock"]);
    b["front"]["combat24"] = json!({"additionalBlocks":1,"blockTax":1});
    let mut g = state(
        "declareAttackers",
        vec![creature(1, 0, &["trample"]), creature(2, 0, &[]), b],
    );
    g["combatRules"] = json!([{"kind":"mustBlockAttacker","blocker":3,"attacker":1},{"kind":"mustBlockAttacker","blocker":3,"attacker":2}]);
    let out = run(&g, vec![attack(&[1, 2], player(1)), pass(0), pass(1)]);
    assert_eq!(out["status"], "applied", "{out}");
    let mut g = out["state"].clone();
    assert_eq!(run(&g, vec![block(&[])])["status"], "applied");
    assert_eq!(run(&g, vec![block(&[(3, 1)])])["rule"], "509.1c");
    assert_eq!(run(&g, vec![block(&[(3, 1), (3, 1)])])["rule"], "509.1b");
    let both = block(&[(3, 2), (3, 1)]);
    assert_eq!(run(&g, vec![both.clone()])["rule"], "509.1f");
    g["players"][1]["mana"] = json!([0, 0, 0, 0, 0, 1]);
    let out = run(&g, vec![both, pass(0), pass(1)]);
    assert_eq!(out["status"], "applied", "{out}");
    let g = &out["state"];
    for n in 0..=3 {
        let mut hits = vec![hit(1, player(1), 3), hit(2, obj(3), 3)];
        if n > 0 {
            hits.push(hit(3, obj(1), n));
        }
        if n < 3 {
            hits.push(hit(3, obj(2), 3 - n));
        }
        for reverse in [false, true] {
            if reverse {
                hits.reverse();
            }
            let out = run(g, vec![assign(hits.clone())]);
            assert_eq!(out["status"], "applied", "{out}");
            assert_eq!(out["state"]["players"][1]["life"], 17);
            for (id, dies) in [(1, n == 3), (2, n == 0), (3, true)] {
                let object = out["state"]["objects"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|o| o["card"] == id)
                    .unwrap();
                assert_eq!(object["zone"] == "graveyard", dies, "{out}");
            }
        }
    }
    assert_eq!(
        run(
            g,
            vec![assign(vec![
                hit(1, player(1), 3),
                hit(2, obj(3), 3),
                hit(3, obj(1), 3),
                hit(3, obj(2), 1)
            ])]
        )["rule"],
        "510.1a"
    );
}

#[test]
fn menace_and_blocker_limits_determine_whether_a_generic_block_is_feasible() {
    for limit in 0..=2 {
        for companion in [false, true] {
            let mut a = creature(1, 0, &["menace"]);
            a["front"]["combat24"] = json!({"maximumBlockers":limit});
            let mut b = creature(2, 1, &["mustBlock"]);
            b["front"]["combat24"] = json!({"additionalBlocks":1});
            let mut objects = vec![a, b];
            if companion {
                objects.push(creature(3, 1, &[]));
            }
            let mut g = state("declareBlockers", objects);
            g["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}]});
            let out = run(&g, vec![block(&[])]);
            assert_eq!(
                out["status"],
                if companion && limit == 2 {
                    "illegal"
                } else {
                    "applied"
                },
                "{out}"
            );
        }
    }
}

#[path = "judge_combat24/defenders.rs"]
mod defenders;

#[path = "judge_combat24/transitions.rs"]
mod transitions;

#[path = "judge_combat24/matching.rs"]
mod matching;

#[test]
fn goad_checks_only_defenders_reachable_without_an_unelected_tax() {
    let mut a = creature(1, 0, &[]);
    a["status"] = json!({"goadedBy":[1]});
    let mut toll = creature(2, 2, &[]);
    toll["front"] = json!({"types":["enchantment"],"combat24":{"taxAttackingController":1}});
    let mut g = state("declareAttackers", vec![a, toll]);
    g["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    assert_eq!(run(&g, vec![attack(&[], player(1))])["rule"], "508.1d");
    assert_eq!(run(&g, vec![attack(&[1], player(1))])["status"], "applied");
    assert_eq!(run(&g, vec![attack(&[1], player(2))])["rule"], "508.1j");
    g["players"][0]["mana"] = json!([1, 0, 0, 0, 0, 0]);
    assert_eq!(
        run(&g, vec![attack(&[1], player(2))])["state"]["players"][0]["mana"][0],
        0
    );
    g["objects"][1]["controller"] = json!(1);
    assert_eq!(run(&g, vec![attack(&[1], player(1))])["rule"], "508.1d");
    assert_eq!(
        run(&g, vec![attack(&[1], player(2))])["state"]["players"][0]["mana"][0],
        1
    );
}
