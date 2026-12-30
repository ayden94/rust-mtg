mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn state(objects: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,
        "turn":2,"nextId":100,"objects":objects})
}

fn run(state: Value, actions: Value, expected: &str) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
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
    let result = child.wait_with_output().unwrap();
    let out = ruling::response(&result.stdout);
    assert_eq!(out["status"], expected, "{out}");
    assert_eq!(result.status.code(), Some(i32::from(expected == "illegal")));
    out
}

fn special(instruction: Value, choices: &[usize]) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"apply",
        "effects":[{"type":"special","instruction":instruction}]}})
}

fn objects(out: &Value) -> &[Value] {
    out["state"]["objects"].as_array().unwrap()
}

fn cards(out: &Value, zone: &str) -> Vec<u64> {
    objects(out)
        .iter()
        .filter(|o| o["zone"] == zone)
        .map(|o| o["card"].as_u64().unwrap())
        .collect()
}

#[test]
fn treasure_requires_color_and_sacrifices_immediately_without_a_frame() {
    let create = special(json!({"kind":"createTreasure","subject":"controller"}), &[]);
    let mana = json!({"actor":0,"action":{"type":"mana","source":100}});
    let mut actions = json!([create, mana]);

    let pending = run(state(json!([])), actions.clone(), "choiceRequired");
    assert_eq!(pending["options"], json!([0, 1, 2, 3, 4]));
    assert_eq!(objects(&pending)[0]["status"]["tapped"], false);
    actions[1]["choices"] = json!([5]);
    let bad = run(state(json!([])), actions.clone(), "illegal");
    assert_eq!(bad["state"], pending["state"]);
    actions[1]["choices"] = json!([4]);
    let out = run(state(json!([])), actions, "applied");

    assert!(objects(&out).is_empty());
    assert_eq!(out["state"]["stack"], json!([]));
    assert_eq!(
        out["state"]["players"][0]["mana"],
        json!([0, 0, 0, 0, 1, 0])
    );
}

#[test]
fn treasure_in_cast_window_restores_token_on_wrong_payment() {
    let before = state(json!([{"id":1,"card":1,"owner":0,"zone":"hand",
        "front":{"types":["instant"],"manaCost":{"required":[0,1,0,0,0,0]}}}]));
    let create = special(json!({"kind":"createTreasure","subject":"controller"}), &[]);
    let mut actions = json!([create,{"actor":0,"choices":[0],"action":{"type":"cast","card":1,
        "proposal":{"manaSources":[100],"payment":[0,1,0,0,0,0]}}}]);

    let bad = run(before.clone(), actions.clone(), "illegal");
    assert_eq!(bad["committed"], 1);
    assert_eq!(cards(&bad, "hand"), [1]);
    assert_eq!(objects(&bad)[0]["status"]["tapped"], false);
    actions[1]["choices"] = json!([1]);
    let out = run(before, actions, "applied");

    assert_eq!(cards(&out, "stack"), [1]);
    assert!(cards(&out, "battlefield").is_empty());
    assert_eq!(out["state"]["players"][0]["mana"][1], 0);
}

#[test]
fn investigation_and_clue_cost_stack_separately_before_draw() {
    let mut before = state(json!([
        {"id":1,"card":1,"owner":0,"zone":"library","front":{}},
        {"id":2,"card":2,"owner":0,"zone":"battlefield","controller":0,"front":{
            "types":["artifact"],"triggers":[
                {"event":"investigated","controlled":true,"effects":[
                    {"type":"change","subject":"controller","kind":"gainLife","amount":1}]},
                {"event":"sacrificedClue","controlled":true,"effects":[
                    {"type":"change","subject":"controller","kind":"gainLife","amount":2}]}
            ]}}
    ]));
    before["players"][0]["mana"] = json!([2, 0, 0, 0, 0, 0]);
    let first = special(json!({"kind":"investigate","subject":"controller"}), &[]);
    let activate = json!({"actor":0,"action":{"type":"activate","source":100,
        "ability":0,"proposal":{"payment":[2,0,0,0,0,0]}}});
    let a = json!({"actor":0,"action":{"type":"pass"}});
    let b = json!({"actor":1,"action":{"type":"pass"}});

    let mid = run(
        before.clone(),
        json!([first, a, b, activate, a, b]),
        "applied",
    );
    assert_eq!(mid["state"]["players"][0]["life"], 23);
    assert_eq!(mid["state"]["players"][0]["draws"], 0);
    assert_eq!(mid["state"]["stack"][0]["source"], 100);
    let out = run(
        before.clone(),
        json!([first, a, b, activate, a, b, a, b]),
        "applied",
    );
    assert_eq!(cards(&out, "hand"), [1]);
    let clue = special(
        json!({"kind":"create","token":"clue","subject":"controller"}),
        &[],
    );
    let destroy = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"destroy","subject":{"object":100}}]}});
    let other = run(before, json!([clue, destroy]), "applied");
    assert_eq!(other["state"]["stack"], json!([]));
}

fn action(instruction: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[{"type":"action","instruction":instruction}]}})
}

