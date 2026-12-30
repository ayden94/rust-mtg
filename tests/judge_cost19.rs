mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn perform(state: &Value, commands: &[Value]) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":commands});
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

fn game(spell: Value) -> Value {
    json!({
        "players":[{"life":20},{"life":20}],"active":1,"priority":0,"turn":2,"nextId":100,
        "objects":[
            {"id":1,"card":1,"owner":0,"zone":"hand","front":{"types":["instant"],"spell":spell}},
            {"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
                "front":{"types":["land"],"manaLane":2}},
            {"id":3,"card":3,"owner":1,"controller":0,"zone":"battlefield","status":{"sick":true},
                "front":{"types":["creature"],"toughness":2,"keywords":["shroud","indestructible"]}},
            {"id":4,"card":4,"owner":0,"zone":"graveyard","front":{"types":["artifact"]}},
            {"id":5,"card":5,"owner":0,"zone":"library","front":{}},
            {"id":6,"card":6,"owner":1,"zone":"library","front":{}},
            {"id":7,"card":7,"owner":0,"zone":"library","front":{}},
            {"id":8,"card":8,"owner":0,"zone":"battlefield","controller":0,
                "front":{"types":["creature"],"toughness":1,"triggers":[
                    {"event":"dies","effects":[]}]}},
            {"id":9,"card":9,"owner":1,"zone":"graveyard","front":{"types":["artifact"]}}
        ]
    })
}

fn cast(proposal: Value) -> Value {
    json!({"actor":0,"action":{"type":"cast","card":1,"proposal":proposal}})
}

fn card(out: &Value, physical: u64) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == physical)
        .unwrap()
}

