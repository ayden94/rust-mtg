mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn game(objects: Value) -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
        "nextId":100,"objects":objects})
}

fn run(state: &Value, actions: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let result = child.wait_with_output().unwrap();
    let out = ruling::response(&result.stdout);
    assert_eq!(out["status"], status, "{out}");
    assert_eq!(result.status.code(), Some(i32::from(status == "illegal")));
    out
}

fn card(out: &Value, physical: u64) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == physical)
        .unwrap()
}

fn action(instruction: Value) -> Value {
    json!({"type":"action","instruction":instruction})
}

fn apply(effects: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":effects}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn transfer() -> Value {
    action(json!({"kind":"exchangeZones","subject":"controller",
        "first":{"zone":"graveyard","card":{"object":2}},
        "second":{"zone":"battlefield","cards":[1]}}))
}

fn attachments() -> Value {
    game(json!([
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["artifact"],"subtypes":["Equipment"]},"status":{"attachedTo":3}},
        {"id":2,"card":2,"owner":0,"zone":"graveyard","front":{"types":["enchantment"],
         "subtypes":["Aura"],"enchant":"creature","triggers":[{"event":"enters","itself":true,
         "effects":[{"type":"tap","subject":"enchanted"}]}]}},
        {"id":3,"card":3,"owner":1,"controller":1,"zone":"battlefield",
         "front":{"types":["creature"],"power":2,"toughness":4}},
        {"id":4,"card":4,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":6,"toughness":7},"status":{"plus":1}}
    ]))
}

#[test]
fn zone_exchange_preserves_exact_host_through_entry_trigger_and_reverse_transfer() {
    let before = attachments();
    let out = run(&before, json!([apply(json!([transfer()]))]), "applied");

    assert_eq!(card(&out, 1)["zone"], "graveyard");
    assert!(card(&out, 1)["status"]["attachedTo"].is_null());
    assert_eq!(card(&out, 2)["status"]["attachedTo"], 3);
    assert_eq!(out["state"]["stack"][0]["source"], 101);
    let reverse = action(json!({"kind":"exchangeZones","subject":"controller",
        "first":{"zone":"battlefield","cards":[101]},"second":{"zone":"graveyard","cards":[100]}}));
    let back = run(
        &out["state"],
        json!([pass(0), pass(1), apply(json!([reverse]))]),
        "applied",
    );
    assert_eq!(card(&back, 3)["status"]["tapped"], true);
    assert_eq!(card(&back, 1)["status"]["attachedTo"], 3);
    assert_eq!(card(&back, 2)["zone"], "graveyard");
}

#[test]
fn attachment_exchange_reports_and_resolves_one_separation() {
    let mut before = attachments();
    before["objects"][0]["front"]["triggers"] = json!([{"event":"becomesUnattached","itself":true,
        "effects":[{"type":"change","subject":"controller","kind":"gainLife","amount":1}]}]);
    before["objects"][1]["front"]["triggers"] = json!([]);
    let actions = json!([apply(json!([transfer()])), pass(0), pass(1)]);

    let out = run(&before, actions, "applied");

    let detached: Vec<_> = out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "detached")
        .map(|e| &e["details"])
        .collect();
    assert_eq!(detached, [&json!({"object":1,"host":3})]);
    assert_eq!(card(&out, 2)["status"]["attachedTo"], 3);
    assert_eq!(out["state"]["players"][0]["life"], 21);
}

