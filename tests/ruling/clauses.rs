use super::run;
use serde_json::{json, Value};

fn request(objects: Value, actions: Value) -> Value {
    json!({"version":8,"operation":"adjudicate","state":{
        "players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "nextId":10,"objects":objects
    },"actions":actions})
}

fn permanent(id: u64, face: Value) -> Value {
    json!({"owner":0,"controller":0,"card":id,"id":id,"zone":"battlefield","front":face})
}

#[test]
fn first_pass_hands_off_without_advancing_the_phase() {
    let input = request(json!([]), json!([{"actor":0,"action":{"type":"pass"}}]));

    let out = run(&input);

    assert_eq!(out["state"]["priority"], 1);
    assert_eq!(out["state"]["passed"], json!([0]));
    assert_eq!(out["state"]["step"], "precombatMain");
}

#[test]
fn second_land_play_preserves_the_first_and_leaves_the_second_in_hand() {
    let land = |id| json!({"owner":0,"id":id,"card":id,"zone":"hand","front":{"types":["land"]}});
    let play = |id| json!({"actor":0,"action":{"type":"playLand","object":id}});
    let input = request(json!([land(1), land(2)]), json!([play(1), play(2)]));

    let out = run(&input);

    assert_eq!(out["status"], "illegal");
    assert_eq!(out["committed"], 1);
    assert_eq!(out["state"]["objects"][0]["zone"], "battlefield");
    assert_eq!(out["state"]["objects"][1]["zone"], "hand");
}

#[test]
fn self_fight_marks_twice_the_power() {
    let body = permanent(1, json!({"types":["creature"],"power":3,"toughness":7}));
    let input = request(
        json!([body]),
        json!([{"actor":0,"action":{"type":"apply","effects":[
            {"type":"fight","first":{"object":1},"second":{"object":1}}
        ]}}]),
    );

    let out = run(&input);

    assert_eq!(out["state"]["objects"][0]["status"]["damage"], 6);
}

#[test]
fn fortification_requires_a_land_host() {
    let fort = permanent(
        2,
        json!({"types":["artifact"],"subtypes":["Fortification"]}),
    );
    let attach = json!([{"actor":0,"action":{"type":"apply","effects":[
        {"type":"attach","item":{"object":2},"host":{"object":1}}
    ]}}]);
    for (kind, expected) in [("land", json!(1)), ("artifact", Value::Null)] {
        let host = permanent(1, json!({"types":[kind]}));

        let out = run(&request(json!([host, fort]), attach.clone()));

        assert_eq!(out["status"], "applied");
        assert_eq!(out["state"]["objects"][1]["status"]["attachedTo"], expected);
    }
}

#[test]
fn state_check_detaches_an_object_that_is_not_an_attachment() {
    let mut item = permanent(2, json!({"types":["artifact"]}));
    item["status"] = json!({"attachedTo":1});
    let host = permanent(1, json!({"types":["land"]}));
    let input = request(
        json!([host, item]),
        json!([{"actor":0,"action":{"type":"check"}}]),
    );

    let out = run(&input);

    assert_eq!(out["events"][0]["event"], "detached");
    assert_eq!(
        out["state"]["objects"][1]["status"]["attachedTo"],
        Value::Null
    );
}

#[test]
fn nonspell_aura_entry_can_choose_a_shrouded_host_without_targeting() {
    let host = permanent(
        1,
        json!({"types":["creature"],"toughness":3,"keywords":["shroud"]}),
    );
    let other = permanent(3, json!({"types":["creature"],"toughness":2}));
    let aura = json!({"id":2,"card":2,"owner":0,"zone":"graveyard",
        "front":{"types":["enchantment"],"subtypes":["Aura"],"enchant":"creature"}});
    let mut input = request(
        json!([host, aura, other]),
        json!([{"actor":0,"action":{"type":"move","object":2,"zone":"battlefield","player":0,"bottom":false}}]),
    );
    let prompt = run(&input);
    assert_eq!(prompt["options"], json!([1, 3]));
    input["actions"][0]["choices"] = json!([0]);

    let out = run(&input);

    assert_eq!(out["state"]["objects"][0]["status"]["attachedTo"], 1);
}

#[test]
fn shroud_prevents_even_the_controllers_targeted_spell() {
    let host = permanent(1, json!({"types":["creature"],"toughness":3}));
    let spell = json!({"id":2,"card":2,"owner":0,"zone":"hand","front":{"types":["instant"],
        "spell":{"cost":{},"targetKind":"creature","minTargets":1,"maxTargets":1}}});
    let mut input = request(
        json!([host, spell]),
        json!([{"actor":0,"action":{"type":"cast","card":2,"proposal":{"targets":[{"object":1}]}}}]),
    );
    assert_eq!(run(&input)["status"], "applied");
    input["state"]["objects"][0]["front"]["keywords"] = json!(["shroud"]);

    let out = run(&input);

    assert_eq!(out["reason"], "illegalTarget");
    assert_eq!(out["committed"], 0);
}

#[test]
fn protection_moves_only_the_matching_aura_to_the_graveyard() {
    let host = permanent(
        1,
        json!({"types":["creature"],"toughness":3,"protection":[{"color":0}]}),
    );
    let aura = |id, color| {
        let mut card = permanent(
            id,
            json!({"types":["enchantment"],"subtypes":["Aura"],"enchant":"creature","colors":[color]}),
        );
        card["status"] = json!({"attachedTo":1});
        card
    };
    let input = request(
        json!([host, aura(2, 0), aura(3, 1)]),
        json!([{"actor":0,"action":{"type":"check"}}]),
    );

    let out = run(&input);

    let objects = out["state"]["objects"].as_array().unwrap();
    let zone = |card| &objects.iter().find(|o| o["card"] == card).unwrap()["zone"];
    assert_eq!(zone(2), "graveyard");
    assert_eq!(zone(3), "battlefield");
}

#[test]
fn protection_rejects_only_a_matching_blocker() {
    let attacker = permanent(
        1,
        json!({"types":["creature"],"toughness":3,"protection":[{"color":2}]}),
    );
    let blocker = json!({"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
        "front":{"types":["creature"],"colors":[3],"toughness":3}});
    let mut input = request(
        json!([attacker, blocker]),
        json!([{"actor":1,"action":{"type":"block","blocks":[{"blocker":2,"attacker":1}]}}]),
    );
    input["state"]["step"] = json!("declareBlockers");
    input["state"]["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}]});
    assert_eq!(run(&input)["status"], "applied");
    input["state"]["objects"][1]["front"]["colors"] = json!([2]);

    let out = run(&input);

    assert_eq!(out["reason"], "ineligibleBlock");
    assert_eq!(out["committed"], 0);
}
