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
    write!(
        child.stdin.take().unwrap(),
        "{}",
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions})
    )
    .unwrap();
    let output = child.wait_with_output().unwrap();
    let report = ruling::response(&output.stdout);
    assert_eq!(report["status"], status, "{report}");
    assert_eq!(
        output.status.success(),
        !matches!(status, "illegal" | "invalidState" | "invalidRequest")
    );
    report
}

fn state(v: Value, objects: Value) -> Value {
    json!({"players":[{"life":20,"variant22":v},{"life":20}],"active":0,"priority":0,"nextId":100,"turn":2,"objects":objects})
}

fn effect(i: Value) -> Value {
    json!({"type":"variant22","instruction":i})
}
fn act(i: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[effect(i)]}})
}
fn pass(i: u8) -> Value {
    json!({"actor":i,"action":{"type":"pass"}})
}
fn creature(id: u8, seat: u8, p: u8) -> Value {
    json!({"id":id,"card":id,"owner":seat,"controller":seat,"zone":"battlefield","front":{"types":["creature"],"power":p,"toughness":4}})
}
fn attraction(id: u8, seat: u8, zone: &str) -> Value {
    json!({"id":id,"card":id,"owner":seat,"zone":zone,"controller":(zone=="battlefield").then_some(seat),
        "front":{"types":["artifact"],"subtypes":["Attraction"],"lights":[2,4],
        "triggers":[{"event":"visited","itself":true,"effects":[{"type":"change","subject":"controller","kind":"gainLife","amount":1}]}]}})
}

#[test]
fn assemble_requires_real_contraption_and_rolls_back_sprocket_choice() {
    let s = state(
        json!({}),
        json!([{"id":1,"card":8,"owner":0,"zone":"command","front":{"types":["artifact"],"subtypes":["Contraption"]}}]),
    );
    let mut a = act(json!({"kind":"assemble","object":1}));
    let missing = run(s.clone(), json!([a]), "choiceRequired");
    assert_eq!(missing["events"], json!([]));
    assert_eq!(missing["options"], json!([1, 2, 3]));
    a["choices"] = json!([1]);
    let done = run(missing["state"].clone(), json!([a]), "applied");
    assert_eq!(done["state"]["objects"][0]["status"]["sprocket"], 2);
    let bad = run(
        done["state"].clone(),
        json!([act(json!({"kind":"assemble","object":100}))]),
        "illegal",
    );
    assert_eq!(bad["rule"], "701.45a");
}

