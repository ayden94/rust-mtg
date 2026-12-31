#[path = "teams26/keywords.rs"]
mod keywords;
mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn cli(input: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let result = ruling::response(&output.stdout);
    assert_eq!(result["status"], status, "{result}");
    result
}

fn run(state: &Value, actions: Value, status: &str) -> Value {
    cli(
        json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
        status,
    )
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn archenemy() -> Value {
    let deck: Vec<_> = (1..=20)
        .map(|id| json!({"id":id,"name":format!("Scheme-{id}"),"cardType":"scheme"}))
        .collect();
    json!({"players":[{"team":7,"life":40},{"team":4,"life":20},{"team":4,"life":20}],
        "active":0,"priority":0,"turn":1,"step":"draw","variant":"teams","teams26":{},
        "objects":[],"nextId":50,"formats26":{"supplement":{
            "format":{"kind":"archenemy","archenemy":0,"deck":deck},
            "scripts":[{"card":1,"event":[{"type":"change","kind":"gainLife",
                "subject":"controller","amount":3}]}]}}})
}

#[test]
fn motion_survives_hero_primary_departure_and_resolves_after_one_pass_per_team() {
    let game = archenemy();
    let entered = run(&game, json!([pass(0), pass(2)]), "applied");
    assert_eq!(entered["state"]["stack"][0]["source"], 50);

    let resolved = run(
        &entered["state"],
        json!([{"actor":1,"action":{"type":"concede"}},pass(0),pass(2)]),
        "applied",
    );

    let state = &resolved["state"];
    assert_eq!(state["players"][0]["life"], 43);
    assert_eq!(state["priority"], 0);
    assert_eq!(state["stack"], json!([]));
    assert_eq!(
        state["formats26"]["supplement"]["format"]["deck"][19]["id"],
        1
    );
}

#[test]
fn active_heroes_order_listeners_but_controller_targets_before_scheme_trigger() {
    let mut game = archenemy();
    game["turn"] = json!(2);
    game["step"] = json!("untap");
    game["active"] = json!(1);
    game["priority"] = json!(1);
    let s = &mut game["formats26"]["supplement"];
    let mut scheme = s["format"]["deck"].as_array_mut().unwrap().remove(0);
    scheme["cardType"] = json!("ongoingScheme");
    s["format"]["exposed"] = json!([scheme]);
    s["active"] = json!([{"card":1,"source":49,"timestamp":1}]);
    s["scripts"][0]["text"] = json!({"triggers":[{"event":"upkeep","effects":[]}]});
    game["objects"] = json!([
        {"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
            "front":{"triggers":[{"event":"upkeep","effects":[]}]}},
        {"id":2,"card":2,"owner":2,"controller":2,"zone":"battlefield",
            "front":{"triggers":[{"event":"upkeep","target":"player","effects":[]}]}}
    ]);
    let check = |choices: Value| json!([{"actor":2,"action":{"type":"check"},"choices":choices}]);
    let order = run(&game, check(json!([])), "choiceRequired");
    assert_eq!(order["actor"], 1);
    assert_eq!(order["rule"], "805.7");
    let target = run(&order["state"], check(json!([1])), "choiceRequired");
    assert_eq!(target["actor"], 2);
    assert_eq!(target["state"], order["state"]);
    assert_eq!(target["events"], json!([]));

    let done = run(&target["state"], check(json!([1, 2])), "applied");

    let stack = &done["state"]["stack"];
    assert_eq!(stack[0]["source"], 49);
    assert_eq!(stack[1]["source"], 1);
    assert_eq!(stack[2]["controller"], 2);
    assert_eq!(stack[2]["targets"], json!([{"player":0}]));
}

#[test]
fn mixed_turn_systems_stop_before_private_choices_or_actions() {
    let mut individual = archenemy();
    individual["teams26"] = Value::Null;
    let mut ranged = archenemy();
    ranged["seats26"] = json!({"kind":"unequal","radii":[1,1,1]});
    let mut draft = archenemy();
    draft["formats26"] = json!({"draft":{"round":4,"rounds":[],"piles":[[],[],[]]}});

    let mut markers = individual.clone();
    markers["seats26"] = json!({"kind":"grandMelee"});
    let mut shared = ranged.clone();
    shared["formats26"] = Value::Null;
    shared["seats26"] = json!({"kind":"grandMelee"});
    for (game, rule) in [
        (individual, "904.2"),
        (ranged, "801.2"),
        (draft, "905.3"),
        (markers, "801.2"),
        (shared, "801.2"),
    ] {
        let result = run(&game, json!([pass(0)]), "unsupported");

        assert_eq!(result["rule"], rule);
        assert!(result.get("state").is_none());
    }
}

#[test]
fn last_team_member_takes_priority_at_bit_31_after_primary_leaves() {
    let mut game = archenemy();
    game["formats26"] = Value::Null;
    game["players"] = json!((0..32)
        .map(|s| json!({"life":20,"team":u8::from(s >= 30)}))
        .collect::<Vec<_>>());
    game["step"] = json!("endStep");

    let result = run(
        &game,
        json!([{"actor":30,"action":{"type":"concede"}},pass(29),pass(31)]),
        "applied",
    );

    assert_eq!(result["state"]["active"], 31);
    assert_eq!(result["state"]["priority"], 31);
    assert_eq!(result["state"]["step"], "upkeep");
}

#[test]
fn observer_31_sees_wrapped_neighbor_but_not_second_seat() {
    let mut game = melee("upkeep");
    game["seats26"] = json!({"kind":"unequal","radii":vec![1;32]});
    game["objects"] = json!([{"id":1,"card":1,"owner":31,"controller":31,"zone":"battlefield",
        "front":{"triggers":[{"event":"gainLife","target":"opponent","effects":[]}]}}]);
    let gain = |actor| {
        json!({"actor":actor,"action":{"type":"apply","effects":[
        {"type":"change","subject":"controller","kind":"gainLife","amount":1}]}})
    };

    let choice = run(&game, json!([gain(1), gain(0)]), "choiceRequired");

    assert_eq!(choice["committed"], 1);
    assert_eq!(choice["actor"], 31);
    assert_eq!(choice["options"], json!([{"player":0},{"player":30}]));
}

#[test]
fn pending_pick_view_has_neither_future_turn_nor_other_seats_private_cards() {
    let packs: Vec<_> = (1..=3)
        .map(|id| json!([{"id":id,"front":{"types":["land"],"name":format!("Private-{id}")}}]))
        .collect();
    let game = json!({"players":[{},{},{}],"active":2,"priority":2,"turn":1,"nextId":1,"objects":[],
        "formats26":{"draft":{"round":3,"rounds":[packs],"piles":[[],[],[]]}}});
    let picked = run(
        &game,
        json!([{"actor":1,"action":{"type":"draftPick"}}]),
        "applied",
    );

    let observer = cli(
        json!({"version":8,"operation":"view","state":picked["state"],"viewer":0}),
        "applied",
    );

    let view = &observer["view"];
    assert!(view.get("priority").is_none() && view.get("active").is_none());
    assert_eq!(view["formats26"]["pack"][0]["front"]["name"], "Private-1");
    assert_eq!(view["formats26"]["piles"][1]["cards"], json!([]));
    for hidden in ["Private-2", "Private-3"] {
        assert!(!observer.to_string().contains(hidden));
    }
}

fn melee(step: &str) -> Value {
    let others: Vec<_> = (1..8)
        .map(|i| json!({"number":i+1,"active":4*i-1,"turn":2,"priority":4*i-1,"step":"upkeep"}))
        .collect();
    json!({"players":vec![json!({"life":20});32],"active":31,"priority":31,"turn":2,
        "step":step,"nextId":10,"objects":[],
        "seats26":{"kind":"grandMelee","markers":{"focus":1,"others":others}}})
}

#[test]
fn highest_seat_attack_passes_wrap_locally_while_another_marker_keeps_its_pass() {
    let mut game = melee("declareAttackers");
    game["combatRules"] = json!([{"kind":"attackerLimit","player":31,"maximum":1}]);
    game["objects"] = json!([{"id":1,"card":1,"owner":31,"controller":31,"zone":"battlefield",
        "front":{"types":["creature"],"power":1,"toughness":1}}]);
    let actions = json!([{"actor":3,"marker":2,"action":{"type":"pass"}},
        {"actor":31,"marker":1,"action":{"type":"attack","attacks":[{"attacker":1,"defender":{"player":0}}]}},
        pass(31),pass(0),pass(30)]);

    let result = run(&game, actions, "applied");

    assert_eq!(result["state"]["step"], "declareBlockers");
    let other = &result["state"]["seats26"]["markers"]["others"][0];
    assert_eq!(other["priority"], 4);
    assert_eq!(other["passed"], json!([3]));
}

#[test]
fn highest_seat_cleanup_discards_before_marker_waits_for_leading_turn() {
    let mut game = melee("cleanup");
    game["players"][31]["maxHand"] = json!(0);
    game["objects"] = json!([{"id":1,"card":1,"owner":31,"zone":"hand","front":{}}]);

    let result = run(
        &game,
        json!([{"actor":31,"action":{"type":"cleanup","discard":[1]}}]),
        "applied",
    );

    assert_eq!(result["state"]["objects"][0]["zone"], "graveyard");
    assert_eq!(result["state"]["active"], 3);
    let turns = result["state"]["seats26"]["markers"]["others"]
        .as_array()
        .unwrap();
    let waiting = turns.iter().find(|t| t["number"] == 1).unwrap();
    assert_eq!(waiting["active"], 0);
    assert_eq!(waiting["blocked"], true);
}