#[test]
fn play_routes_lands_without_stack_and_spells_through_priority_and_costs() {
    let before = state(json!([
        {"id":1,"card":1,"zone":"hand","owner":0,"front":{"types":["land"],"manaLane":2}},
        {"id":2,"card":2,"zone":"hand","owner":0,"front":{"types":["instant"],"manaCost":{"generic":1}}},
        {"id":3,"card":3,"zone":"hand","owner":0,"front":{"types":["land"]}}
    ]));
    let land = json!({"actor":0,"action":{"type":"play","card":1}});
    let spell = json!({"actor":0,"action":{"type":"play","card":2,"proposal":{
        "manaSources":[100],"payment":[0,0,1,0,0,0]}}});
    let extra = json!({"actor":0,"action":{"type":"play","card":3}});

    let denial = run(before.clone(), json!([land, extra]), "illegal");
    assert_eq!(denial["committed"], 1);
    assert_eq!(denial["state"]["stack"], json!([]));
    let priority = run(
        before.clone(),
        json!([land,{"actor":0,"action":{"type":"pass"}},spell]),
        "illegal",
    );
    assert_eq!(priority["rule"], "117.1");
    let out = run(before, json!([land, spell]), "applied");

    assert_eq!(out["state"]["players"][0]["landsPlayed"], 1);
    assert_eq!(cards(&out, "stack"), [2]);
    assert_eq!(out["evaluated"][0]["status"]["tapped"], true);
}

#[test]
fn zone_exchange_freezes_both_sets_including_empty_and_refuses_foreign_or_missing_cards() {
    let before = state(json!([
        {"id":1,"card":1,"zone":"hand","owner":0,"front":{}},
        {"id":2,"card":2,"zone":"exile","owner":1,"front":{}}
    ]));
    let mut swap = json!({"kind":"exchangeZones","subject":"controller",
        "first":{"zone":"hand"},"second":{"zone":"exile"}});
    for id in [2, 77] {
        swap["second"]["cards"] = json!([id]);
        let out = run(before.clone(), json!([action(swap.clone())]), "applied");
        assert_eq!(out["state"]["nextId"], 100);
        assert_eq!(cards(&out, "hand"), [1]);
    }
    swap["second"]["cards"] = json!([]);
    let out = run(before, json!([action(swap)]), "applied");
    assert!(cards(&out, "hand").is_empty());
    assert_eq!(cards(&out, "exile"), [1, 2]);
    assert_eq!(objects(&out)[0]["id"], 100);
}

#[test]
fn life_exchange_sets_base_power_not_counters_and_prohibition_blocks_both_legs() {
    let mut before = state(json!([{"id":1,"card":1,"zone":"battlefield","controller":0,
        "owner":0,"status":{"plus":1},"front":{"types":["creature"],"power":3,"toughness":2}}]));
    let swap = action(json!({"kind":"exchangeLifeStat","player":"controller",
        "creature":{"object":1},"stat":"power"}));

    let out = run(before.clone(), json!([swap]), "applied");
    assert_eq!(out["state"]["players"][0]["life"], 4);
    assert_eq!(out["evaluated"][0]["front"]["power"], 21);
    before["players"][0]["cantLoseLife"] = json!(true);
    before["players"][1]["life"] = json!(10);
    let life = action(json!({"kind":"exchangeLife","first":"controller","second":{"player":1}}));
    let blocked = run(before, json!([swap, life]), "applied");
    assert_eq!(blocked["state"]["players"][0]["life"], 20);
    assert_eq!(blocked["state"]["players"][1]["life"], 10);
    assert_eq!(blocked["evaluated"][0]["front"]["power"], 4);
}

#[test]
fn text_exchange_moves_activations_but_not_granted_keywords_or_characteristics() {
    let mut before = state(json!([
        {"id":1,"card":1,"zone":"battlefield","controller":0,"owner":0,
         "front":{"types":["creature"],"power":1,"toughness":3,"keywords":["flying"]}},
        {"id":2,"card":2,"zone":"battlefield","controller":0,"owner":0,
         "front":{"types":["creature"],"power":4,"toughness":3,"abilities":[{"cost":{},"effects":[
            {"type":"change","subject":"controller","kind":"gainLife","amount":2}]}]}}
    ]));
    before["layers"] =
        json!([{"id":9,"timestamp":3,"selector":{"object":1},"changes":[{"grant":"haste"}]}]);
    let swap = action(json!({"kind":"exchangeText","first":{"object":1},"second":{"object":2}}));
    let activate =
        json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}});

    let out = run(
        before,
        json!([swap,activate,{"actor":0,"action":{"type":"pass"}},
        {"actor":1,"action":{"type":"pass"}}]),
        "applied",
    );

    assert_eq!(out["state"]["players"][0]["life"], 22);
    assert_eq!(out["evaluated"][0]["front"]["keywords"], json!(["haste"]));
    assert_eq!(out["evaluated"][1]["front"]["keywords"], json!(["flying"]));
    assert_eq!(out["evaluated"][0]["front"]["power"], 1);
}

