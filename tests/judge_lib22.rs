mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":1,
    "nextId":100,"objects":[
        {"owner":0,"id":1,"card":11,"zone":"library","front":{"name":"A","manaValue":2}},
        {"owner":1,"id":2,"card":12,"zone":"library","front":{"name":"B","manaValue":3}},
        {"owner":0,"id":3,"card":13,"zone":"library","front":{"name":"C","manaValue":5}},
        {"owner":1,"id":4,"card":14,"zone":"library","front":{"name":"D","manaValue":7}}
    ]})
}

fn run(state: &Value, effects: Value, answers: &[usize], status: &str) -> Value {
    let input = json!({"version":8,"operation":"adjudicate","state":state,
        "actions":[{"actor":0,"choices":answers,"action":{"type":"apply","effects":effects}}]});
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
    let result = child.wait_with_output().unwrap();
    let out = ruling::response(&result.stdout);
    assert_eq!(out["status"], status, "{out}");
    out
}

fn apply(state: &Value, instruction: &Value, answers: &[usize], status: &str) -> Value {
    run(
        state,
        json!([{"type":"lib22","instruction":instruction}]),
        answers,
        status,
    )
}

fn cards(out: &Value, player: u8, zone: &str) -> Vec<u64> {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["owner"] == player && o["zone"] == zone)
        .map(|o| o["card"].as_u64().unwrap())
        .collect()
}

fn events<'a>(out: &'a Value, name: &str) -> Vec<&'a Value> {
    out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == name)
        .map(|e| &e["details"])
        .collect()
}

fn doubled() -> Value {
    let mut state = game();
    state["replacements"] = json!([{"id":20,"kind":"mill","once":true,"rewrite":{"multiply":2}}]);
    state
}

#[test]
fn mill_shortfall_forces_decline_but_mandatory_mill_moves_available_cards() {
    let optional = json!({"kind":"mill","subject":"controller","count":3,"optional":true});
    let plain = json!({"type":"mill","subject":"controller","count":3});
    let wrapped = json!([{"type":"optional","effects":[plain]}]);

    let skipped = apply(&game(), &optional, &[], "applied");
    let rejected = apply(&game(), &optional, &[1], "illegal");
    let legacy = run(&game(), wrapped, &[], "applied");
    let forced = run(&game(), json!([plain]), &[1], "applied");

    assert!(events(&skipped, "mill").is_empty());
    assert_eq!(rejected["events"], json!([]));
    assert_eq!(cards(&legacy, 0, "library"), [11, 13]);
    assert_eq!(cards(&forced, 0, "graveyard"), [13, 11]);
    assert_eq!(events(&forced, "mill")[0]["milled"], 2);
}