#[test]
fn impossible_or_foreign_transfer_cancels_both_moves_not_sibling_effects() {
    for reason in ["illegalHost", "foreign", "protection"] {
        let mut before = attachments();
        match reason {
            "illegalHost" => before["objects"][1]["front"]["enchant"] = json!("ownCreature"),
            "foreign" => before["objects"][1]["owner"] = json!(1),
            _ => {
                before["objects"][2]["front"]["protection"] = json!([{"type":"enchantment"}]);
            }
        }
        let effects = json!([{"type":"change","subject":"controller","kind":"gainLife","amount":1},
            transfer(),{"type":"tap","subject":{"object":4}}]);

        let out = run(&before, json!([apply(effects)]), "applied");

        assert_eq!(card(&out, 1)["status"]["attachedTo"], 3);
        assert_eq!(card(&out, 2)["zone"], "graveyard");
        assert_eq!(out["state"]["players"][0]["life"], 21);
        assert_eq!(card(&out, 4)["status"]["tapped"], true);
        assert_eq!(out["state"]["nextId"], 100);
        assert_eq!(out["state"]["stack"], json!([]));
        assert!(out["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| { !matches!(e["event"].as_str(), Some("moved" | "detached" | "attached")) }));
    }
}

#[test]
fn transfer_rechecks_control_replacement_without_reusing_answer_or_committing_departure() {
    let mut before = attachments();
    before["objects"][1]["front"]["enchant"] = json!("opposingCreature");
    before["entry"] = json!([{"id":24,"permanentType":"enchantment","optional":true,
        "effect":{"kind":"control","player":1}}]);
    let mut command = apply(json!([transfer()]));

    let pending = run(&before, json!([command]), "choiceRequired");
    assert_eq!(pending["actor"], 0);
    assert_eq!(pending["rule"], "614.12a");
    assert_eq!(pending["events"], json!([]));
    command["choices"] = json!([1]);
    let blocked = run(&before, json!([command]), "applied");
    assert_eq!(blocked["state"], pending["state"]);
    assert_eq!(blocked["events"], json!([]));
    command["choices"] = json!([0]);
    let attached = run(&before, json!([command]), "applied");
    assert_eq!(card(&attached, 2)["status"]["attachedTo"], 3);
}

#[test]
fn grouped_numeric_targets_freeze_evaluated_components_and_abort_on_stale_second() {
    let mut before = attachments();
    let swap = action(json!({"kind":"exchangeNumbers",
        "first":{"power":{"target":0}},"second":{"toughness":{"target":1}}}));
    before["objects"].as_array_mut().unwrap().push(json!({
        "id":5,"card":5,"owner":0,"zone":"hand","front":{"types":["instant"],
        "spell":{"cost":{},"selection":{"groups":[{"kind":"player","min":1,"max":1}],
        "minModes":1,"maxModes":1,"modes":[{"groups":[{"kind":"creature","min":2,"max":2}],
        "effects":[swap]}]}}}
    }));
    let cast = json!({"actor":0,"action":{"type":"cast","card":5,"proposal":{
        "selection":{"modes":[0]},"targets":[{"player":0},{"object":4},{"object":3}]}}});
    let pending = run(&before, json!([cast]), "applied");
    let leave = json!({"actor":0,"action":{"type":"move","object":3,"zone":"exile","player":1}});

    let lost = run(
        &pending["state"],
        json!([leave, pass(0), pass(1)]),
        "applied",
    );
    let out = run(&pending["state"], json!([pass(0), pass(1)]), "applied");

    assert_eq!(lost["state"]["layers"], json!([]));
    let field = out["evaluated"].as_array().unwrap();
    let front = |id| &field.iter().find(|o| o["id"] == id).unwrap()["front"];
    assert_eq!(front(4)["power"], 5);
    assert_eq!(front(3)["toughness"], 7);
    assert_eq!(front(4)["toughness"], 8);
}

#[test]
fn typed_life_exchange_uses_replacements_and_refuses_prohibited_gain() {
    let mut before = attachments();
    before["players"][0]["life"] = json!(2);
    before["replacements"] =
        json!([{"id":20,"kind":"gainLife","rewrite":{"multiply":2},"once":true}]);
    let swap = action(json!({"kind":"exchangeNumbers",
        "first":{"toughness":{"object":3}},"second":{"life":"controller"}}));
    let actions = json!([apply(json!([swap]))]);

    let out = run(&before, actions.clone(), "applied");
    before["players"][0]["cantGainLife"] = json!(true);
    let blocked = run(&before, actions, "applied");

    assert_eq!(out["state"]["players"][0]["life"], 6);
    assert_eq!(out["state"]["layers"][0]["changes"][0]["setToughness"], 2);
    assert_eq!(blocked["state"]["players"][0]["life"], 2);
    assert_eq!(blocked["state"]["layers"], json!([]));
    assert_eq!(
        blocked["state"]["replacements"].as_array().unwrap().len(),
        1
    );
}

fn modal() -> Value {
    json!({"id":2,"card":2,"zone":"exile","owner":1,"modal":true,
        "front":{"name":"Spell","types":["sorcery"],"manaCost":{"generic":1}},
        "back":{"name":"Shore","types":["land"],"manaLane":3}})
}

fn resolving(order: Value) -> Value {
    let mut before = game(json!([
        {"id":1,"card":1,"owner":0,"zone":"hand","front":{"types":["instant"],
            "spell":{"cost":{},"effects":[action(order),
                {"type":"change","subject":"controller","kind":"gainLife","amount":2}]}}},
        modal(),
        {"id":3,"card":3,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"types":["land"],"manaLane":2}}
    ]));
    before["step"] = json!("upkeep");
    let cast = json!({"actor":0,"action":{"type":"cast","card":1,"proposal":{}}});
    run(&before, json!([cast, pass(0)]), "applied")["state"].clone()
}

#[test]
fn resolving_paid_sorcery_uses_real_costs_and_waits_until_outer_spell_finishes() {
    let mut order = json!({"kind":"playCard","mode":"cast","player":"controller",
        "card":{"object":2},"zone":"exile","proposal":{"manaSources":[3]}});
    let before = resolving(order.clone());
    let failed = run(&before, json!([pass(1)]), "illegal");
    assert_eq!(failed["state"], before);
    assert_eq!(failed["events"], json!([]));
    order["proposal"]["payment"] = json!([0, 0, 1, 0, 0, 0]);

    let out = run(&resolving(order), json!([pass(1)]), "applied");

    assert_eq!(card(&out, 1)["zone"], "graveyard");
    assert_eq!(card(&out, 2)["zone"], "stack");
    assert_eq!(card(&out, 3)["status"]["tapped"], true);
    assert_eq!(out["state"]["players"][0]["life"], 22);
    assert_eq!(out["state"]["priority"], 0);
    assert_eq!(out["state"]["stack"][0]["source"], card(&out, 2)["id"]);
}

#[test]
fn optional_free_cast_asks_named_player_and_rejects_competing_alternative() {
    let mut order = json!({"kind":"playCard","mode":"play","player":{"player":1},
        "card":{"object":2},"zone":"exile","optional":true,"withoutManaCost":true});
    let before = resolving(order.clone());
    let choice = |i| json!([{"actor":1,"action":{"type":"pass"},"choices":[i]}]);

    let pending = run(&before, json!([pass(1)]), "choiceRequired");
    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["state"], before);
    assert_eq!(
        card(&run(&before, choice(0), "applied"), 2)["zone"],
        "exile"
    );
    let cast = run(&before, choice(1), "applied");
    assert_eq!(cast["state"]["stack"][0]["controller"], 1);
    assert_eq!(cast["state"]["priority"], 0);
    order["proposal"] = json!({"alternative":0});
    let invalid = resolving(order);
    let denied = run(&invalid, choice(1), "illegal");
    assert_eq!(denied["rule"], "118.9a");
    assert_eq!(denied["state"], invalid);
}