#[test]
fn venture_quality_fork_and_final_room_wait_for_resolution() {
    let d = json!({"quality":"deep","requiresQuality":true,"rooms":[{"next":[1,2],"effects":[]},
        {"next":[2],"effects":[]},{"next":[],"effects":[]}]});
    let s = state(json!({"dungeons":[d]}), json!([]));
    let plain = act(json!({"kind":"venture"}));
    let none = run(s.clone(), json!([plain]), "applied");
    assert!(none["state"]["players"][0]["variant22"]["current"].is_null());
    let start = run(
        s,
        json!([
            act(json!({"kind":"venture","quality":"deep"})),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    let mut fork = act(json!({"kind":"venture","quality":"other"}));
    let pause = run(start["state"].clone(), json!([fork]), "choiceRequired");
    assert_eq!(pause["options"], json!([1, 2]));
    assert_eq!(pause["state"], start["state"]);
    fork["choices"] = json!([1]);
    let end = run(start["state"].clone(), json!([fork]), "applied");
    assert_eq!(
        end["state"]["players"][0]["variant22"]["current"]["room"],
        2
    );
    let done = run(end["state"].clone(), json!([pass(0), pass(1)]), "applied");
    assert_eq!(done["state"]["players"][0]["variant22"]["completed"], 1);
    assert!(done["state"]["players"][0]["variant22"]["current"].is_null());
}

#[test]
fn venture_from_bottom_restarts_before_old_room_leaves_stack() {
    let s = state(
        json!({"dungeons":[{"rooms":[{"next":[],"effects":[]}]}]}),
        json!([]),
    );
    let v = act(json!({"kind":"venture"}));
    let out = run(s, json!([v, v]), "applied");
    assert_eq!(out["state"]["stack"][0]["source"], 101);
    assert_eq!(out["state"]["stack"][1]["source"], 100);
    assert_eq!(out["state"]["players"][0]["variant22"]["completed"], 1);
}

#[test]
fn opening_uses_owners_top_and_only_triggers_on_arrival() {
    let mut a = attraction(1, 0, "command");
    a["front"]["triggers"] = json!([{"event":"opened","itself":true,"effects":[]}]);
    let s = state(
        json!({"attractionDeck":[1,2]}),
        json!([a, attraction(2, 0, "command")]),
    );
    let open = act(json!({"kind":"open"}));
    let out = run(s.clone(), json!([open]), "applied");
    assert_eq!(
        out["state"]["players"][0]["variant22"]["attractionDeck"],
        json!([2])
    );
    assert_eq!(out["state"]["objects"][0]["controller"], 0);
    assert_eq!(out["state"]["stack"][0]["source"], 100);
    let mut replaced = s.clone();
    replaced["players"][0]["variant22"]["openReplacement"] = json!("exile");
    let exile = run(replaced, json!([open]), "applied");
    assert_eq!(exile["state"]["objects"][0]["zone"], "exile");
    assert_eq!(exile["state"]["stack"], json!([]));
    let mut opponent = open;
    opponent["actor"] = json!(1);
    let bad = run(s, json!([opponent]), "illegal");
    assert_eq!(bad["rule"], "701.51a");
}

#[test]
fn precombat_visit_roll_matches_all_controlled_lights_and_orders_triggers() {
    let mut s = state(
        json!({"turnRolls":[4]}),
        json!([
            attraction(1, 0, "battlefield"),
            attraction(2, 0, "battlefield"),
            attraction(3, 1, "battlefield")
        ]),
    );
    s["step"] = json!("draw");
    let before = run(s, json!([pass(0)]), "applied");
    let pause = run(before["state"].clone(), json!([pass(1)]), "choiceRequired");
    assert_eq!(pause["rule"], "603.3b");
    assert_eq!(pause["state"], before["state"]);
    let mut end = pass(1);
    end["choices"] = json!([0]);
    let out = run(before["state"].clone(), json!([end]), "applied");
    assert_eq!(
        out["state"]["players"][0]["variant22"]["turnRolls"],
        json!([])
    );
    assert_eq!(out["state"]["stack"][0]["source"], 2);
    assert_eq!(out["state"]["stack"][1]["source"], 1);
    let bad = run(
        out["state"].clone(),
        json!([act(json!({"kind":"roll","die":7}))]),
        "illegal",
    );
    assert_eq!(bad["state"], out["state"]);
}

#[test]
fn ring_selects_without_copying_and_expires_on_control_change() {
    let s = state(json!({}), json!([creature(1, 0, 2), creature(2, 0, 2)]));
    let mut a = act(json!({"kind":"tempt"}));
    let missing = run(s.clone(), json!([a]), "choiceRequired");
    assert_eq!(missing["state"]["nextId"], 100);
    a["choices"] = json!([1]);
    let modify = |change: Value| json!({"actor":0,"action":{"type":"apply","effects":[{"type":"modify","subject":{"object":2},"change":change}]}});
    let copy = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"copy","subject":{"object":1},"from":{"ringBearer":0}}]}});
    let out = run(s, json!([a, copy]), "applied");
    assert_eq!(out["evaluated"][0]["front"]["legendary"], false);
    assert_eq!(out["evaluated"][1]["front"]["legendary"], true);
    let returned = run(
        out["state"].clone(),
        json!([modify(json!({"control":1})), modify(json!({"control":0}))]),
        "applied",
    );
    assert!(returned["state"]["players"][0]["variant22"]["ring"]["bearer"].is_null());
}

#[test]
fn creatureless_temptation_completes_and_reuses_emblem() {
    let s = state(
        json!({}),
        json!([{"id":1,"card":1,"owner":0,"zone":"battlefield","controller":0,
        "front":{"types":["artifact"],"triggers":[{"event":"tempted","controlled":true,"effects":[]}]}}]),
    );
    let a = act(json!({"kind":"tempt"}));
    let out = run(s, json!([a, a]), "applied");
    assert_eq!(out["state"]["stack"].as_array().unwrap().len(), 2);
    assert_eq!(
        out["state"]["players"][0]["variant22"]["ring"],
        json!({"emblem":100,"times":2,"bearer":null})
    );
}

