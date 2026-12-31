mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, status: &str) -> Value {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let input = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    serde_json::to_writer(cli.stdin.take().unwrap(), &input).unwrap();
    let output = cli.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(output.status.success(), status == "applied");
    out
}

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "nextId":100,"step":"declareAttackers","objects":[
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":4,"toughness":4}},
        {"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":2,"toughness":3}},
        {"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield",
         "front":{"types":["creature"],"power":3,"toughness":2,"combat24":{"additionalBlocks":1}}}]})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn block(ids: &[u8]) -> Value {
    let blocks: Vec<_> = ids
        .iter()
        .map(|id| json!({"blocker":3,"attacker":id}))
        .collect();
    json!({"actor":1,"action":{"type":"block","blocks":blocks}})
}

#[test]
fn simultaneous_band_blocks_are_unique_and_share_lethal_before_walker_spill() {
    let mut s = game();
    s["objects"][0]["front"]["keywords"] = json!(["trampleOverPlaneswalkers"]);
    s["objects"][1]["front"]["battle23"] = json!(["banding"]);
    s["objects"][2]["front"]["combat24"]["blockLife"] = json!(1);
    s["objects"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":4,"card":4,"owner":1,"controller":1,
        "zone":"battlefield","front":{"types":["planeswalker"]},"status":{"loyalty":3}}));
    let attack = json!({"actor":0,"action":{"type":"attack","attacks":[
        {"attacker":1,"defender":{"object":4},"battle23":{"band":7}},
        {"attacker":2,"defender":{"object":4},"battle23":{"band":7}}]}});
    let actions = json!([attack, pass(0), pass(1), block(&[1, 2]), pass(0), pass(1)]);

    let out = run(&s, actions, "applied");

    assert_eq!(
        out["state"]["combat"]["blocks"],
        block(&[1, 2])["action"]["blocks"]
    );
    // The blocker and planeswalker enter the same graveyard together (404.3).
    let damage = json!({"actor":0,"choices":[0],"action":{"type":"assign","hits":[
        {"source":1,"victim":{"player":1},"amount":1},
        {"source":1,"victim":{"object":4},"amount":3},
        {"source":2,"victim":{"object":3},"amount":2},
        {"source":3,"victim":{"object":1},"chooser":0,"amount":3}]}});
    let result = run(&out["state"], json!([damage]), "applied");
    assert_eq!(result["state"]["players"][1]["life"], 18);
}

#[test]
fn provoke_counts_only_reachable_edges_for_a_multi_blocker_defending_a_siege() {
    for ability in [
        json!("shadow"),
        json!("fear"),
        json!("intimidate"),
        json!("skulk"),
        json!({"landwalk":{"subtype":"Island"}}),
    ] {
        let mut s = game();
        s["step"] = json!("declareBlockers");
        s["objects"][1]["front"]["battle23"] = json!([ability]);
        s["objects"].as_array_mut().unwrap().extend([
            json!({"id":4,"card":4,"owner":0,"controller":0,"zone":"battlefield",
                "front":{"types":["battle"],"subtypes":["Siege"]},"status":{"defense":4,"protector":1}}),
            json!({"id":5,"card":5,"owner":1,"controller":1,"zone":"battlefield",
                "front":{"types":["land"],"subtypes":["Island"]}}),
        ]);
        s["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}},
            {"attacker":2,"defender":{"object":4}}],"battle23":[{"attacker":2,"blocker":3}]});
        s["combatRules"] = json!([{"kind":"mustBlockAttacker","attacker":1,"blocker":3}]);

        let out = run(&s, json!([block(&[1])]), "applied");

        assert_eq!(out["state"]["combat"]["blocked"], json!([1]));
        assert_eq!(
            run(&s, json!([block(&[1, 2])]), "illegal")["rule"],
            "509.1b"
        );
        s["objects"][1]["front"]["battle23"] = json!([]);
        assert_eq!(run(&s, json!([block(&[1])]), "illegal")["rule"], "509.1c");
    }
}

#[test]
fn provoked_blockers_need_no_subset_search_when_menace_exceeds_the_cap() {
    let mut s = game();
    s["step"] = json!("declareBlockers");
    s["objects"][0]["front"]["keywords"] = json!(["menace"]);
    s["objects"][0]["front"]["combat24"] = json!({"maximumBlockers":1});
    let mut pairs = Vec::new();
    for id in 3..=13 {
        let mut blocker = s["objects"][2].clone();
        blocker["id"] = json!(id);
        blocker["card"] = json!(id);
        if id != 3 {
            s["objects"].as_array_mut().unwrap().push(blocker);
        }
        pairs.push(json!({"attacker":1,"blocker":id}));
    }
    s["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}],"battle23":pairs});

    let out = run(&s, json!([block(&[])]), "applied");

    assert_eq!(out["state"]["combat"]["declared"], true);
}

#[test]
fn failed_enlist_attack_restores_recruit_and_spending_protected_red_updates_history() {
    let mut s = game();
    s["objects"][0]["front"]["battle23"] = json!(["enlist"]);
    s["objects"][0]["front"]["combat24"] = json!({"attackTax":1});
    let attack = json!({"actor":0,"action":{"type":"attack","attacks":[
        {"attacker":1,"defender":{"player":1},"battle23":{"enlist":[2]}}]}});

    let failed = run(&s, json!([attack]), "illegal");

    assert_eq!(failed["rule"], "508.1j");
    assert_eq!(failed["state"]["objects"][1]["status"]["tapped"], false);
    assert_eq!(failed["events"], json!([]));
    s["players"][0]["mana"] = json!([0, 0, 0, 1, 0, 0]);
    s["players"][0]["battle23"] = json!(1);
    let paid = run(&s, json!([attack, pass(0), pass(1)]), "applied");
    assert_eq!(paid["evaluated"][0]["front"]["power"], 6);
    assert_eq!(paid["state"]["players"][0]["mana"][3], 0);
    assert!(paid["state"]["players"][0].get("battle23").is_none());
}

#[test]
fn encore_requires_only_an_untaxed_legal_attack_after_crew() {
    let mut s = game();
    s["step"] = json!("beginningCombat");
    s["objects"][0]["token"] = json!(true);
    s["objects"][0]["status"] = json!({"active23":{"encore":1}});
    s["objects"][0]["front"]["types"] = json!(["artifact"]);
    s["objects"][0]["front"]["abilities"] = json!([{"active23":{"crew":2},"cost":{}}]);
    s["objects"][1]["front"]["keywords"] = json!(["mustAttack"]);
    s["objects"][2]["front"]["combat24"] = json!({"taxAttackingController":1});
    let crew = json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,
        "proposal":{"active23":{"tap":[2]}}}});
    let skip = json!({"actor":0,"action":{"type":"attack","attacks":[]}});
    let ready = run(
        &s,
        json!([crew, pass(0), pass(1), pass(0), pass(1)]),
        "applied",
    );
    let mut state = ready["state"].clone();

    let out = run(&state, json!([skip]), "applied");

    assert_eq!(out["state"]["combat"]["attacks"], json!([]));
    state["layers"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":50,"timestamp":50,
        "selector":{"object":3},"changes":["loseAbilities"]}));
    assert_eq!(run(&state, json!([skip]), "illegal")["rule"], "508.1d");
    let attack = json!({"actor":0,"action":{"type":"attack","attacks":[
        {"attacker":1,"defender":{"player":1}}]}});
    assert_eq!(
        run(&state, json!([attack]), "applied")["state"]["objects"][1]["status"]["tapped"],
        true
    );
}
