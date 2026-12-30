mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn state() -> Value {
    json!({"players":[{"life":20},{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,"nextId":100,"objects":[]})
}

fn effect(i: Value) -> Value {
    json!({"type":"choices22","instruction":i})
}

fn command(effects: Vec<Value>, choices: &[usize]) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects},"choices":choices})
}

fn cli(input: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let out = child.wait_with_output().unwrap();
    let v = ruling::response(&out.stdout);
    assert_eq!(v["status"], status, "{v}");
    assert_eq!(
        out.status.code(),
        Some(i32::from(matches!(
            status,
            "invalidRequest" | "illegal" | "invalidState"
        )))
    );
    v
}

fn run(s: &Value, actions: Vec<Value>, status: &str) -> Value {
    cli(
        json!({"version":8,"operation":"adjudicate","state":s,"actions":actions}),
        status,
    )
}

fn gain(p: u8, n: u64) -> Value {
    json!({"type":"change","subject":{"player":p},"kind":"gainLife","amount":n})
}

fn card(id: u64, zone: &str, owner: u8) -> Value {
    let mut o = json!({"id":id,"card":id,"owner":owner,"zone":zone,"front":{"name":"Shown","types":["artifact"]}});
    if zone == "battlefield" {
        o["controller"] = json!(owner);
    }
    o
}

fn events<'a>(out: &'a Value, name: &str) -> Vec<&'a Value> {
    out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["event"] == name)
        .map(|v| &v["details"])
        .collect()
}

#[test]
fn vote_rotates_from_specified_seat_and_replays_whole_ballots() {
    let mut s = state();
    let mut listener = card(1, "battlefield", 0);
    listener["front"]["triggers"] = json!([{"event":"voted","controlled":true,"effects":[]}]);
    s["objects"] = json!([listener]);
    let v = effect(
        json!({"kind":"vote","start":2,"extra":[{"player":2,"count":1}],"options":[
        {"choice":{"object":1},"effects":[gain(0,3)]},{"choice":{"label":"rest"}}],"tie":[gain(1,1)]}),
    );
    let decide =
        |answers: &[usize], status| run(&s, vec![command(vec![v.clone()], answers)], status);
    let first = decide(&[], "choiceRequired");
    let second = decide(&[0], "choiceRequired");
    let later = decide(&[0, 1], "choiceRequired");
    assert_eq!(first["actor"], 2);
    assert_eq!(second["options"][0]["ballots"], json!([]));
    assert_eq!(later["actor"], 0);
    assert_eq!(
        later["options"][0]["ballots"],
        json!([{"player":2,"choices":[{"object":1},{"label":"rest"}]}])
    );
    assert_eq!(later["events"], json!([]));
    let done = decide(&[0, 1, 0, 0], "applied");
    assert_eq!(events(&done, "voteResult")[0]["totals"], json!([3, 1]));
    assert_eq!(done["state"]["players"][0]["life"], 23);
    assert_eq!(done["state"]["stack"].as_array().unwrap().len(), 1);
    assert_eq!(
        decide(&[0, 1, 0, 1], "applied")["state"]["players"][1]["life"],
        21
    );
    assert_eq!(decide(&[0, 1, 99], "illegal")["events"], json!([]));
}