#[test]
fn replacement_mill_sums_public_answers_before_life_replacement() {
    let mut state = doubled();
    state["replacements"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":21,"kind":"gainLife","rewrite":{"add":2}}));
    let mill = json!({"kind":"mill","subject":{"player":1},"count":1,"follow":"gainManaValue"});

    let pending = apply(&state, &mill, &[], "choiceRequired");
    let done = apply(&state, &mill, &[0], "applied");

    assert_eq!(pending["actor"], 1);
    assert_eq!(
        pending["state"]["replacements"].as_array().unwrap().len(),
        2
    );
    assert_eq!(events(&done, "millAnswers")[0]["answers"], json!([3, 7]));
    assert_eq!(done["state"]["players"][0]["life"], 32);
    assert_eq!(done["state"]["replacements"].as_array().unwrap().len(), 1);
}

#[test]
fn mill_one_uses_controller_choice_over_fresh_public_ids_and_rolls_back_bad_index() {
    let mill = json!({"kind":"mill","subject":{"player":1},"count":1,
        "destination":"exile","follow":"returnOne"});

    let pending = apply(&doubled(), &mill, &[], "choiceRequired");
    let bad = apply(&doubled(), &mill, &[2], "illegal");
    let done = apply(&doubled(), &mill, &[1], "applied");

    assert_eq!(pending["actor"], 0);
    assert_eq!(pending["options"], json!([101, 100]));
    assert_eq!(pending["state"], bad["state"]);
    assert_eq!(bad["events"], json!([]));
    assert_eq!(bad["state"]["nextId"], 100);
    assert_eq!(cards(&done, 1, "hand"), [14]);
    assert_eq!(cards(&done, 1, "exile"), [12]);
    assert_eq!(events(&done, "moved")[2]["oldId"], 100);
}

#[test]
fn mill_each_tracks_every_public_successor_but_drops_hidden_ones() {
    let mut mill = json!({"kind":"mill","subject":"controller","count":1,"follow":"returnEach"});
    let returned = apply(&doubled(), &mill, &[0], "applied");
    mill["follow"] = json!("permitCast");
    let granted = apply(&doubled(), &mill, &[1], "applied");
    mill["destination"] = json!("hand");
    let hidden = apply(&doubled(), &mill, &[], "applied");

    assert_eq!(cards(&returned, 0, "hand").len(), 2);
    assert_eq!(events(&returned, "moved").len(), 4);
    assert_eq!(granted["state"]["permissions"][0]["object"], 101);
    assert_eq!(granted["state"]["permissions"][1]["object"], 100);
    assert_eq!(events(&hidden, "mill")[0]["public"], json!([]));
    assert!(events(&hidden, "castPermission").is_empty());
}

#[test]
fn replaced_ordinary_mill_redirects_and_prevented_mill_has_no_follow_up() {
    let mut state = doubled();
    state["replacements"][0]["rewrite"] = json!({"redirect":{"player":1}});
    let plain = json!([{"type":"mill","subject":"controller","count":1}]);
    let redirected = run(&state, plain, &[], "applied");
    state["replacements"][0]["rewrite"] = json!("prevent");
    let mill = json!({"kind":"mill","subject":"controller","count":1,"follow":"gainManaValue"});
    let prevented = apply(&state, &mill, &[], "applied");

    assert_eq!(cards(&redirected, 1, "graveyard"), [12]);
    assert!(events(&prevented, "millAnswers").is_empty());
    assert_eq!(cards(&prevented, 0, "library"), [11, 13]);
}

#[test]
fn simultaneous_scry_shows_only_own_cards_then_moves_both_libraries() {
    let scry = json!({"kind":"scry","players":[1,0],"count":1});

    let first = apply(&game(), &scry, &[], "choiceRequired");
    let second = apply(&game(), &scry, &[1], "choiceRequired");
    let bad = apply(&game(), &scry, &[1, 2], "illegal");
    let done = apply(&game(), &scry, &[1, 1], "applied");

    assert_eq!(first["actor"], 0);
    assert_eq!(first["shown"][0]["object"], 1);
    assert_eq!(second["actor"], 1);
    assert_eq!(second["shown"].as_array().unwrap().len(), 1);
    assert_eq!(second["shown"][0]["object"], 2);
    assert_eq!(second["state"], first["state"]);
    assert_eq!(bad["state"], first["state"]);
    assert_eq!(cards(&done, 0, "library"), [13, 11]);
    assert_eq!(cards(&done, 1, "library"), [14, 12]);
    assert_eq!(done["state"]["nextId"], 100);
    assert_eq!(events(&done, "scry").len(), 2);
}

#[test]
fn simultaneous_search_defers_reveals_and_keeps_portion_and_picks_private() {
    let search = json!({"kind":"search","players":[1,0],"count":1,
        "filter":{"manaValueAtMost":4},"portion":1,"reveal":true});

    let first = apply(&game(), &search, &[], "choiceRequired");
    let second = apply(&game(), &search, &[1], "choiceRequired");
    let done = apply(&game(), &search, &[1, 0], "applied");

    assert_eq!(first["options"], json!([null, 1]));
    assert_eq!(second["options"], json!([null, 2]));
    assert_eq!(second["shown"].as_array().unwrap().len(), 1);
    assert_eq!(second["shown"][0]["object"], 2);
    assert_eq!(second["events"], json!([]));
    assert_eq!(events(&done, "search").len(), 2);
    assert_eq!(events(&done, "reveal").len(), 1);
    assert_eq!(cards(&done, 0, "hand"), [11]);
    assert!(cards(&done, 1, "hand").is_empty());
    assert_eq!(done["events"][1]["event"], "choice");
}

#[test]
fn simultaneous_actions_reject_duplicate_or_missing_players_before_choices() {
    for players in [json!([0, 0]), json!([1, 8]), json!([])] {
        let search = json!({"kind":"search","players":players,"count":1,"filter":"any"});
        let scry = json!({"kind":"scry","players":players,"count":1});
        for instruction in [search, scry] {
            let bad = apply(&game(), &instruction, &[], "illegal");
            assert_eq!(bad["reason"], "libraryParticipants");
            assert_eq!(bad["events"], json!([]));
        }
    }
}

#[test]
fn outside_search_may_decline_even_any_and_never_offers_another_players_cards() {
    let mut state = game();
    state["outsideCards"] = json!([
        {"owner":1,"card":20,"front":{"name":"Private","types":["land"]}},
        {"owner":0,"card":21,"front":{"name":"Mine","types":["land"]}},
        {"owner":0,"card":22,"front":{"types":["instant"]}}
    ]);
    let mut search =
        json!({"kind":"searchOutside","subject":"controller","filter":{"type":"land"}});

    let pending = apply(&state, &search, &[], "choiceRequired");
    let rejected = apply(&state, &search, &[2], "illegal");
    let done = apply(&state, &search, &[1], "applied");
    search["filter"] = json!("any");
    let decline = apply(&state, &search, &[0], "applied");

    assert_eq!(pending["options"].as_array().unwrap().len(), 2);
    assert_eq!(pending["options"][1]["card"], 21);
    assert!(!pending["options"].to_string().contains("Private"));
    assert_eq!(rejected["state"], pending["state"]);
    assert_eq!(cards(&done, 0, "hand"), [21]);
    assert_eq!(done["state"]["objects"][0]["id"], 100);
    assert_eq!(done["state"]["outsideCards"].as_array().unwrap().len(), 2);
    assert!(events(&done, "reveal").is_empty());
    assert!(events(&done, "search").is_empty());
    assert_eq!(
        decline["state"]["outsideCards"],
        pending["state"]["outsideCards"]
    );
}

#[test]
fn outside_search_missing_pool_stops_and_commander_cannot_import() {
    let search =
        json!({"kind":"searchOutside","subject":"controller","filter":"any","reveal":true});
    let missing = apply(&game(), &search, &[], "unsupported");
    let mut state = game();
    state["outsideCards"] = json!([{"owner":0,"card":30,"front":{}}]);
    let shown = apply(&state, &search, &[1], "applied");
    state["variant"] = json!("commander");
    let blocked = apply(&state, &search, &[], "applied");

    assert_eq!(missing["reason"], "outsidePool");
    assert_eq!(events(&shown, "reveal").len(), 1);
    assert!(cards(&blocked, 0, "hand").is_empty());
}

#[test]
fn simultaneous_shuffles_compose_permutations_and_reject_late_bad_witness() {
    let mut shuffle = json!({"kind":"shuffle","subject":"controller","permutations":[[1,0],[0,0]]});
    let bad = apply(&game(), &shuffle, &[], "illegal");
    shuffle["permutations"][1] = json!([1, 0]);
    let done = apply(&game(), &shuffle, &[], "applied");

    assert_eq!(bad["events"], json!([]));
    assert_eq!(cards(&bad, 0, "library"), [11, 13]);
    assert_eq!(cards(&done, 0, "library"), [11, 13]);
    assert_eq!(cards(&done, 1, "library"), [12, 14]);
    assert_eq!(events(&done, "shuffle").len(), 2);
}

#[test]
fn successive_shuffles_apply_noncommuting_swaps_in_supplied_order() {
    let mut state = game();
    state["objects"].as_array_mut().unwrap().push(json!({
        "owner":0,"id":5,"card":15,"zone":"library","front":{"name":"E"}
    }));
    let shuffle = json!({"kind":"shuffle","subject":"controller",
        "permutations":[[1,0,2],[0,2,1]]});

    let out = apply(&state, &shuffle, &[], "applied");

    assert_eq!(cards(&out, 0, "library"), [13, 15, 11]);
    assert_eq!(cards(&out, 1, "library"), [12, 14]);
}

#[test]
fn empty_library_completions_stack_once_per_scry_search_or_shuffle_effect() {
    for (signal, instruction) in [
        ("scried", json!({"kind":"scry","players":[0,1],"count":1})),
        (
            "searched",
            json!({"kind":"search","players":[0,1],"count":1,"filter":"any"}),
        ),
        (
            "shuffled",
            json!({"kind":"shuffle","subject":"controller","permutations":[[],[]]}),
        ),
    ] {
        let mut state = game();
        state["objects"] = json!([{"id":9,"card":19,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"types":["artifact"],"triggers":[{"event":signal,"effects":[]}]}}]);

        let out = apply(&state, &instruction, &[0], "applied");

        assert_eq!(out["state"]["stack"].as_array().unwrap().len(), 2);
    }
}
