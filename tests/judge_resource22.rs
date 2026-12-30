mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn cli(request: Value) -> Value {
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
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    assert_eq!(output.status.success(), out["status"] != "illegal", "{out}");
    out
}

fn run(state: &Value, actions: Value) -> Value {
    cli(json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}))
}

fn view(state: &Value) -> Value {
    cli(json!({"version":8,"operation":"view","viewer":1,"state":state}))["view"].clone()
}

fn game() -> Value {
    json!({
        "players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,"nextId":100,
        "objects":[
            {"id":1,"card":1,"owner":0,"zone":"hand","front":{"types":["instant"],"spell":{"cost":{}}}},
            {"id":2,"card":2,"owner":0,"zone":"hand","front":{"types":["creature"],"subtypes":["Dragon"]}},
            {"id":3,"card":3,"owner":0,"zone":"battlefield","controller":0,
             "front":{"types":["creature"],"subtypes":["Dragon"],"toughness":3}},
            {"id":4,"card":4,"owner":1,"zone":"battlefield","controller":1,
             "front":{"types":["creature"],"subtypes":["Dragon"],"toughness":3}},
            {"id":5,"card":5,"owner":1,"zone":"battlefield","controller":0,
             "front":{"types":["artifact"],"subtypes":["Food"]}},
            {"id":6,"card":6,"owner":0,"zone":"graveyard","front":{"manaValue":2}},
            {"id":7,"card":7,"owner":0,"zone":"graveyard","front":{"manaValue":4}},
            {"id":8,"card":8,"owner":1,"zone":"graveyard","front":{"manaValue":9}},
            {"id":9,"card":9,"owner":0,"zone":"battlefield","controller":0,
             "front":{"types":["land"],"manaLane":1}}
        ]
    })
}

fn object(state: &Value, card: u64) -> &Value {
    state["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == card)
        .unwrap()
}

fn events(out: &Value, name: &str) -> usize {
    out["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == name)
        .count()
}

fn resource(instruction: Value) -> Value {
    json!({"type":"resource22","instruction":instruction})
}

fn apply(instruction: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[resource(instruction)]}})
}

fn cast(proposal: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":proposal}})
}

fn pass(actor: u8) -> Value {
    json!({"actor":actor,"action":{"type":"pass"}})
}

fn gain() -> Value {
    json!({"type":"change","subject":"controller","kind":"gainLife","amount":1})
}

fn rollback(state: &Value, command: Value, reason: &str) {
    let out = run(state, json!([command]));
    assert_eq!(out["status"], "illegal", "{out}");
    assert_eq!(out["reason"], reason, "{out}");
    assert_eq!(out["events"], json!([]));
    assert_eq!(out["state"], run(state, json!([]))["state"]);
}

#[test]
fn behold_filters_choices_reveals_until_resolution_and_freezes_quality() {
    let mut state = game();
    state["objects"][0]["front"]["spell"] = json!({
        "cost":{"special":[resource(json!({"kind":"behold","quality":{"subtype":"Dragon"},"link":1}))]},
        "effects":[resource(json!({"kind":"ifBeheld","quality":{"type":"creature"},"link":1,"effects":[gain()]}))]
    });
    let mut command = cast(json!({}));
    let prompt = run(&state, json!([command]));
    assert_eq!(prompt["options"], json!([2, 3]), "{prompt}");
    assert_eq!(prompt["events"], json!([]));
    command["choices"] = json!([0]);
    let out = run(&state, json!([command]));
    assert_eq!(events(&out, "reveal"), 1);
    let hands = |state: &Value| {
        view(state)["objects"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|o| o["zone"] == "hand")
            .count()
    };
    assert_eq!(hands(&out["state"]), 1);
    let resolved = run(&out["state"], json!([pass(0), pass(1)]));
    assert_eq!(hands(&resolved["state"]), 0);
    assert_eq!(resolved["state"]["players"][0]["life"], 21);

    command["choices"] = json!([1]);
    let leave = json!({"actor":0,"action":{"type":"move","object":3,"zone":"exile","player":0}});
    let out = run(&state, json!([command, leave, pass(0), pass(1)]));
    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(events(&out, "reveal"), 0);
    assert_eq!(out["state"]["players"][0]["life"], 21);
}