fn library() -> Value {
    state(json!([
        {"id":1,"card":11,"zone":"library","owner":0,"front":{"types":["land"]}},
        {"id":2,"card":12,"zone":"library","owner":0,"front":{"types":["instant"]}},
        {"id":3,"card":13,"zone":"library","owner":0,"front":{"types":["land"]}},
        {"id":4,"card":14,"zone":"graveyard","owner":0,"front":{}}
    ]))
}

#[test]
fn portion_search_shows_only_looked_cards_and_keeps_found_cards_out_of_shuffle() {
    let search = json!({"kind":"searchMany","subject":"controller","count":2,"filter":"any",
        "portion":2,"destination":"top","permutation":[2,0,1]});
    let pending = run(
        library(),
        json!([special(search.clone(), &[])]),
        "choiceRequired",
    );
    assert_eq!(pending["options"], json!([1, 2]));
    assert_eq!(pending["shown"].as_array().unwrap().len(), 2);
    assert_eq!(pending["events"], json!([]));

    let out = run(library(), json!([special(search, &[1])]), "applied");

    assert_eq!(cards(&out, "library"), [12, 11, 13]);
    let events = out["events"].as_array().unwrap();
    assert_eq!(
        events.iter().find(|e| e["event"] == "shuffle").unwrap()["details"]["count"],
        1
    );
    assert!(!events.iter().any(|e| e["event"] == "reveal"));
}

#[test]
fn unrestricted_search_finds_shortfall_and_quality_may_stop_after_one() {
    let mut search = json!({"kind":"searchMany","subject":"controller","count":4,"filter":"any"});
    let all = run(
        library(),
        json!([special(search.clone(), &[0, 1])]),
        "applied",
    );
    assert_eq!(cards(&all, "hand").len(), 3);
    assert!(cards(&all, "library").is_empty());

    search["filter"] = json!({"type":"land"});
    let one = run(
        library(),
        json!([special(search.clone(), &[2, 0])]),
        "applied",
    );
    assert_eq!(cards(&one, "hand"), [13]);
    assert_eq!(cards(&one, "library"), [11, 12]);
    search["filter"] = json!("undefined");
    let none = run(library(), json!([special(search, &[])]), "applied");
    assert!(cards(&none, "hand").is_empty());
}

#[test]
fn shuffle_into_uses_fresh_identity_and_rejects_bad_permutation_atomically() {
    let mut shuffle = json!({"kind":"shuffleInto","subject":"controller",
        "cards":[{"object":4},{"object":88}],"permutation":[3,1,1,0]});
    let bad = run(library(), json!([special(shuffle.clone(), &[])]), "illegal");
    assert_eq!(cards(&bad, "graveyard"), [14]);
    assert_eq!(bad["state"]["nextId"], 100);
    shuffle["permutation"] = json!([3, 1, 2, 0]);

    let out = run(library(), json!([special(shuffle, &[])]), "applied");

    assert_eq!(cards(&out, "library"), [14, 12, 13, 11]);
    assert_eq!(objects(&out)[0]["id"], 100);
}

#[test]
fn missing_shuffle_objects_and_empty_search_still_trigger_but_zero_scry_does_not() {
    for (event, instruction) in [
        (
            "shuffled",
            json!({"kind":"shuffleInto","subject":"controller","cards":[{"object":77}],"permutation":[]}),
        ),
        (
            "searched",
            json!({"kind":"searchMany","subject":"controller","count":3,"filter":"any","portion":0}),
        ),
    ] {
        let before = state(
            json!([{"id":1,"card":1,"zone":"battlefield","owner":0,"controller":0,
            "front":{"types":["artifact"],"triggers":[{"event":event,"effects":[
                {"type":"change","subject":"controller","kind":"gainLife","amount":3}]},
                {"event":"scried","effects":[]}]}}]),
        );
        let zero = json!({"actor":0,"action":{"type":"apply","effects":[
            {"type":"scry","subject":"controller","count":0}]}});
        let out = run(
            before,
            json!([special(instruction,&[]),zero,
            {"actor":0,"action":{"type":"pass"}},{"actor":1,"action":{"type":"pass"}}]),
            "applied",
        );
        assert_eq!(out["state"]["players"][0]["life"], 23);
        assert_eq!(out["state"]["stack"], json!([]));
    }
}

#[test]
fn tap_and_untap_only_change_the_opposite_status() {
    let before = state(
        json!([{"id":1,"card":1,"zone":"battlefield","owner":0,"controller":0,
        "front":{"types":["artifact"]}}]),
    );
    let tap = json!({"type":"tap","subject":{"object":1}});
    let untap = json!({"type":"untap","subject":{"object":1}});
    let commands = json!([{"actor":0,"action":{"type":"apply","effects":[tap,tap,untap,untap]}}]);

    let out = run(before, commands, "applied");

    assert_eq!(objects(&out)[0]["status"]["tapped"], false);
    let transitions = out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "tapStatus")
        .map(|e| e["details"]["tapped"].as_bool().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(transitions, [true, false]);
}