#[test]
fn resolving_modal_land_bypasses_main_only_not_turn_count_or_cast_only_mode() {
    let order = json!({"kind":"playCard","mode":"play","player":"controller",
        "card":{"object":2},"zone":"exile","proposal":{"backFace":true}});
    let mut before = resolving(order.clone());
    before["entry"] = json!([{"id":42,"ownFace":"Shore","effect":{"kind":"tapped"}}]);

    let out = run(&before, json!([pass(1)]), "applied");

    assert_eq!(card(&out, 2)["zone"], "battlefield");
    assert_eq!(card(&out, 2)["status"]["transformed"], true);
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
    assert_eq!(out["state"]["players"][0]["landsPlayed"], 1);
    assert_eq!(out["state"]["stack"], json!([]));
    for reason in ["cast", "turn", "limit"] {
        let mut blocked = order.clone();
        if reason == "cast" {
            blocked["mode"] = json!("cast");
        } else if reason == "turn" {
            blocked["player"] = json!({"player":1});
        }
        let mut state = resolving(blocked);
        if reason == "limit" {
            state["players"][0]["landsPlayed"] = json!(1);
        }
        let denied = run(&state, json!([pass(1)]), "applied");
        assert_eq!(card(&denied, 2)["zone"], "exile");
        assert_eq!(denied["state"]["players"][0]["life"], 22);
    }
}

