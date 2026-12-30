mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Value, status: &str) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(
        child.stdin.take().unwrap(),
        &json!({"version":8,"operation":"adjudicate","state":state,"actions":actions}),
    )
    .unwrap();
    let out = child.wait_with_output().unwrap();
    let r = ruling::response(&out.stdout);
    assert_eq!(r["status"], status, "{r}");
    assert_eq!(
        out.status.code(),
        Some(i32::from(matches!(
            status,
            "illegal" | "invalidState" | "invalidRequest"
        )))
    );
    r
}
fn game(objects: Value) -> Value {
    json!({"nextId":10,"turn":1,"active":0,"priority":0,"objects":objects,"players":[{"life":20,"mana":[3,0,0,0,0,0]},{"life":20,"mana":[3,0,0,0,0,0]}]})
}
fn kw(i: Value) -> Value {
    json!({"type":"identity22","instruction":i})
}
fn apply(e: Value) -> Value {
    json!({"actor":0,"action":{"type":"apply","effects":[e]}})
}
fn pass(p: u8) -> Value {
    json!({"actor":p,"action":{"type":"pass"}})
}
fn card(s: &Value, n: u64) -> &Value {
    s["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == n)
        .unwrap()
}
fn permanent(id: u64, kind: &str) -> Value {
    json!({"id":id,"card":id+40,"owner":0,"controller":0,"zone":"battlefield","front":{"types":[kind],"power":1,"toughness":3}})
}

#[test]
fn incubator_paid_activation_and_convert_share_epoch_and_identity() {
    let s = game(json!([]));
    let r = run(
        &s,
        json!([apply(kw(json!({"kind":"incubate","count":3})))]),
        "applied",
    );
    let o = card(&r["state"], 10);
    assert_eq!(o["token"], true);
    assert_eq!(o["status"]["plus"], 3);
    assert_eq!(o["front"]["subtypes"], json!(["Incubator"]));
    assert_eq!(o["back"]["name"], "Phyrexian Token");
    let r = run(
        &r["state"],
        json!([{"actor":0,"action":{"type":"activate","source":10,"ability":0,"proposal":{"payment":[2,0,0,0,0,0]}}},
        apply(kw(json!({"kind":"convert","subject":{"object":10}}))),pass(0),pass(1)]),
        "applied",
    );
    let o = card(&r["state"], 10);
    assert_eq!(o["id"], 10);
    assert_eq!(o["status"]["plus"], 3);
    assert_eq!(o["status"]["transformed"], true);
    assert_eq!(o["status"]["transforms"], 1);
    assert_eq!(r["state"]["players"][0]["mana"][0], 1);
}

#[test]
fn convert_ineligible_faces_and_explicit_prohibition_leave_counters_untouched() {
    let mut s = game(json!([
        permanent(1, "artifact"),
        permanent(2, "artifact"),
        permanent(3, "artifact")
    ]));
    s["objects"][1]["back"] = json!({"types":["instant"]});
    s["objects"][2]["back"] = json!({"types":["land"]});
    s["objects"][2]["status"] = json!({"cantTransform":true,"plus":4});
    let acts: Vec<_> = (1..=3)
        .map(|n| apply(kw(json!({"kind":"convert","subject":{"object":n}}))))
        .collect();
    let r = run(&s, json!(acts), "applied");
    for o in r["state"]["objects"].as_array().unwrap() {
        assert_eq!(o["status"]["transformed"], false)
    }
    assert_eq!(card(&r["state"], 43)["status"]["plus"], 4);
}

#[test]
fn front_spell_entering_converted_checks_back_before_entry() {
    for (kind, zone) in [("artifact", "battlefield"), ("instant", "graveyard")] {
        let s = game(
            json!([{"id":1,"card":88,"owner":0,"zone":"hand","front":{"types":["artifact"],
            "spell":{"cost":{},"effects":[kw(json!({"kind":"enterConverted"}))]}},"back":{"types":[kind]}}]),
        );
        let r = run(
            &s,
            json!([{"actor":0,"action":{"type":"cast","card":1,"proposal":{}}},pass(0),pass(1)]),
            "applied",
        );
        let o = card(&r["state"], 88);
        assert_eq!(o["zone"], zone);
        assert_eq!(o["status"]["transformed"], zone == "battlefield");
    }
}

#[test]
fn convert_into_uses_new_characteristics_and_not_a_face_up_event() {
    let mut o = permanent(1, "artifact");
    o["back"] = json!({"types":["creature"],"toughness":2,
        "triggers":[{"event":"changesFace","into":{"type":"creature"},"itself":true,"effects":[]},
                    {"event":"changesFace","into":{"type":"land"},"itself":true,"effects":[]}]});
    let r = run(
        &game(json!([o])),
        json!([apply(kw(json!({"kind":"convert","subject":{"object":1}})))]),
        "applied",
    );
    assert_eq!(r["state"]["stack"].as_array().unwrap().len(), 1);
    assert_eq!(r["state"]["stack"][0]["related"], 1);
    assert!(!r["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["event"] == "turnedUp"));
}

fn pair() -> Value {
    game(json!([
    {"id":1,"card":51,"owner":0,"zone":"exile","front":{"types":["artifact"],"manaValue":3},"meld":{"pair":31,"combined":{"types":["creature"],"toughness":5}}},
    {"id":2,"card":52,"owner":0,"zone":"exile","front":{"types":["land"],"manaValue":1},"meld":{"pair":31}}]))
}
fn meld() -> Value {
    apply(kw(
        json!({"kind":"meld","first":{"object":2},"second":{"object":1}}),
    ))
}
#[test]
fn meld_tracks_two_cards_one_permanent_and_owner_orders_split() {
    let r = run(&pair(), json!([meld()]), "applied");
    assert_eq!(r["state"]["objects"].as_array().unwrap().len(), 1);
    let o = card(&r["state"], 51);
    assert_eq!(o["id"], 10);
    assert_eq!(o["status"]["melded"]["card"], 52);
    assert_eq!(r["evaluated"][0]["front"]["manaValue"], 4);
    let mut move_it = apply(json!({"type":"move","subject":{"object":10},"zone":"graveyard"}));
    let rollback = run(&r["state"], json!([move_it]), "choiceRequired");
    assert_eq!(rollback["state"], r["state"]);
    assert_eq!(rollback["events"], json!([]));
    move_it["choices"] = json!([1]);
    let split = run(&r["state"], json!([move_it]), "applied");
    assert_eq!(split["state"]["objects"][0]["card"], 52);
    for n in [51, 52] {
        let o = card(&split["state"], n);
        assert!(o["id"].as_u64().unwrap() > 10);
        assert_eq!(o["zone"], "graveyard");
    }
}
#[test]
fn mismatched_meld_halves_or_token_copies_do_not_meld() {
    for mode in 0..3 {
        let mut s = pair();
        match mode {
            0 => s["objects"][1]["meld"]["pair"] = json!(99),
            1 => s["objects"][1]["token"] = json!(true),
            _ => s["objects"][1]["owner"] = json!(1),
        }
        let r = run(&s, json!([meld()]), "applied");
        assert_eq!(card(&r["state"], 51)["zone"], "exile");
        assert_eq!(r["state"]["nextId"], 10);
    }
}
#[test]
fn airbend_group_exiles_token_and_stolen_card_grants_only_owner_two_mana_cast() {
    let mut stolen = permanent(1, "creature");
    stolen["owner"] = json!(1);
    stolen["front"]["keywords"] = json!(["flash"]);
    let mut token = permanent(2, "artifact");
    token["token"] = json!(true);
    let mut witness = permanent(3, "artifact");
    witness["front"]["triggers"] = json!([{"event":"airbends","effects":[]}]);
    let r = run(
        &game(json!([stolen, token, witness])),
        json!([apply(kw(
            json!({"kind":"airbend","subjects":[{"object":1},{"object":2}]})
        ))]),
        "applied",
    );
    let s = &r["state"];
    assert_eq!(s["stack"].as_array().unwrap().len(), 1);
    assert_eq!(s["objects"].as_array().unwrap().len(), 2);
    let id = &card(s, 41)["id"];
    let cast = |actor: u8, permission: bool| json!({"actor":actor,"action":{"type":"cast","card":id,"proposal":{"airbend":permission,"payment":[2,0,0,0,0,0]}}});
    assert_eq!(run(s, json!([cast(0, true)]), "illegal")["state"], *s);
    let other = run(s, json!([pass(0)]), "applied");
    assert_eq!(
        run(&other["state"], json!([cast(1, false)]), "illegal")["committed"],
        0
    );
    let r = run(&other["state"], json!([cast(1, true)]), "applied");
    assert_eq!(card(&r["state"], 41)["zone"], "stack");
    assert_eq!(r["state"]["players"][1]["mana"][0], 1);
}
#[test]
fn earthbend_returns_only_fresh_graveyard_object_tapped_under_original_controller() {
    let mut land = permanent(1, "land");
    land["owner"] = json!(1);
    let r = run(
        &game(json!([land])),
        json!([
            apply(kw(
                json!({"kind":"earthbend","subject":{"object":1},"count":2})
            )),
            apply(json!({"type":"destroy","subject":{"object":1}}))
        ]),
        "applied",
    );
    let grave = card(&r["state"], 41);
    assert_eq!(grave["zone"], "graveyard");
    assert_eq!(r["state"]["stack"][0]["related"], grave["id"]);
    let returned = run(&r["state"], json!([pass(0), pass(1)]), "applied");
    let o = card(&returned["state"], 41);
    assert_eq!(o["controller"], 0);
    assert_eq!(o["owner"], 1);
    assert_eq!(o["status"]["tapped"], true);
    assert_eq!(o["status"]["plus"], 0);
    let gone = run(
        &r["state"],
        json!([
            apply(json!({"type":"move","subject":{"object":grave["id"]},"zone":"exile"})),
            pass(0),
            pass(1)
        ]),
        "applied",
    );
    assert_eq!(card(&gone["state"], 41)["zone"], "exile");
}
#[test]
fn assimilating_in_play_and_from_graveyard_links_only_acquired_incarnations() {
    let mut source = permanent(1, "artifact");
    let mut taken = permanent(2, "creature");
    taken["owner"] = json!(1);
    taken["controller"] = json!(1);
    taken["front"]["subtypes"] = json!(["Elf"]);
    source["front"]["abilities"] = json!([{"cost":{},"effects":[
        kw(json!({"kind":"assimilate","subject":{"object":2},"link":3})),
        kw(json!({"kind":"assimilate","subject":{"object":3},"link":4}))]}]);
    let mut s = game(
        json!([source,taken,{"id":3,"card":43,"owner":1,"zone":"graveyard","front":{"types":["land"]}}]),
    );
    s["layers"] = json!([{"id":9,"timestamp":1,"source":1,"selector":{"assimilatedWith":{"source":1,"link":3}},"changes":[{"grant":"haste"}]}]);
    let r = run(
        &s,
        json!([{"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}},pass(0),pass(1)]),
        "applied",
    );
    let o = card(&r["state"], 42);
    assert_eq!(o["id"], 2);
    assert_eq!(o["status"]["plus"], 1);
    let n = card(&r["state"], 43);
    assert_ne!(n["id"], 3);
    assert_eq!(n["owner"], 1);
    assert_eq!(n["controller"], 0);
    assert_eq!(n["status"]["plus"], 1);
    let view = r["evaluated"].as_array().unwrap();
    let a = view.iter().find(|o| o["id"] == 2).unwrap();
    assert_eq!(a["controller"], 0);
    assert_eq!(a["front"]["subtypes"], json!(["Borg"]));
    assert_eq!(a["front"]["keywords"], json!(["haste"]));
    let b = view.iter().find(|o| o["id"] == n["id"]).unwrap();
    assert_eq!(b["front"]["keywords"], json!([]));
}

#[test]
fn earthbend_announced_target_uses_controlled_land_and_emits_one_creation_signal() {
    let mut caster = permanent(1, "artifact");
    caster["front"]["abilities"] = json!([{"cost":{},"targetKind":"controlledLand","minTargets":1,"maxTargets":1,"effects":[kw(json!({"kind":"earthbend","subject":{"target":0},"count":2}))]}]);
    caster["front"]["triggers"] = json!([{"event":"earthbends","effects":[]}]);
    let mut theirs = permanent(3, "land");
    theirs["controller"] = json!(1);
    let s = game(json!([caster, permanent(2, "land"), theirs]));
    let activate = |id| json!({"actor":0,"action":{"type":"activate","source":1,"ability":0,"proposal":{"targets":[{"object":id}]}}});
    let bad = run(&s, json!([activate(3)]), "illegal");
    assert_eq!(bad["committed"], 0);
    let good = run(&s, json!([activate(2), pass(0), pass(1)]), "applied");
    assert_eq!(good["state"]["stack"].as_array().unwrap().len(), 1);
    let land = good["evaluated"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == 2)
        .unwrap();
    assert_eq!(land["front"]["types"], json!(["land", "creature"]));
    assert_eq!(land["front"]["power"], 2);
    assert_eq!(land["front"]["keywords"], json!(["haste"]));
}

#[test]
fn airbending_spell_retires_stack_frame_and_exile_to_exile_expires_grant() {
    let mut s = game(
        json!([{"id":2,"card":77,"owner":0,"controller":0,"zone":"stack","front":{"types":["instant"]}}]),
    );
    s["stack"] = json!([{"controller":0,"source":2,"spell":true,"effects":[],"targets":[],"targetKind":"any","distribution":[]}]);
    let r = run(
        &s,
        json!([apply(kw(
            json!({"kind":"airbend","subjects":[{"object":2}]})
        ))]),
        "applied",
    );
    assert_eq!(r["state"]["stack"], json!([]));
    let o = card(&r["state"], 77);
    assert_eq!(o["zone"], "exile");
    let again = run(
        &r["state"],
        json!([apply(
            json!({"type":"move","subject":{"object":o["id"]},"zone":"exile"})
        )]),
        "applied",
    );
    let o = card(&again["state"], 77);
    let bad = run(
        &again["state"],
        json!([{"actor":0,"action":{"type":"cast","card":o["id"],"proposal":{"airbend":true,"payment":[2,0,0,0,0,0]}}}]),
        "illegal",
    );
    assert_eq!(bad["state"], again["state"]);
}