#[test]
fn evidence_threshold_and_link_belong_to_the_paying_frame() {
    let mut state = game();
    state["objects"][0]["front"]["spell"] = json!({
        "cost":{},"additional":[{"special":[resource(json!({"kind":"collectEvidence","count":5,"link":3}))]}],
        "effects":[resource(json!({"kind":"ifCollected","link":3,"effects":[gain()]})),
                   resource(json!({"kind":"ifCollected","link":4,"effects":[gain()]}))]
    });
    let mut command = cast(json!({"additional":[0]}));
    command["choices"] = json!([0]);
    let paid = run(&state, json!([command, pass(0), pass(1)]));
    assert_eq!(paid["status"], "applied", "{paid}");
    assert_eq!(paid["state"]["players"][0]["life"], 21);
    for id in [6, 7] {
        assert_eq!(object(&paid["state"], id)["zone"], "exile");
    }
    assert_eq!(object(&paid["state"], 8)["zone"], "graveyard");
    let free = run(&state, json!([cast(json!({})), pass(0), pass(1)]));
    assert_eq!(free["state"]["players"][0]["life"], 20);

    state["objects"][6]["front"]["manaValue"] = json!(1);
    rollback(
        &state,
        cast(json!({"additional":[0]})),
        "insufficientEvidence",
    );
    let unavailable = run(
        &state,
        json!([apply(
            json!({"kind":"collectEvidence","count":4,"optional":true,"effects":[gain()]})
        )]),
    );
    assert_eq!(unavailable["status"], "applied", "{unavailable}");
    assert_eq!(events(&unavailable, "evidenceUnavailable"), 1);
    assert_eq!(unavailable["state"]["players"][0]["life"], 20);
}

#[test]
fn forage_respects_food_control_or_exactly_three_own_cards() {
    let mut state = game();
    state["objects"][0]["front"]["spell"]["cost"]["special"] =
        json!([resource(json!({"kind":"forage"}))]);
    let command = cast(json!({}));
    let food = run(&state, json!([command]));
    assert_eq!(object(&food["state"], 5)["zone"], "graveyard", "{food}");
    assert_eq!(object(&food["state"], 5)["owner"], 1);
    assert_eq!(object(&food["state"], 6)["zone"], "graveyard");
    state["objects"][4]["controller"] = json!(1);
    rollback(&state, command.clone(), "cannotForage");
    state["objects"][4]["controller"] = json!(0);
    state["objects"][4]["front"]["subtypes"] = json!([]);
    rollback(&state, command, "cannotForage");
    state["objects"][7]["owner"] = json!(0);
    let exile = run(
        &state,
        json!([apply(json!({"kind":"forage","effects":[gain()]}))]),
    );
    assert_eq!(exile["state"]["players"][0]["life"], 21, "{exile}");
    for id in [6, 7, 8] {
        assert_eq!(object(&exile["state"], id)["zone"], "exile");
    }
}

#[test]
fn repeated_exertions_skip_only_the_exerting_players_next_untap() {
    let state = game();
    let exert = apply(json!({"kind":"exert","subject":{"object":3}}));
    let tap = json!({"actor":0,"action":{"type":"apply","effects":[{"type":"tap","subject":{"object":3}}]}});
    let out = run(
        &state,
        json!([
            exert,
            exert,
            tap,
            apply(json!({"kind":"exert","subject":{"object":6}}))
        ]),
    );
    assert_eq!(events(&out, "exert"), 2, "{out}");
    let untap = |mut state: Value, active: u8| {
        state["step"] = json!("untap");
        state["active"] = json!(active);
        state["priority"] = json!(active);
        run(&state, json!([{"actor":active,"action":{"type":"check"}}]))
    };
    let other = untap(out["state"].clone(), 1);
    assert_eq!(
        object(&other["state"], 3)["status"]["exertedBy"],
        json!([0])
    );
    let skipped = untap(other["state"].clone(), 0);
    assert_eq!(events(&skipped, "exertExpired"), 1);
    assert_eq!(object(&skipped["state"], 3)["status"]["tapped"], true);
    let next = untap(skipped["state"].clone(), 0);
    assert_eq!(object(&next["state"], 3)["status"]["tapped"], false);
}