#[test]
fn modal_land_requires_live_play_permission_and_resets_face_after_leaving() {
    let mut before = game(json!([modal()]));
    let mut play =
        json!({"actor":0,"action":{"type":"play","card":2,"proposal":{"backFace":true}}});
    before["permissions"] = json!([{"actor":0,"object":2,"zone":"exile","flash":true}]);
    for (play_grant, turn) in [(false, 2), (true, 1)] {
        before["permissions"][0]["play"] = json!(play_grant);
        before["permissions"][0]["turn"] = json!(turn);
        let denied = run(&before, json!([play]), "illegal");
        assert_eq!(card(&denied, 2)["zone"], "exile");
        assert_eq!(denied["events"], json!([]));
    }
    before["permissions"][0]["turn"] = json!(2);
    before["players"][0]["cantCast"] = json!(true);
    let played = run(&before, json!([play]), "applied");
    assert_eq!(played["evaluated"][0]["front"]["name"], "Shore");
    assert_eq!(card(&played, 2)["controller"], 0);
    let leave = json!({"actor":0,"action":{"type":"move","object":100,"zone":"hand","player":0}});
    let after = run(&played["state"], json!([leave]), "applied");
    assert_eq!(card(&after, 2)["status"]["transformed"], false);
    assert_eq!(card(&after, 2)["front"]["name"], "Spell");
    play["action"]["proposal"]["x"] = json!(1);
    let rejected = run(&before, json!([play]), "illegal");
    assert_eq!(rejected["reason"], "landCastProposal");
}

#[test]
fn declined_land_and_prohibited_cast_continue_without_a_play_event() {
    for land in [false, true] {
        let mut order = json!({"kind":"playCard","mode":"play","player":"controller",
            "card":{"object":2},"zone":"exile","optional":true,"withoutManaCost":true});
        let mut resolve = pass(1);
        if land {
            order["proposal"] = json!({"backFace":true});
            resolve["choices"] = json!([0]);
        }
        let mut before = resolving(order);
        before["permissions"] = json!([{"actor":0,"object":2,"zone":"exile","prohibit":true}]);

        let out = run(&before, json!([resolve]), "applied");

        assert_eq!(card(&out, 2)["zone"], "exile");
        assert_eq!(out["state"]["players"][0]["landsPlayed"], 0);
        assert_eq!(out["state"]["players"][0]["life"], 22);
        assert!(out["events"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["event"] != "play"));
    }
}

#[test]
fn same_component_is_not_a_partial_set_and_zero_toughness_settles_after_exchange() {
    let mut before = attachments();
    before["objects"][3]["front"]["power"] = json!(-1);
    let power = json!({"power":{"object":4}});
    let alias = action(json!({"kind":"exchangeNumbers","first":power,"second":power}));
    let swap = action(json!({"kind":"exchangeNumbers","first":power,
        "second":{"toughness":{"object":3}}}));

    let unchanged = run(&before, json!([apply(json!([alias]))]), "applied");
    let out = run(&before, json!([apply(json!([swap]))]), "applied");

    assert_eq!(unchanged["state"]["layers"], json!([]));
    assert_eq!(card(&out, 3)["zone"], "graveyard");
    assert!(card(&out, 1)["status"]["attachedTo"].is_null());
    assert_eq!(out["state"]["layers"][0]["changes"][0]["setPower"], 4);
}
