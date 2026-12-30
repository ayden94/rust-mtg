mod ruling;
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn state() -> Value {
    let creature = |id: u64, seat: u8| {
        json!({"id":id,"card":id,"owner":seat,"controller":seat,"zone":"battlefield",
        "front":{"types":["creature"],"power":2,"toughness":4}})
    };
    json!({"players":[{"life":12},{"life":20}],"active":0,"priority":0,"nextId":100,"turn":2,
        "objects":[creature(1,0),creature(2,1)]})
}
fn run(game: &Value, commands: Vec<Value>) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(
            json!({"version":8,"operation":"adjudicate","state":game,"actions":commands})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let r = ruling::response(&output.stdout);
    assert_eq!(
        output.status.code(),
        Some(i32::from(matches!(
            r["status"].as_str(),
            Some("illegal" | "invalidRequest" | "invalidState")
        ))),
        "{r}"
    );
    r
}
fn op(subject: Value, action: Value) -> Value {
    json!({"type":"status22","instruction":{"subject":subject,"action":action}})
}
fn obj(id: u64, action: Value) -> Value {
    op(json!({"object":id}), action)
}
fn cmd(actor: u8, action: Value) -> Value {
    json!({"actor":actor,"action":action})
}
fn apply(actor: u8, effects: Vec<Value>, choices: &[usize]) -> Value {
    json!({"actor":actor,"action":{"type":"apply","effects":effects},"choices":choices})
}
fn pass(actor: u8) -> Value {
    cmd(actor, json!({"type":"pass"}))
}
fn checked(r: Value) -> Value {
    assert_eq!(r["status"], "applied", "{r}");
    r
}

#[test]
fn signed_stats_freeze_additive_deltas_before_base_changes() {
    let mut g = state();
    g["objects"][0]["front"]["power"] = json!(-2);
    for (name, bonus) in [("doubleStats", -2), ("tripleStats", -4)] {
        let shape = json!({name:{"power":true,"toughness":true}});
        let set = json!({"type":"modify","subject":{"object":1},"change":{"set":{"power":7,"toughness":3}}});
        let r = checked(run(&g, vec![apply(0, vec![obj(1, shape), set], &[])]));
        assert_eq!(r["evaluated"][0]["front"]["power"], 7 + bonus);
        assert_eq!(r["evaluated"][0]["front"]["toughness"], 3 - 2 * bonus);
    }
}

#[test]
fn doubling_uses_signed_life_single_mana_lane_and_existing_counter_kind() {
    let mut g = state();
    g["players"][0] = json!({"life":-3,"cantLose":true,"poison":2,"mana":[0,3,0,0,1,0]});
    g["objects"][0]["status"] = json!({"plus":2,"loyalty":3});
    let r = checked(run(
        &g,
        vec![apply(
            0,
            vec![
                op(json!("controller"), json!("doubleLife")),
                op(json!("controller"), json!({"doubleMana":1})),
                op(json!("controller"), json!({"doubleCounters":"poison"})),
                obj(1, json!({"doubleCounters":"plus"})),
            ],
            &[],
        )],
    ));
    let p = &r["state"]["players"][0];
    assert_eq!(p["life"], -6);
    assert_eq!(p["poison"], 4);
    assert_eq!(p["mana"], json!([0, 6, 0, 0, 1, 0]));
    let s = &r["state"]["objects"][0]["status"];
    assert_eq!(s["plus"], 4);
    assert_eq!(s["loyalty"], 3);
}

