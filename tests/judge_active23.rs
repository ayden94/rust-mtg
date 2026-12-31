mod ruling;
include!("active23/permanents.rs");
include!("active23/interactions.rs");

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, status: &str) -> Value {
    request(
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
        status,
    )
}

fn request(input: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let result = child.wait_with_output().unwrap();
    let out = ruling::response(&result.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(
        result.status.code(),
        Some(i32::from(matches!(
            status,
            "illegal" | "invalidState" | "invalidRequest"
        )))
    );
    out
}

fn state(zone: &str, profile: Value) -> Value {
    let mut state = json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,"nextId":100,
        "objects":[{"id":1,"card":1,"zone":zone,"owner":0,"front":{"name":"Origin","types":["creature"],"power":3,"toughness":2,"manaValue":3,
        "abilities":[{"cost":{},"active23":profile}]}},
        {"id":2,"card":2,"zone":"battlefield","controller":0,"owner":0,"front":{"types":["creature"],"power":2,"toughness":3},"status":{"sick":true}},
        {"id":3,"card":3,"zone":"library","owner":0,"front":{"types":["creature"],"manaValue":3,"toughness":4}},
        {"id":4,"card":4,"zone":"library","owner":0,"front":{"types":["land"]}},
        {"id":5,"card":5,"zone":"library","owner":0,"front":{"types":["instant"]}}]});
    if zone == "battlefield" {
        state["objects"][0]["controller"] = json!(0)
    }
    state
}

fn card(out: &Value, n: u64) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == n)
        .unwrap()
}

fn activate(proposal: Value) -> Value {
    json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":proposal}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn resolve(state: &Value, proposal: Value, choices: Value) -> Value {
    let mut last = pass(1);
    last["choices"] = choices;
    run(state, json!([activate(proposal), pass(0), last]), "applied")
}

fn simple(state: &Value) -> Value {
    resolve(state, json!({}), json!([]))
}

fn gain() -> Value {
    json!({"type":"change","kind":"gainLife","subject":"controller","amount":2})
}

#[test]
fn cycling_discards_then_draws() {
    let s = state("hand", json!("cycling"));
    let out = simple(&s);
    assert_eq!(card(&out, 1)["zone"], "graveyard");
    assert_eq!(card(&out, 3)["zone"], "hand");
    assert_eq!(out["state"]["players"][0]["draws"], 1);
}

fn search() -> Value {
    json!({"active23":{"shuffle":[2,0,1]}})
}

