mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: Value, actions: Value, status: &str) -> Value {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    serde_json::to_writer(cli.stdin.take().unwrap(), &input).unwrap();
    let output = cli.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert_eq!(out["status"], status, "{}", out["reason"]);
    assert_eq!(output.status.success(), status == "applied");
    out
}

fn state(step: &str) -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "nextId":100,"step":step,"objects":[
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":3,"toughness":2}},
        {"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":2,"toughness":2}}]})
}

fn after_blocks() -> Value {
    let mut s = state("declareBlockers");
    s["combat"] = json!({"hadAttackers":true,"declared":true,
        "attacks":[{"attacker":1,"defender":{"player":1}}]});
    s
}

fn activate(id: u8, index: usize, proposal: Value) -> Value {
    json!({"actor":0,"action":{"type":"activate","source":id,"ability":index,"proposal":proposal}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn attackers(ids: &[u8]) -> Value {
    let attacks: Vec<_> = ids
        .iter()
        .map(|id| json!({"attacker":id,"defender":{"player":1}}))
        .collect();
    json!({"actor":0,"action":{"type":"attack","attacks":attacks}})
}

include!("battle_active23/profiles.rs");

#[test]
fn simultaneously_tapped_attackers_do_not_observe_each_other_mid_declaration() {
    let mut s = state("declareAttackers");
    s["objects"][0]["front"]["battle23"] = json!(["training"]);
    s["objects"][1]["front"]["triggers"] = json!([{"event":"becomesTapped","effects":[
        {"type":"change","kind":"gainLife","subject":"controller","amount":1}]}]);
    s["layers"] =
        json!([{"id":20,"timestamp":1,"selector":{"tapped":true},"changes":["loseAbilities"]}]);
    let out = run(s, json!([attackers(&[1, 2])]), "applied");
    assert_eq!(out["state"]["stack"], json!([]));
    assert_eq!(
        out["state"]["combat"]["attacks"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn vigilant_attacker_can_crew_and_still_pay_for_ninjutsu() {
    let mut s = after_blocks();
    s["objects"][0]["front"]["keywords"] = json!(["vigilance"]);
    s["objects"][1]["front"] = json!({"types":["artifact"],"power":2,"toughness":2,
        "abilities":[{"cost":{},"active23":{"crew":2}}]});
    s["objects"].as_array_mut().unwrap().push(
        json!({"id":3,"card":3,"owner":0,"zone":"hand","front":{
        "types":["creature"],"power":2,"toughness":2,"battle23":["training"],
        "abilities":[{"battle23":"ninjutsu","cost":{}},{"active23":"cycling","cost":{}}]}}),
    );
    let out = run(
        s,
        json!([
            activate(2, 0, json!({"active23":{"tap":[1]}})),
            pass(0),
            pass(1),
            activate(3, 0, json!({"battle23":1})),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    let ninja = out["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == 3)
        .unwrap();
    assert_eq!(
        out["state"]["combat"]["attacks"],
        json!([{"attacker":ninja["id"],"defender":{"player":1}}])
    );
    assert_eq!(ninja["status"]["plus"], 0);
}

#[test]
fn saddling_restricts_declaration_but_does_not_force_an_illegal_encore_attack() {
    let mut s = state("precombatMain");
    s["objects"][0]["token"] = json!(true);
    s["objects"][0]["status"] = json!({"active23":{"encore":1}});
    s["objects"][0]["front"]["abilities"] = json!([{"active23":{"saddle":2},"cost":{}}]);
    s["objects"][0]["front"]["battle23"] = json!(["battleCry"]);
    s["layers"] = json!([{"id":20,"timestamp":1,"untilEnd":true,"selector":{"active23":"saddled"},
        "changes":[{"grant":"cantAttack"}]}]);
    let out = run(
        s,
        json!([
            activate(1, 0, json!({"active23":{"tap":[2]}})),
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    let denied = run(out["state"].clone(), json!([attackers(&[1])]), "illegal");
    assert_eq!(denied["reason"], "ineligibleAttacker");
    let skip = run(out["state"].clone(), json!([attackers(&[])]), "applied");
    assert_eq!(skip["state"]["stack"], json!([]));
}

#[test]
fn encore_copies_decayed_and_its_end_step_sacrifice_ignores_the_departed_token() {
    let mut s = state("precombatMain");
    let origin = &mut s["objects"][0];
    origin["zone"] = json!("graveyard");
    origin["controller"] = Value::Null;
    origin["front"]["abilities"] = json!([{"active23":"encore","cost":{}}]);
    origin["front"]["battle23"] = json!(["decayed"]);
    let out = run(
        s,
        json!([
            activate(1, 0, json!({})),
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            attackers(&[101]),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    assert_eq!(out["state"]["delayed"].as_array().unwrap().len(), 2);
    let block = json!({"actor":1,"action":{"type":"block","blocks":[]}});
    let damage = json!({"actor":0,"action":{"type":"assign","hits":[
        {"source":101,"amount":3,"victim":{"player":1}}]}});
    let done = run(
        out["state"].clone(),
        json!([
            pass(0),
            pass(1),
            block,
            pass(0),
            pass(1),
            damage,
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    assert_eq!(done["state"]["step"], "endStep");
    assert_eq!(done["state"]["stack"], json!([]));
    assert!(done["state"].get("delayed").is_none());
    assert!(done["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .all(|o| o["id"] != 101));
}

#[test]
fn crew_taps_the_contributor_before_enlist_and_training_see_the_attack_group() {
    let mut s = state("beginningCombat");
    s["objects"][0]["front"] = json!({"types":["artifact"],"power":4,"toughness":3,
        "battle23":["enlist"],"abilities":[{"cost":{},"active23":{"crew":2}}]});
    s["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":3,"card":3,"owner":0,"controller":0,
        "zone":"battlefield","front":{"types":["creature"],"power":1,"toughness":1,
        "battle23":["training"]}}));
    let ready = run(
        s,
        json!([
            activate(1, 0, json!({"active23":{"tap":[2]}})),
            pass(0),
            pass(1),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    let mut invalid = attackers(&[1, 3]);
    invalid["action"]["attacks"][0]["battle23"] = json!({"enlist":[2]});
    let denied = run(ready["state"].clone(), json!([invalid]), "illegal");
    assert_eq!(denied["reason"], "ineligibleRecruit");
    assert_eq!(denied["state"], ready["state"]);
    let out = run(
        ready["state"].clone(),
        json!([attackers(&[1, 3]), pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(out["evaluated"][2]["status"]["plus"], 1);
}
