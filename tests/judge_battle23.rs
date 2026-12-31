mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(state: Value, actions: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    write!(child.stdin.take().unwrap(), "{request}").unwrap();
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(
        output.status.success(),
        !matches!(status, "illegal" | "invalidState" | "invalidRequest")
    );
    out
}

fn creature(id: u8, owner: u8, traits: Value) -> Value {
    json!({"id":id,"card":id,"owner":owner,"controller":owner,"zone":"battlefield",
        "front":{"types":["creature"],"power":3,"toughness":3,"battle23":traits}})
}

fn state(step: &str, objects: Value) -> Value {
    let mut game = json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,"nextId":100,"objects":objects,"step":step});
    if step != "declareAttackers" {
        game["combat"] = json!({"attacks":[attack(1,1)],"hadAttackers":true});
    }
    game
}
fn attack(id: u8, p: u8) -> Value {
    json!({"attacker":id,"defender":{"player":p}})
}
fn declare(attacks: Value) -> Value {
    json!({"actor":0,"action":{"type":"attack","attacks":attacks}})
}
fn solo() -> Value {
    declare(json!([attack(1, 1)]))
}
fn block(ids: &[u8]) -> Value {
    let blocks: Vec<_> = ids
        .iter()
        .map(|id| json!({"blocker":id,"attacker":1}))
        .collect();
    json!({"actor":1,"action":{"type":"block","blocks":blocks}})
}
fn pass(i: u8) -> Value {
    json!({"actor":i,"action":{"type":"pass"}})
}
fn hit() -> Value {
    json!({"actor":0,"action":{"type":"assign","hits":[{"source":1,"victim":{"player":1},"amount":3}]}})
}
fn resolve(game: Value, action: Value) -> Value {
    run(game, json!([action, pass(0), pass(1)]), "applied")
}
fn find(out: &Value, id: u8) -> &Value {
    out["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap()
}
fn duel(k: Value) -> Value {
    state(
        "declareBlockers",
        json!([creature(1, 0, [k].into()), creature(2, 1, json!([]))]),
    )
}
fn evasion(game: Value) {
    let mut game = game;
    game["objects"][1]["front"]["keywords"] = json!(["mustBlock"]);
    let allowed = run(game.clone(), json!([block(&[])]), "applied");
    assert_eq!(allowed["state"]["combat"]["blocked"], json!([]));
    let denied = run(game, json!([block(&[2])]), "illegal");
    assert_eq!(denied["reason"], "ineligibleBlock");
}

#[test]
fn landwalk_uses_defenders_projected_land() {
    let mut g = duel(json!({"landwalk":{"subtype":"Island"}}));
    g["objects"].as_array_mut().unwrap().push(json!({"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield","front":{"types":["land"]}}));
    g["layers"] = json!([{"id":40,"timestamp":1,"selector":{"object":3},"changes":[{"addSubtype":"Island"}]}]);
    evasion(g);
}
#[test]
fn fear_allows_black_but_excludes_green() {
    let mut g = duel(json!("fear"));
    g["objects"][1]["front"]["colors"] = json!([4]);
    evasion(g.clone());
    g["objects"][1]["front"]["colors"] = json!([2]);
    let out = run(g, json!([block(&[2])]), "applied");
    assert_eq!(out["state"]["combat"]["blocked"], json!([1]));
}
#[test]
fn intimidate_accepts_a_shared_color() {
    let mut g = duel(json!("intimidate"));
    g["objects"][0]["front"]["colors"] = json!([3, 4]);
    evasion(g.clone());
    g["objects"][1]["front"]["colors"] = json!([4]);
    let out = run(g, json!([block(&[2])]), "applied");
    assert_eq!(out["state"]["combat"]["blocked"], json!([1]));
}
#[test]
fn skulk_checks_adjusted_power() {
    let mut g = duel(json!("skulk"));
    g["objects"][1]["status"] = json!({"plus":1});
    evasion(g);
}
#[test]
fn horsemanship_ignores_reach() {
    let mut g = duel(json!("horsemanship"));
    g["objects"][1]["front"]["keywords"] = json!(["reach"]);
    let fail = run(g.clone(), json!([block(&[2])]), "illegal");
    assert_eq!(fail["reason"], "ineligibleBlock");
    evasion(g);
}
#[test]
fn shadow_requires_both_sides() {
    evasion(duel(json!("shadow")));
    let mut g = duel(json!("shadow"));
    g["objects"][1]["front"]["battle23"] = json!(["shadow"]);
    let out = run(g, json!([block(&[2])]), "applied");
    assert_eq!(out["state"]["combat"]["blocked"], json!([1]));
}
#[test]
fn band_propagates_a_ground_block_to_flyer() {
    let mut g = state(
        "declareAttackers",
        json!([
            creature(1, 0, json!(["banding"])),
            creature(2, 1, json!([])),
            creature(3, 0, json!([]))
        ]),
    );
    g["objects"][2]["front"]["keywords"] = json!(["flying"]);
    let a = declare(
        json!([{"attacker":1,"defender":{"player":1},"battle23":{"band":1}},{"attacker":3,"defender":{"player":1},"battle23":{"band":1}}]),
    );
    let out = run(g, json!([a, pass(0), pass(1), block(&[2])]), "applied");
    assert_eq!(out["state"]["combat"]["blocked"], json!([1, 3]));
    assert_eq!(
        out["state"]["combat"]["blocks"][1],
        json!({"blocker":2,"attacker":3})
    );
}
#[test]
fn rampage_counts_only_extra_blockers() {
    let mut g = duel(json!({"rampage":2}));
    g["objects"]
        .as_array_mut()
        .unwrap()
        .push(creature(3, 1, json!([])));
    let out = resolve(g, block(&[2, 3]));
    assert_eq!(find(&out, 1)["front"]["power"], 5);
}
#[test]
fn flanking_kills_one_toughness_blocker_without_unblocking() {
    let mut g = duel(json!("flanking"));
    g["objects"][1]["front"]["toughness"] = json!(1);
    let out = resolve(g, block(&[2]));
    assert_eq!(out["state"]["objects"][0]["zone"], "graveyard");
    assert_eq!(out["state"]["combat"]["blocked"], json!([1]));
    assert_eq!(out["state"]["combat"]["blocks"], json!([]));
}
#[test]
fn bushido_triggers_once_on_blocker() {
    let mut g = duel(json!("banding"));
    g["objects"][1]["front"]["battle23"] = json!([{"bushido":3}]);
    let out = resolve(g, block(&[2]));
    assert_eq!(find(&out, 2)["front"]["toughness"], 6);
}
#[test]
fn frenzy_buffs_only_unblocked_power() {
    let out = resolve(duel(json!({"frenzy":4})), block(&[]));
    assert_eq!(find(&out, 1)["front"]["power"], 7);
    assert_eq!(find(&out, 1)["front"]["toughness"], 3);
}
#[test]
fn afflict_causes_life_loss_before_damage() {
    let out = resolve(duel(json!({"afflict":2})), block(&[2]));
    assert_eq!(out["state"]["players"][1]["life"], 18);
}

include!("battle23/attacks.rs");
include!("battle23/damage.rs");
include!("battle23/payments.rs");