#[test]
fn attack_exert_triggers_only_for_the_paid_attacker() {
    let mut state = game();
    state["step"] = json!("declareAttackers");
    for i in [2, 3] {
        state["objects"][i]["front"]["triggers"] =
            json!([{"event":"exertedAttacker","effects":[gain()]}]);
    }
    let attack = |exert: bool| json!({"actor":0,"action":{"type":"attack","attacks":[{"attacker":3,"defender":{"player":1},"exert":exert}]}});
    rollback(&state, attack(true), "noExertOption");
    state["objects"][2]["front"]["keywords"] = json!(["exertOnAttack", "vigilance"]);
    let free = run(&state, json!([attack(false)]));
    assert_eq!(events(&free, "triggered"), 0);
    let paid = run(&state, json!([attack(true), pass(0), pass(1)]));
    assert_eq!(paid["status"], "applied", "{paid}");
    assert_eq!(events(&paid, "triggered"), 1);
    assert_eq!(paid["state"]["players"][0]["life"], 21);
    assert_eq!(object(&paid["state"], 3)["status"]["tapped"], false);
}

#[test]
fn harness_survives_ability_loss_but_not_copy_or_reentry() {
    let state = game();
    let harness = apply(json!({"kind":"harness","subject":{"object":3}}));
    let check = |id: u64| {
        resource(json!({"kind":"ifHarnessed","subject":{"object":id},"effects":[gain()]}))
    };
    let copy = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"modify","subject":{"object":3},"change":"loseAbilities"},
        {"type":"copy","subject":{"object":4},"from":{"object":3}},
        check(3),check(4)]}});
    let out = run(&state, json!([harness, harness, copy]));
    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(events(&out, "harness"), 1);
    assert_eq!(out["state"]["players"][0]["life"], 21);
    let moved = run(
        &out["state"],
        json!([{"actor":0,"action":{"type":"move","object":3,"zone":"exile","player":0}}]),
    );
    let id = &object(&moved["state"], 3)["id"];
    let returned = run(
        &moved["state"],
        json!([{"actor":0,"action":{"type":"move","object":id,"zone":"battlefield","player":0}}]),
    );
    assert_eq!(object(&returned["state"], 3)["zone"], "battlefield");
    assert!(object(&returned["state"], 3)["status"]["harnessed"].is_null());
}

#[test]
fn waterbend_limits_substitution_and_signals_with_or_without_taps() {
    let mut state = game();
    state["players"][0]["mana"] = json!([3, 0, 0, 0, 0, 0]);
    state["objects"][2]["status"] = json!({"sick":true});
    state["objects"][4]["front"]["triggers"] =
        json!([{"event":"waterbend","controlled":true,"effects":[gain()]}]);
    state["objects"][0]["front"]["spell"]["cost"] = json!({
        "generic":1,"special":[resource(json!({"kind":"waterbend","generic":2,"required":[0,1,0,0,0,0]}))]
    });
    let proposal = |taps: Value, mana: u64| json!({"manaSources":[9],"payment":[mana,1,0,0,0,0],"waterbend":[taps]});
    for (taps, mana) in [(json!([3, 5]), 1), (json!([]), 3)] {
        let out = run(
            &state,
            json!([cast(proposal(taps, mana)), pass(0), pass(1)]),
        );
        assert_eq!(out["status"], "applied", "{out}");
        assert_eq!(events(&out, "waterbend"), 1);
        assert_eq!(out["state"]["players"][0]["life"], 21);
        assert_eq!(object(&out["state"], 3)["status"]["tapped"], mana == 1);
        assert_eq!(out["state"]["players"][0]["mana"][0], 3 - mana);
    }
    rollback(
        &state,
        cast(proposal(json!([3, 5, 4]), 0)),
        "waterbendLimit",
    );
    for ids in [json!([3, 3]), json!([3, 4]), json!([3, 9])] {
        rollback(&state, cast(proposal(ids, 1)), "waterbendPermanent");
    }
    rollback(
        &state,
        cast(json!({"waterbend":[[3,5]],"payment":[2,0,0,0,0,0]})),
        "manaPayment",
    );
}