fn combat(step: &str, times: u64, objects: Value) -> Value {
    let mut s = state(
        json!({"ring":{"times":times,"bearer":1,"emblem":90}}),
        objects,
    );
    s["step"] = json!(step);
    s["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}]});
    s
}

#[test]
fn second_temptation_attack_loots_only_on_resolution() {
    let library = json!({"id":3,"card":3,"owner":0,"zone":"library","front":{"types":["land"]}});
    let mut s = combat("declareAttackers", 2, json!([creature(1, 0, 2), library]));
    s["combat"] = json!({});
    let attack = json!({"actor":0,"action":{"type":"attack","attacks":[{"attacker":1,"defender":{"player":1}}]}});
    let waiting = run(s, json!([attack]), "applied");
    assert_eq!(waiting["state"]["players"][0]["draws"], 0);
    assert_eq!(waiting["state"]["stack"][0]["source"], 90);
    let done = run(
        waiting["state"].clone(),
        json!([pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(done["state"]["players"][0]["draws"], 1);
    assert_eq!(done["state"]["objects"][0]["zone"], "graveyard");
}

#[test]
fn bearer_block_restriction_and_delayed_sacrifice_use_same_combat() {
    let mut s = combat(
        "declareBlockers",
        3,
        json!([creature(1, 0, 2), creature(2, 1, 3)]),
    );
    let block = json!({"actor":1,"action":{"type":"block","blocks":[{"attacker":1,"blocker":2}]}});
    let bad = run(s.clone(), json!([block]), "illegal");
    assert_eq!(bad["rule"], "509.1b");
    s["objects"][1]["front"]["power"] = json!(2);
    let blocked = run(
        s,
        json!([block, pass(0), pass(1), pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(blocked["state"]["step"], "combatDamage");
    assert_eq!(blocked["state"]["delayed"].as_array().unwrap().len(), 1);
    let assign = json!({"actor":0,"action":{"type":"assign","hits":[{"source":1,"victim":{"object":2},"amount":2},
        {"source":2,"victim":{"object":1},"amount":2}]}});
    let end = run(
        blocked["state"].clone(),
        json!([assign, pass(0), pass(1), pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(end["state"]["step"], "endCombat");
    assert_eq!(end["state"]["objects"][0]["card"], 2);
    assert_eq!(end["state"]["objects"][0]["zone"], "graveyard");
}

#[test]
fn fourth_temptation_combat_hit_stacks_separate_opponent_loss() {
    let s = combat("combatDamage", 4, json!([creature(1, 0, 2)]));
    let assign = json!({"actor":0,"action":{"type":"assign","hits":[{"source":1,"victim":{"player":1},"amount":2}]}});
    let waiting = run(s, json!([assign]), "applied");
    assert_eq!(waiting["state"]["players"][1]["life"], 18);
    let done = run(
        waiting["state"].clone(),
        json!([pass(0), pass(1)]),
        "applied",
    );
    assert_eq!(done["state"]["players"][1]["life"], 15);
}

#[test]
fn prevented_open_preserves_deck_and_destroyed_attraction_never_reopens() {
    let s = state(
        json!({"openReplacement":"prevent","attractionDeck":[1]}),
        json!([attraction(1, 0, "command")]),
    );
    let open = act(json!({"kind":"open"}));
    let prevented = run(s, json!([open]), "applied");
    assert_eq!(
        prevented["state"]["players"][0]["variant22"]["attractionDeck"],
        json!([1])
    );
    assert_eq!(prevented["state"]["nextId"], 100);
    assert_eq!(prevented["state"]["stack"], json!([]));
    let mut allowed = prevented["state"].clone();
    allowed["players"][0]["variant22"]["openReplacement"] = Value::Null;
    let bury = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"destroy","subject":{"object":100}}]}});
    let out = run(allowed, json!([open, bury, open]), "applied");
    assert_eq!(out["state"]["objects"][0]["zone"], "command");
    assert_eq!(
        out["state"]["players"][0]["variant22"]["attractionDeck"],
        json!([])
    );
}

#[test]
fn malformed_graph_duplicate_lights_and_forged_bearer_rejected_at_admission() {
    let graph = state(
        json!({"dungeons":[{"rooms":[{"next":[0],"effects":[]}]}]}),
        json!([]),
    );
    let mut a = attraction(1, 0, "battlefield");
    a["front"]["lights"] = json!([1, 1]);
    let lights = state(json!({}), json!([a]));
    let other = state(
        json!({"ring":{"bearer":1,"times":1,"emblem":2}}),
        json!([creature(1, 1, 2)]),
    );
    for s in [graph, lights, other] {
        run(s, json!([]), "invalidState");
    }
}