#[test]
fn villainous_repeats_each_apnap_branch_even_if_part_is_impossible() {
    let mut s = state();
    s["objects"] = json!([card(1, "battlefield", 2)]);
    let v = effect(
        json!({"kind":"villainous","players":[{"player":2,"branches":[[],[{"type":"sacrifice","player":2,"subject":{"object":1}},gain(2,1)]]},
        {"player":0,"additional":1,"branches":[[{"type":"sacrifice","subject":{"object":8}},gain(0,2)],[gain(1,3)]]}]}),
    );
    let later = run(
        &s,
        vec![command(vec![v.clone()], &[0, 1])],
        "choiceRequired",
    );
    assert_eq!(later["actor"], 2);
    assert_eq!(later["events"], json!([]));
    let done = run(&s, vec![command(vec![v], &[0, 1, 1])], "applied");
    let trace: Vec<_> = done["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| match e["event"].as_str()? {
            "villainousChoice" => Some(e["details"]["player"].clone()),
            "change" => Some(e["details"]["target"].clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        trace,
        json!([0,{"player":0},0,{"player":1},2,{"player":2}])
            .as_array()
            .unwrap()
            .clone()
    );
    assert!(events(&done, "voted").is_empty());
    assert_eq!(done["state"]["objects"][0]["zone"], "graveyard");
}

#[test]
fn travel_filters_objects_and_freezes_directions_before_counter_replacements() {
    let mut s = state();
    let mut objects = vec![
        card(1, "battlefield", 0),
        card(2, "exile", 0),
        card(3, "battlefield", 1),
        card(4, "exile", 0),
        card(5, "exile", 1),
        card(6, "battlefield", 0),
    ];
    for o in &mut objects[..5] {
        o["status"] = json!({"time":1});
    }
    for i in [1, 4] {
        objects[i]["front"]["keywords"] = json!(["suspend"]);
    }
    s["objects"] = json!(objects);
    s["replacements"] =
        json!([{"id":91,"kind":"time","target":{"object":1},"rewrite":{"multiply":2}}]);
    let v = effect(json!({"kind":"timeTravel","subject":"controller"}));
    let later = run(&s, vec![command(vec![v.clone()], &[1])], "choiceRequired");
    assert_eq!(later["options"][2], json!({"remove":2}));
    assert_eq!(later["events"], json!([]));
    let done = run(&s, vec![command(vec![v.clone()], &[1, 2])], "applied");
    assert_eq!(done["state"]["objects"][0]["status"]["time"], 3);
    assert!(done["state"]["objects"][1]["status"].get("time").is_none());
    assert_eq!(events(&done, "timeTravel")[0]["selected"], json!([1, 2]));
    assert_eq!(
        run(&s, vec![command(vec![v], &[0, 0])], "applied")["state"]["objects"][0]["status"]
            ["time"],
        1
    );
}

#[test]
fn empower_reuses_qualified_token_and_enforces_negative_loyalty_costs() {
    let mut s = state();
    let mut other = card(1, "battlefield", 0);
    other["front"] = json!({"types":["planeswalker"],"subtypes":["Jace"]});
    other["status"] = json!({"loyalty":1});
    s["objects"] = json!([other, card(2, "library", 0)]);
    let empower = |n| effect(json!({"kind":"empowerJace","subject":"controller","count":n}));
    let done = run(
        &s,
        vec![command(vec![empower(2), empower(3)], &[])],
        "applied",
    );
    let o = &done["state"]["objects"][0];
    assert_eq!(events(&done, "tokenCreated").len(), 1);
    assert_eq!(o["status"]["loyalty"], 5);
    assert_eq!(o["front"]["colors"], json!([1]));
    assert_eq!(o["front"]["abilities"][0]["effects"][0]["type"], "surveil");
    let activate = |i| json!({"actor":0,"action":{"type":"activate","source":o["id"],"ability":i,"proposal":{}}});
    let paid = run(&done["state"], vec![activate(1)], "applied");
    assert_eq!(paid["state"]["objects"][0]["status"]["loyalty"], 2);
    let passes = (0..3)
        .map(|p| json!({"actor":p,"action":{"type":"pass"}}))
        .collect();
    let drawn = run(&paid["state"], passes, "applied");
    assert_eq!(drawn["state"]["players"][0]["draws"], 1);
    assert_eq!(
        run(&drawn["state"], vec![activate(0)], "illegal")["rule"],
        "606.3"
    );
    let mut low = done["state"].clone();
    low["objects"][0]["status"]["loyalty"] = json!(2);
    assert_eq!(run(&low, vec![activate(1)], "illegal")["rule"], "606.6");
}

#[test]
fn reveal_scope_limits_private_answers_and_shuffle_retires_disclosed_identity() {
    let mut s = state();
    s["objects"] = json!([card(7, "library", 0), card(8, "library", 0)]);
    let choice = effect(json!({"kind":"villainous","players":[{"player":1,"branches":[[],[]]}]}));
    let look =
        |p| effect(json!({"kind":"reveal","viewer":p,"card":{"object":7},"during":[choice]}));
    let seen = run(&s, vec![command(vec![look(1)], &[])], "choiceRequired");
    let unseen = run(&s, vec![command(vec![look(0)], &[])], "choiceRequired");
    assert_eq!(seen["shown"][0]["front"]["name"], "Shown");
    assert!(unseen.get("shown").is_none());
    assert_eq!(unseen["options"], json!(["A", "B"]));
    let shuffle = json!({"type":"special","instruction":{"kind":"shuffle","subject":"controller","permutation":[1,0]}});
    let nested = effect(json!({"kind":"reveal","card":{"object":7},"during":[shuffle]}));
    let outer = effect(json!({"kind":"reveal","card":{"object":7},"during":[nested]}));
    let done = run(&s, vec![command(vec![outer], &[])], "applied");
    assert_eq!(events(&done, "reveal").len(), 2);
    assert_eq!(done["state"]["objects"][0]["id"], 8);
    assert_eq!(done["state"]["objects"][1]["id"], 100);
    assert_eq!(done["state"]["objects"][1]["card"], 7);
    assert_eq!(events(&done, "revealEndedByReorder").len(), 1);
}

#[test]
fn reveal_cost_and_trigger_keep_hand_visible_until_both_frames_leave() {
    let mut s = state();
    let mut spell = card(1, "hand", 0);
    spell["front"] = json!({"types":["sorcery"],"spell":{"cost":{"special":[{"type":"revealHand","kind":"artifact"}]}}});
    let mut listener = card(3, "battlefield", 0);
    listener["front"]["triggers"] = json!([{"event":"revealed","effects":[]}]);
    s["objects"] = json!([spell, card(2, "hand", 0), listener]);
    let cast =
        json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{"specialObjects":[2]}}});
    let pending = run(&s, vec![cast], "applied");
    let stack = pending["state"]["stack"].as_array().unwrap();
    assert_eq!(stack.len(), 2);
    assert!(stack.iter().all(|f| f["revealed"] == json!([2])));
    let view = |state: &Value| {
        cli(
            json!({"version":8,"operation":"view","state":state,"viewer":1}),
            "applied",
        )
    };
    let hand = |s: &Value| {
        view(s)["view"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["zone"] == "hand")
            .count()
    };
    assert_eq!(hand(&pending["state"]), 1);
    let passes = || {
        (0..3)
            .map(|p| json!({"actor":p,"action":{"type":"pass"}}))
            .collect()
    };
    let spell = run(&pending["state"], passes(), "applied");
    assert_eq!(hand(&spell["state"]), 1);
    let done = run(&spell["state"], passes(), "applied");
    assert_eq!(hand(&done["state"]), 0);
    assert!(done["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["id"] == 2 && o["zone"] == "hand"));
}

#[test]
fn malformed_electorate_rolls_back_only_the_failing_command() {
    let vote = effect(
        json!({"kind":"vote","start":0,"options":[{"choice":{"number":1}}],
        "extra":[{"player":1,"count":1},{"player":1,"count":2}]}),
    );
    let done = run(
        &state(),
        vec![
            command(vec![gain(1, 1)], &[]),
            command(vec![gain(1, 5), vote], &[]),
        ],
        "illegal",
    );
    assert_eq!(done["rule"], "701.38d");
    assert_eq!(done["committed"], 1);
    assert_eq!(done["state"]["players"][1]["life"], 21);
    assert_eq!(events(&done, "change").len(), 1);
}

#[test]
fn empower_offers_only_controlled_jace_planeswalker_tokens() {
    let mut s = state();
    let mut tokens = Vec::new();
    for id in 1..=4 {
        let mut o = card(id, "battlefield", u8::from(id == 4));
        o["front"] = json!({"types":["planeswalker"],"name":"Not the subtype","subtypes":["Jace"]});
        o["token"] = json!(id != 3);
        o["status"] = json!({"loyalty":1});
        tokens.push(o);
    }
    s["objects"] = json!(tokens);
    let v = effect(json!({"kind":"empowerJace","subject":"controller","count":2}));
    let pending = run(&s, vec![command(vec![v.clone()], &[])], "choiceRequired");
    assert_eq!(pending["options"], json!([1, 2]));
    assert_eq!(pending["events"], json!([]));
    let done = run(&s, vec![command(vec![v], &[1])], "applied");
    assert_eq!(done["state"]["objects"][1]["status"]["loyalty"], 3);
    assert!(events(&done, "tokenCreated").is_empty());
}