#[test]
fn activation_payment_order_and_late_failure_restore_every_resource() {
    let mut state = game();
    state["objects"][2]["front"]["abilities"] = json!([{"cost":{"special":[
        resource(json!({"kind":"exert"})),
        resource(json!({"kind":"harness"})),
        resource(json!({"kind":"waterbend","generic":1})),
        resource(json!({"kind":"forage"})),
        {"type":"tap","kind":"artifact"}
    ]}}]);
    let activate = |order: Value| {
        json!({"actor":0,"action":{"type":"activate","source":3,"ability":0,
        "proposal":{"waterbend":[[3]],"specialObjects":[5],"paymentOrder":order}}})
    };
    rollback(&state, activate(json!([0, 1, 2, 5, 3, 4])), "notControlled");
    rollback(&state, activate(json!([0, 1, 2, 5, 3, 3])), "paymentOrder");
    let out = run(&state, json!([activate(json!([0, 1, 2, 5, 4, 3]))]));
    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(object(&out["state"], 3)["status"]["harnessed"], true);
    assert_eq!(object(&out["state"], 5)["zone"], "graveyard");
    assert_eq!(events(&out, "waterbend"), 1);
}

#[test]
fn resolution_waterbend_uses_mana_abilities_and_rolls_back_wrong_lanes() {
    let state = game();
    let effect = |lane: Value| {
        apply(json!({"kind":"waterbend","generic":1,
        "required":[0,1,0,0,0,0],"manaSources":[9],"taps":[3],"payment":lane,"effects":[gain()]}))
    };
    rollback(&state, effect(json!([1, 0, 0, 0, 0, 0])), "waterbendMana");
    let out = run(&state, json!([effect(json!([0, 1, 0, 0, 0, 0]))]));
    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(events(&out, "waterbend"), 1);
    assert_eq!(out["state"]["players"][0]["life"], 21);
    assert_eq!(
        out["state"]["players"][0]["mana"],
        json!([0, 0, 0, 0, 0, 0])
    );
    for id in [3, 9] {
        assert_eq!(object(&out["state"], id)["status"]["tapped"], true);
    }
}

#[test]
fn failed_evidence_after_mana_and_forage_retains_only_requested_mana() {
    let mut state = game();
    state["objects"][0]["front"]["spell"]["cost"] = json!({
        "generic":1,"special":[resource(json!({"kind":"forage"})),
        resource(json!({"kind":"collectEvidence","count":7,"link":0})),{"type":"mill","count":1}]
    });
    let mut command =
        cast(json!({"payment":[0,1,0,0,0,0],"manaSources":[9],"paymentOrder":[3,0,2,1]}));
    rollback(&state, command.clone(), "paymentOrder");
    command["action"]["proposal"]["paymentOrder"] = json!([3, 0, 1, 2]);
    command["keepMana"] = json!([9]);
    let out = run(&state, json!([command]));
    assert_eq!(out["reason"], "insufficientEvidence", "{out}");
    assert_eq!(events(&out, "retainedMana"), 1);
    assert_eq!(events(&out, "forage"), 0);
    assert_eq!(object(&out["state"], 5)["zone"], "battlefield");
    assert_eq!(object(&out["state"], 1)["zone"], "hand");
    assert_eq!(out["state"]["players"][0]["mana"][1], 1);
}

#[test]
fn two_waterbend_components_cannot_borrow_each_others_ceiling() {
    let mut state = game();
    state["objects"][0]["front"]["spell"]["cost"] = json!({"special":[
        resource(json!({"kind":"waterbend","generic":1})),
        resource(json!({"kind":"waterbend","generic":1}))]});
    rollback(
        &state,
        cast(json!({"waterbend":[[3,5],[]]})),
        "waterbendLimit",
    );
    rollback(
        &state,
        cast(json!({"waterbend":[[3],[3]]})),
        "waterbendPermanent",
    );
    let out = run(
        &state,
        json!([cast(json!({"waterbend":[[3],[5]],"paymentOrder":[1,0,2]}))]),
    );
    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(events(&out, "waterbend"), 2);
}