fn events(out: &Value) -> Vec<&str> {
    out["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["event"].as_str().unwrap())
        .collect()
}

#[test]
fn modal_alternative_pays_selected_costs_before_mill_and_stacks_death_trigger() {
    let state = game(json!({
        "cost":{"generic":9},"alternatives":[{"generic":1,"special":[{"type":"mill","count":2}]}],
        "mandatory":[{"special":[{"type":"tap","kind":"creature"}]}],
        "selection":{"minModes":1,"maxModes":1,"modes":[
            {"cost":{"special":[{"type":"sacrifice","kind":"creature"}]},
            "groups":[{"kind":"player","min":1,"max":1}]}]},
        "additional":[{"special":[{"type":"exileGraveyard","kind":"artifact"}]}]
    }));
    let mut command = cast(
        json!({"alternative":0,"additional":[0],"selection":{"modes":[0]},
        "targets":[{"player":1}],"manaSources":[2],"payment":[0,0,1,0,0,0],
        "specialObjects":[3,3,4],"paymentOrder":[1,3,4,2,0]}),
    );
    command["choices"] = json!([0]);

    let out = perform(&state, &[command]);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(card(&out, 3)["zone"], "graveyard");
    assert_eq!(card(&out, 3)["owner"], 1);
    assert_eq!(card(&out, 4)["zone"], "exile");
    assert_eq!(card(&out, 6)["zone"], "library");
    assert_eq!(out["state"]["objects"][0]["card"], 5);
    assert_eq!(out["state"]["objects"][1]["card"], 7);
    assert_eq!(out["state"]["stack"][0]["source"], 8);
    assert_eq!(out["state"]["stack"][1]["source"], 100);
    assert_eq!(out["state"]["priority"], 0);
    let log = events(&out);
    let index = |name| log.iter().position(|e| *e == name).unwrap();
    assert!(index("manaAbility") < index("paidObject"));
    assert!(index("triggered") < index("millCost"));
    assert!(index("millCost") < index("costPaid"));
}

#[test]
fn activation_requires_distinct_untapped_creatures_and_checks_current_control() {
    let mut state = game(json!({}));
    state["objects"][1]["front"]["abilities"] = json!([{"cost":{},"additional":[
        {"special":[{"type":"tap","kind":"creature"},{"type":"tap","kind":"creature"}]}]}]);
    let activate = |ids: Value| {
        json!({"actor":0,"action":{"type":"activate","source":2,"ability":0,
            "proposal":{"additional":[0],"specialObjects":ids}}})
    };

    let out = perform(&state, &[activate(json!([3, 8]))]);

    assert_eq!(out["status"], "applied", "{out}");
    for id in [3, 8] {
        assert_eq!(card(&out, id)["status"]["tapped"], true);
    }
    for ids in [json!([3, 3]), json!([3, 2]), json!([3]), json!([3, 8, 2])] {
        let failure = perform(&state, &[activate(ids)]);
        assert_eq!(failure["status"], "illegal", "{failure}");
        assert_eq!(card(&failure, 3)["status"]["tapped"], false);
        assert_eq!(failure["events"], json!([]));
    }
    state["objects"][7]["controller"] = json!(1);
    let failure = perform(&state, &[activate(json!([3, 8]))]);
    assert_eq!(failure["reason"], "notControlled");
}

#[test]
fn graveyard_cost_rejects_wrong_zone_owner_type_and_stale_object() {
    let mut state = game(
        json!({"cost":{"special":[{"type":"exileGraveyard","kind":"artifact"},
        {"type":"exileGraveyard","kind":"artifact"}]}}),
    );
    state["objects"][5]["owner"] = json!(0);
    state["objects"][5]["zone"] = json!("graveyard");

    for id in [5, 9, 6, 4] {
        let out = perform(&state, &[cast(json!({"specialObjects":[4,id]}))]);

        assert_eq!(out["status"], "illegal", "{out}");
        assert_eq!(card(&out, 4)["zone"], "graveyard");
        assert_eq!(out["state"]["nextId"], 100);
        assert_eq!(out["events"], json!([]));
    }
}

#[test]
fn invalid_order_or_unaffordable_first_mill_leaves_library_and_mana_untouched() {
    let state = game(json!({"cost":{"generic":1,"special":[
        {"type":"mill","count":3},{"type":"sacrifice","kind":"creature"}]}}));
    for order in [json!([0, 1, 2]), json!([1, 1, 0]), json!([1, 2, 0])] {
        let command = cast(json!({"paymentOrder":order,"specialObjects":[3],
            "manaSources":[2],"payment":[0,0,1,0,0,0]}));

        let out = perform(&state, &[command]);

        assert_eq!(out["status"], "illegal", "{out}");
        let expected = if order == json!([1, 2, 0]) {
            "millCostShortfall"
        } else {
            "paymentOrder"
        };
        assert_eq!(out["reason"], expected);
        assert_eq!(out["events"], json!([]));
        assert_eq!(card(&out, 2)["status"]["tapped"], false);
        assert_eq!(card(&out, 3)["zone"], "battlefield");
        assert_eq!(card(&out, 5)["zone"], "library");
    }
}

#[test]
fn later_shortfall_retains_completed_mill_and_only_requested_mana_with_priority() {
    let state = game(json!({"cost":{"generic":1,"life":2,"special":[
        {"type":"mill","count":1},{"type":"sacrifice"},{"type":"mill","count":2}]}}));
    for keep in [false, true] {
        let mut command = cast(json!({"specialObjects":[3],"manaSources":[2],
            "payment":[0,0,1,0,0,0]}));
        if keep {
            command["keepMana"] = json!([2]);
        }

        let out = perform(&state, &[command]);

        assert_eq!(out["status"], "illegal", "{out}");
        assert_eq!(out["rule"], "701.17b");
        assert_eq!(out["committed"], 0);
        assert_eq!(out["state"]["priority"], 0);
        assert_eq!(out["state"]["players"][0]["life"], 20);
        assert_eq!(out["state"]["players"][0]["mana"][2], u64::from(keep));
        assert_eq!(out["state"]["stack"], json!([]));
        assert_eq!(card(&out, 1)["zone"], "hand");
        assert_eq!(card(&out, 2)["status"]["tapped"], keep);
        assert_eq!(card(&out, 3)["zone"], "battlefield");
        assert_eq!(card(&out, 5)["zone"], "graveyard");
        assert_eq!(card(&out, 7)["zone"], "library");
        assert_eq!(out["state"]["nextId"], 101);
        let mut expected = Vec::new();
        if keep {
            expected.extend(["manaAbility", "retainedMana"]);
        }
        expected.extend(["moved", "millCost", "retainedMill"]);
        assert_eq!(events(&out), expected);
    }
}

#[test]
fn mill_order_choice_replays_from_checkpoint_and_preserves_completed_batch_on_failure() {
    let state = game(json!({"cost":{"special":[
        {"type":"mill","count":2},{"type":"mill","count":1}]}}));
    let mut command = cast(json!({}));

    let pending = perform(&state, &[command.clone()]);

    assert_eq!(pending["status"], "choiceRequired", "{pending}");
    assert_eq!(pending["rule"], "404.3");
    assert_eq!(pending["options"], json!([5, 7]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(card(&pending, 5)["zone"], "library");
    command["choices"] = json!([1]);
    command["keepMana"] = json!([2]);

    let out = perform(&pending["state"], &[command]);

    assert_eq!(out["status"], "indeterminate", "{out}");
    assert_eq!(out["rule"], "734.1");
    assert_eq!(out["reason"], "unavailableReversal");
    assert_eq!(card(&out, 1)["zone"], "hand");
    assert_eq!(card(&out, 2)["status"]["tapped"], false);
    assert_eq!(out["state"]["objects"][0]["card"], 7);
    assert_eq!(out["state"]["objects"][1]["card"], 5);
    assert_eq!(card(&out, 5)["zone"], "graveyard");
    assert_eq!(card(&out, 7)["zone"], "graveyard");
    assert_eq!(events(&out), ["moved", "moved", "millCost", "retainedMill"]);
}

#[test]
fn commander_choice_after_failed_payment_resumes_without_unmilling_or_retapping() {
    let mut state = game(json!({"cost":{"generic":1,"special":[
        {"type":"mill","count":1},{"type":"mill","count":1}]}}));
    state["variant"] = json!("commander");
    state["objects"]
        .as_array_mut()
        .unwrap()
        .retain(|o| o["card"] != 7);
    state["objects"][4]["commander"] = json!(true);
    for keep in [false, true] {
        let mut proposal = cast(json!({"manaSources":[2],"payment":[0,0,1,0,0,0]}));
        if keep {
            proposal["keepMana"] = json!([2]);
        }
        proposal["choices"] = json!([2]);

        let rejected = perform(&state, &[proposal]);

        assert_eq!(rejected["reason"], "invalidChoice");
        assert_eq!(rejected["committed"], 0);
        assert_eq!(card(&rejected, 5)["zone"], "graveyard");
        assert_eq!(card(&rejected, 2)["status"]["tapped"], keep);
        assert_eq!(rejected["state"]["players"][0]["mana"][2], u64::from(keep));
        assert!(events(&rejected).contains(&"retainedMill"));
        for (choice, zone) in [(0, "graveyard"), (1, "command")] {
            let check = json!({"actor":0,"choices":[choice],"action":{"type":"check"}});
            let resumed = perform(&rejected["state"], &[check]);
            assert_eq!(resumed["status"], "applied", "{resumed}");
            assert_eq!(card(&resumed, 5)["zone"], zone);
            assert_eq!(resumed["state"]["players"][0]["mana"][2], u64::from(keep));
            assert!(!events(&resumed).contains(&"millCost"));
            assert!(resumed["state"].get("pendingCommanders").is_none());
        }
    }
}