#[test]
fn damage_doubling_rewrites_only_the_named_fighters_packet() {
    let g = state();
    let fight = json!({"type":"fight","first":{"object":1},"second":{"object":2}});
    let r = checked(run(
        &g,
        vec![apply(0, vec![obj(1, json!("doubleDamage")), fight], &[])],
    ));
    assert!(r["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["id"] == 1 && o["status"]["damage"] == 2));
    assert!(r["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["card"] == 2 && o["zone"] == "graveyard"));
    let hits: Vec<_> = r["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "damage")
        .collect();
    assert_eq!(hits.len(), 2);
}

#[test]
fn goad_deduplicates_each_player_and_maximizes_defender_requirements() {
    let mut g = state();
    g["players"] = json!([{"life":20},{"life":20},{"life":20},{"life":20}]);
    let mut current = g;
    for actor in [1, 1, 2] {
        current["priority"] = json!(actor);
        current = checked(run(
            &current,
            vec![apply(actor, vec![obj(1, json!("goad"))], &[])],
        ))["state"]
            .clone();
    }
    assert_eq!(current["objects"][0]["status"]["goadedBy"], json!([1, 2]));
    current["step"] = json!("declareAttackers");
    current["priority"] = json!(0);
    let attack = |s| {
        cmd(
            0,
            json!({"type":"attack","attacks":[{"attacker":1,"defender":{"player":s}}]}),
        )
    };
    let bad = run(&current, vec![attack(1)]);
    assert_eq!(bad["rule"], "508.1d");
    assert_eq!(bad["state"]["objects"][0]["status"]["tapped"], false);
    assert_eq!(
        checked(run(&current, vec![attack(3)]))["state"]["objects"][0]["status"]["tapped"],
        true
    );
}

#[test]
fn regeneration_distinguishes_destruction_from_sacrifice_and_zero_toughness() {
    let mut g = state();
    g["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}],"hadAttackers":true});
    let destroy = json!({"type":"destroy","subject":{"object":1}});
    let shield = obj(1, json!("regenerate"));
    let r = checked(run(
        &g,
        vec![apply(0, vec![shield.clone(), destroy.clone()], &[])],
    ));
    assert_eq!(r["state"]["combat"]["attacks"], json!([]));
    assert_eq!(r["state"]["objects"][0]["status"]["tapped"], true);
    let again = checked(run(&r["state"], vec![apply(0, vec![destroy.clone()], &[])]));
    assert!(again["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["card"] == 1 && o["zone"] == "graveyard"));
    for effect in [
        json!({"type":"sacrifice","subject":{"object":1}}),
        json!({"type":"modify","subject":{"object":1},"change":{"set":{"power":1,"toughness":0}}}),
    ] {
        let out = checked(run(&g, vec![apply(0, vec![shield.clone(), effect], &[])]));
        assert!(out["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["card"] == 1 && o["zone"] == "graveyard"));
    }
    g["objects"][0]["front"]["keywords"] = json!(["cantRegenerate"]);
    let out = checked(run(&g, vec![apply(0, vec![shield, destroy], &[])]));
    assert!(out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .any(|o| o["card"] == 1 && o["zone"] == "graveyard"));
}

#[test]
fn static_regeneration_replaces_successive_lethal_hits_without_consumption() {
    let mut g = state();
    g["objects"][0]["front"]["keywords"] = json!(["staticRegeneration"]);
    let hit = apply(
        0,
        vec![json!({"type":"change","subject":{"object":1},"kind":"damage","amount":5})],
        &[],
    );
    let r = checked(run(&g, vec![hit.clone(), hit]));
    assert_eq!(r["state"]["objects"][0]["status"]["damage"], 0);
    assert_eq!(
        r["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["event"] == "regenerated")
            .count(),
        2
    );
}

#[test]
fn detain_blocks_declarations_and_both_activation_paths_until_next_turn() {
    let mut g = state();
    g["objects"][0]["front"]["manaLane"] = json!(0);
    g["objects"][0]["front"]["abilities"] = json!([{"cost":{}}]);
    g["priority"] = json!(1);
    let mut st =
        checked(run(&g, vec![apply(1, vec![obj(1, json!("detain"))], &[])]))["state"].clone();
    st["priority"] = json!(0);
    for action in [
        json!({"type":"mana","source":1}),
        json!({"type":"activate","source":1,"ability":0,"proposal":{}}),
    ] {
        assert_eq!(run(&st, vec![cmd(0, action)])["rule"], "701.35a");
    }
    st["step"] = json!("declareAttackers");
    assert_eq!(
        run(
            &st,
            vec![cmd(
                0,
                json!({"type":"attack","attacks":[{"attacker":1,"defender":{"player":1}}]})
            )]
        )["rule"],
        "508.1a"
    );
    st["step"] = json!("declareBlockers");
    st["active"] = json!(1);
    st["combat"] = json!({"attacks":[{"attacker":2,"defender":{"player":0}}]});
    assert_eq!(
        run(
            &st,
            vec![cmd(
                0,
                json!({"type":"block","blocks":[{"blocker":1,"attacker":2}]})
            )]
        )["rule"],
        "509.1b"
    );
    st["active"] = json!(0);
    st["step"] = json!("endStep");
    st["combat"] = json!({});
    let r = checked(run(&st, vec![pass(0), pass(1)]));
    assert_eq!(r["state"]["active"], 1);
    assert!(r["state"]["objects"][0]["status"]["detainedBy"].is_null());
}

#[test]
fn monstrosity_remembers_x_and_endure_uses_controller_choice_atomically() {
    let mut g = state();
    let fx = vec![
        op(json!("source"), json!({"monstrosity":"announcedX"})),
        op(json!("source"), json!({"monstrosity":9})),
        op(json!("source"), json!({"endure":"monstrousX"})),
    ];
    g["stack"] =
        json!([{"source":1,"controller":0,"spell":false,"targets":[],"announcedX":3,"effects":fx}]);
    let action = |answers: &[usize]| json!({"actor":1,"action":{"type":"pass"},"choices":answers});
    let pending = run(&g, vec![pass(0), action(&[])]);
    assert_eq!(pending["status"], "choiceRequired");
    assert_eq!(pending["state"]["objects"][0]["status"]["plus"], 0);
    assert!(pending["state"]["objects"][0]["status"]["monstrousCount"].is_null());
    for (choice, plus, objects) in [(0, 3, 3), (1, 6, 2)] {
        let r = checked(run(&g, vec![pass(0), action(&[choice])]));
        let s = &r["state"]["objects"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == 1)
            .unwrap()["status"];
        assert_eq!(s["plus"], plus);
        assert_eq!(s["monstrousCount"], 3);
        let field = r["state"]["objects"].as_array().unwrap();
        assert_eq!(field.len(), objects);
        if choice == 0 {
            let token = field.iter().find(|o| o["token"] == true).unwrap();
            assert_eq!(token["front"]["subtypes"], json!(["Spirit"]));
            assert_eq!(token["front"]["colors"], json!([0]));
            assert_eq!(token["front"]["power"], 3);
            assert_eq!(token["front"]["toughness"], 3);
        }
    }
    let zero = checked(run(
        &g,
        vec![apply(1, vec![obj(1, json!({"endure":0}))], &[])],
    ));
    assert_eq!(zero["state"]["objects"].as_array().unwrap().len(), 2);
}

#[test]
fn suspicion_grants_removable_noncopyable_abilities_and_enforces_menace() {
    let g = state();
    let suspect = obj(1, json!("suspect"));
    let copy = json!({"type":"copy","subject":{"object":2},"from":{"object":1}});
    let mut st = checked(run(
        &g,
        vec![apply(0, vec![suspect.clone(), suspect, copy], &[])],
    ))["state"]
        .clone();
    let key = st["objects"][0]["status"]["suspectedLayer"]
        .as_u64()
        .unwrap();
    assert_eq!(
        st["layers"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["id"] == key)
            .count(),
        1
    );
    assert!(st["objects"][1]["status"]["suspectedLayer"].is_null());
    st["step"] = json!("declareBlockers");
    st["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}]});
    let block = cmd(
        1,
        json!({"type":"block","blocks":[{"attacker":1,"blocker":2}]}),
    );
    assert_eq!(run(&st, vec![block.clone()])["rule"], "702.111b");
    st["step"] = json!("precombatMain");
    let mut clear = checked(run(
        &st,
        vec![apply(0, vec![obj(1, json!("clearSuspicion"))], &[])],
    ))["state"]
        .clone();
    clear["step"] = json!("declareBlockers");
    assert_eq!(run(&clear, vec![block])["status"], "applied");
}

#[test]
fn suspicion_and_monstrosity_do_not_follow_copies_or_zone_changes() {
    let g = state();
    let change = |effect| apply(0, vec![effect], &[]);
    let granted = checked(run(
        &g,
        vec![apply(
            0,
            vec![
                obj(1, json!("suspect")),
                obj(1, json!({"monstrosity":0})),
                json!({"type":"copy","subject":{"object":2},"from":{"object":1}}),
            ],
            &[],
        )],
    ));
    assert_eq!(granted["evaluated"][1]["front"]["keywords"], json!([]));
    assert!(granted["state"]["objects"][1]["status"]["monstrousCount"].is_null());
    let mut st = granted["state"].clone();
    st["active"] = json!(1);
    st["step"] = json!("declareBlockers");
    st["combat"] = json!({"attacks":[{"attacker":2,"defender":{"player":0}}]});
    assert_eq!(
        run(
            &st,
            vec![cmd(
                0,
                json!({"type":"block","blocks":[{"attacker":2,"blocker":1}]})
            )]
        )["rule"],
        "509.1b"
    );
    let silenced = checked(run(
        &granted["state"],
        vec![change(
            json!({"type":"modify","subject":{"object":1},"change":"loseAbilities"}),
        )],
    ));
    assert_eq!(silenced["evaluated"][0]["front"]["keywords"], json!([]));
    assert!(silenced["state"]["objects"][0]["status"]["suspectedLayer"].is_number());
    let gone = checked(run(
        &silenced["state"],
        vec![cmd(
            0,
            json!({"type":"move","object":1,"zone":"exile","player":0,"bottom":false}),
        )],
    ));
    let exile = gone["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == 1)
        .unwrap();
    assert!(exile["status"]["suspectedLayer"].is_null());
    assert!(exile["status"]["monstrousCount"].is_null());
}

#[test]
fn cleanup_clears_shields_but_extra_turn_expires_only_its_own_goad() {
    let mut g = state();
    g["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    g["step"] = json!("endStep");
    g["extraTurns"] = json!([2]);
    let g = checked(run(
        &g,
        vec![
            apply(1, vec![obj(1, json!("goad"))], &[]),
            apply(
                2,
                vec![obj(1, json!("goad")), obj(1, json!("regenerate"))],
                &[],
            ),
        ],
    ))["state"]
        .clone();
    let r = checked(run(&g, vec![pass(0), pass(1), pass(2)]));
    assert_eq!(r["state"]["active"], 2);
    let s = &r["state"]["objects"][0]["status"];
    assert_eq!(s["goadedBy"], json!([1]));
    assert!(s["regeneration"].is_null());
}

#[test]
fn waiting_for_replacement_order_rolls_back_double_damage_and_fight() {
    let mut g = state();
    g["replacements"] =
        json!([{"id":7,"kind":"damage","target":{"object":2},"rewrite":{"reduce":1}}]);
    let apply_fight = |answers: &[usize]| {
        apply(
            0,
            vec![
                obj(1, json!("doubleDamage")),
                json!({"type":"fight","first":{"object":1},"second":{"object":2}}),
            ],
            answers,
        )
    };
    let wait = run(&g, vec![apply_fight(&[])]);
    assert_eq!(wait["status"], "choiceRequired");
    assert_eq!(wait["actor"], 1);
    assert_eq!(wait["state"]["nextId"], 100);
    assert_eq!(wait["events"], json!([]));
    for (choice, damage) in [(0, 2), (1, 3)] {
        let r = checked(run(&g, vec![apply_fight(&[choice])]));
        assert_eq!(r["state"]["objects"][1]["status"]["damage"], damage);
    }
}

#[test]
fn paid_monstrosity_x_survives_replacement_and_a_later_ability_reads_it() {
    let mut g = state();
    g["players"][0]["mana"] = json!([0, 0, 0, 0, 0, 3]);
    g["objects"][0]["front"]["abilities"] = json!([
        {"cost":{},"variable":true,"effects":[op(json!("source"),json!({"monstrosity":"announcedX"}))]},
        {"cost":{},"effects":[op(json!("source"),json!({"endure":"monstrousX"}))]}]);
    g["replacements"] = json!([{"id":8,"kind":"plus","rewrite":"prevent","once":true}]);
    let activate = |index, p| {
        cmd(
            0,
            json!({"type":"activate","source":1,"ability":index,"proposal":p}),
        )
    };
    let r = checked(run(
        &g,
        vec![
            activate(0, json!({"x":3,"payment":[0,0,0,0,0,3]})),
            pass(0),
            pass(1),
        ],
    ));
    assert_eq!(r["state"]["objects"][0]["status"]["monstrousCount"], 3);
    assert_eq!(r["state"]["objects"][0]["status"]["plus"], 0);
    let again = checked(run(
        &r["state"],
        vec![
            activate(1, json!({})),
            pass(0),
            json!({"actor":1,"action":{"type":"pass"},"choices":[1]}),
        ],
    ));
    assert_eq!(again["state"]["objects"][0]["status"]["plus"], 3);
}

#[test]
fn departed_goader_expires_at_their_would_be_regular_turn_not_concession() {
    let mut g = state();
    g["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    g["step"] = json!("endStep");
    let r = checked(run(
        &g,
        vec![
            apply(1, vec![obj(1, json!("goad"))], &[]),
            cmd(1, json!({"type":"concede"})),
        ],
    ));
    assert_eq!(r["state"]["objects"][0]["status"]["goadedBy"], json!([1]));
    let later = checked(run(&r["state"], vec![pass(0), pass(2)]));
    assert_eq!(later["state"]["active"], 2);
    assert!(later["state"]["objects"][0]["status"]["goadedBy"].is_null());
}

#[test]
fn range_rejects_source_doubling_before_creating_or_executing_the_replacement() {
    let mut g = state();
    g["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    g["range"] = json!(1);
    let r = run(&g, vec![apply(0, vec![obj(1, json!("doubleDamage"))], &[])]);
    assert_eq!(r["status"], "unsupported");
    assert_eq!(r["rule"], "801.13a");
    assert_eq!(r["state"]["replacements"], json!([]));
    g["replacements"] = json!([{"id":7,"kind":"damage","rewrite":{"doubleDamageFrom":1}}]);
    let loaded = run(&g, vec![cmd(0, json!({"type":"check"}))]);
    assert_eq!(loaded["rule"], "801.13a");
}