#[test]
fn transmute_reveals_equal_value_and_shuffles_remainder() {
    let s = state("hand", json!("transmute"));
    let out = resolve(&s, search(), json!([1]));
    assert_eq!(card(&out, 1)["zone"], "graveyard");
    assert_eq!(card(&out, 3)["zone"], "hand");
    assert_eq!(
        out["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["zone"] == "library")
            .map(|o| o["card"].clone())
            .collect::<Vec<_>>(),
        [5, 4]
    );
    assert!(out["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "reveal" && e["details"]["objects"] == json!([3])));
}

#[test]
fn forecast_reveals_through_upkeep_and_rejects_repeat() {
    let mut s = state("hand", json!("forecast"));
    s["step"] = json!("upkeep");
    s["objects"][0]["front"]["abilities"][0]["effects"] = json!([gain()]);
    let out = simple(&s);
    assert_eq!(out["state"]["players"][0]["life"], 22);
    assert_eq!(card(&out, 1)["status"]["active23"]["forecast"]["0"], 2);
    let visible = |game: &Value| {
        let view = request(
            json!({"version":8,"operation":"view","viewer":1,"state":game}),
            "applied",
        );
        view["view"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["front"]["name"] == "Origin")
    };
    assert!(visible(&out["state"]));
    let draw = run(&out["state"], json!([pass(0), pass(1)]), "applied");
    assert!(!visible(&draw["state"]));
    let denied = run(&out["state"], json!([activate(json!({}))]), "illegal");
    assert_eq!(denied["reason"], "forecastWindow");
}

fn aura() -> Value {
    let mut s = state("battlefield", json!("auraSwap"));
    s["objects"][0]["front"]["types"] = json!(["enchantment"]);
    s["objects"][0]["front"]["subtypes"] = json!(["Aura"]);
    s["objects"][0]["front"]["enchant"] = json!("creature");
    s["objects"][0]["status"] = json!({"attachedTo":2});
    s["objects"][2]["zone"] = json!("hand");
    s["objects"][2]["front"] =
        json!({"types":["enchantment"],"subtypes":["Aura"],"enchant":"creature"});
    s
}

#[test]
fn aura_swap_preserves_host_or_moves_neither() {
    let mut s = aura();
    let out = resolve(&s, json!({}), json!([1]));
    assert_eq!(card(&out, 1)["zone"], "hand");
    assert_eq!(card(&out, 3)["status"]["attachedTo"], 2);
    s["objects"][2]["front"]["enchant"] = json!("land");
    let blocked = resolve(&s, json!({}), json!([1]));
    assert_eq!(card(&blocked, 1)["status"]["attachedTo"], 2);
    assert_eq!(card(&blocked, 3)["zone"], "hand");
    assert_eq!(blocked["state"]["nextId"], 100);
}

fn target() -> Value {
    json!({"targets":[{"object":2}]})
}

#[test]
fn fortify_attaches_only_to_controlled_land() {
    let mut s = state("battlefield", json!("fortify"));
    s["objects"][0]["front"]["types"] = json!(["artifact"]);
    s["objects"][0]["front"]["subtypes"] = json!(["Fortification"]);
    s["objects"][1]["front"]["types"] = json!(["land"]);
    let out = resolve(&s, target(), json!([]));
    assert_eq!(card(&out, 1)["status"]["attachedTo"], 2);
    s["objects"][1]["controller"] = json!(1);
    assert_eq!(
        run(&s, json!([activate(target())]), "illegal")["reason"],
        "illegalTarget"
    );
}

#[test]
fn transfigure_sacrifices_before_equal_creature_enters() {
    let mut s = state("battlefield", json!("transfigure"));
    s["objects"][3]["front"]["manaValue"] = json!(3);
    let out = resolve(&s, search(), json!([1]));
    assert_eq!(card(&out, 1)["zone"], "graveyard");
    assert_eq!(card(&out, 3)["zone"], "battlefield");
    assert_eq!(card(&out, 4)["zone"], "library");
}

#[test]
fn reinforce_discards_and_places_printed_counters() {
    let out = resolve(&state("hand", json!({"reinforce":2})), target(), json!([]));
    assert_eq!(card(&out, 1)["zone"], "graveyard");
    assert_eq!(card(&out, 2)["status"]["plus"], 2);
}

#[test]
fn level_up_adds_level_not_power() {
    let out = simple(&state("battlefield", json!("levelUp")));
    assert_eq!(card(&out, 1)["status"]["active23"]["level"], 1);
    assert_eq!(card(&out, 1)["status"]["plus"], 0);
}

#[test]
fn scavenge_uses_exiled_power() {
    let out = resolve(&state("graveyard", json!("scavenge")), target(), json!([]));
    assert_eq!(card(&out, 1)["zone"], "exile");
    assert_eq!(card(&out, 2)["status"]["plus"], 3);
}

#[test]
fn outlast_taps_then_grows() {
    let mut s = state("battlefield", json!("outlast"));
    let out = simple(&s);
    assert_eq!(card(&out, 1)["status"]["tapped"], true);
    assert_eq!(card(&out, 1)["status"]["plus"], 1);
    s["objects"][0]["status"] = json!({"sick":true});
    assert_eq!(
        run(&s, json!([activate(json!({}))]), "illegal")["reason"],
        "summoningSickness"
    );
}
