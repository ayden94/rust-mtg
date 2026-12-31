mod ruling;
use serde_json::{json, Value};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn permanent(id: u64, owner: u8, front: Value) -> Value {
    json!({"id":id,"card":id,"owner":owner,"controller":owner,"zone":"battlefield","front":front})
}
fn game(cards: Vec<Value>) -> Value {
    json!({"objects":cards,"active":0,"priority":0,"turn":2,"nextId":100,"players":[{"life":20},{"life":20}]})
}
fn cmd(actor: u8, action: Value) -> Value {
    json!({"actor":actor,"action":action})
}
fn check() -> Value {
    cmd(0, json!({"type":"check"}))
}
fn pass(seat: u8) -> Value {
    cmd(seat, json!({"type":"pass"}))
}
fn apply(effects: Vec<Value>) -> Value {
    cmd(0, json!({"type":"apply","effects":effects}))
}
fn run(g: &Value, actions: Vec<Value>) -> Value {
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
            json!({"version":8,"operation":"adjudicate","state":g,"actions":actions})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let r = ruling::response(&out.stdout);
    assert_eq!(
        out.status.success(),
        !matches!(
            r["status"].as_str(),
            Some("invalidRequest" | "illegal" | "invalidState")
        ),
        "{r}"
    );
    r
}
fn ok(g: &Value, actions: Vec<Value>) -> Value {
    let r = run(g, actions);
    assert_eq!(r["status"], "applied", "{r}");
    r
}
fn creature(id: u64, seat: u8, profile: Value) -> Value {
    permanent(
        id,
        seat,
        json!({"types":["creature"],"power":2,"toughness":3,"traits23":profile}),
    )
}
fn object(r: &Value, id: u64) -> &Value {
    r["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == id)
        .unwrap()
}
fn hit(n: u64) -> Value {
    json!({"type":"change","kind":"damage","subject":{"object":1},"amount":n})
}

#[test]
fn phased_bestow_rejoins_only_the_same_host_without_detach_triggers() {
    for leaves in [true, false] {
        let host = creature(1, 1, json!({}));
        let mut aura = permanent(
            2,
            0,
            json!({"types":["creature","enchantment"],
            "power":2,"toughness":3,"links23":[{"kind":"bestow","cost":{}}],
            "traits23":{"phasing":true},
            "triggers":[{"event":"becomesUnattached","itself":true,"effects":[]}]}),
        );
        aura["status"] = json!({"attachedTo":1,"bestowed":true});
        let mut state = game(vec![host, aura]);
        state["step"] = json!("untap");
        let mut actions = vec![check()];
        if leaves {
            actions.push(cmd(
                0,
                json!({"type":"move","object":1,"zone":"graveyard","player":1}),
            ));
        }
        let out = ok(&state, actions);
        let mut next = out["state"].clone();
        next["step"] = json!("untap");

        let returned = ok(&next, vec![check()]);

        assert_eq!(returned["state"]["stack"], json!([]));
        let item = returned["evaluated"]
            .as_array()
            .unwrap()
            .iter()
            .find(|o| o["id"] == 2)
            .unwrap();
        assert_eq!(
            item["front"]["types"]
                .as_array()
                .unwrap()
                .contains(&json!("creature")),
            leaves
        );
        assert_eq!(
            item["status"]["attachedTo"],
            if leaves { Value::Null } else { json!(1) }
        );
        for log in [&out, &returned] {
            assert!(log["events"]
                .as_array()
                .unwrap()
                .iter()
                .all(|e| e["event"] != "detached"));
        }
    }
}

#[test]
fn phases_before_untap_without_new_identity() {
    let mut g = game(vec![creature(1, 0, json!({"phasing":true}))]);
    g["step"] = json!("untap");
    g["objects"][0]["status"] = json!({"tapped":true,"plus":2});
    let r = ok(&g, vec![check()]);
    assert_eq!(r["evaluated"], json!([]));
    assert_eq!(object(&r, 1)["status"]["tapped"], true);
    let mut next = r["state"].clone();
    next["step"] = json!("untap");
    let r = ok(&next, vec![check()]);
    assert_eq!(r["evaluated"][0]["id"], 1);
    assert_eq!(object(&r, 1)["status"]["plus"], 2);
    assert_eq!(object(&r, 1)["status"]["tapped"], false);
}
#[test]
fn absorb_each_hit_before_lethal_damage() {
    for n in 1..=6 {
        let g = game(vec![creature(1, 0, json!({"absorb":[2]}))]);
        let r = ok(&g, vec![apply(vec![hit(n)])]);
        let o = object(&r, 1);
        if n >= 5 {
            assert_eq!(o["zone"], "graveyard")
        } else {
            assert_eq!(o["status"]["damage"], n.saturating_sub(2));
        }
    }
}
#[test]
fn changeling_receives_subtype_selected_effect() {
    let mut c = creature(1, 0, json!({}));
    c["front"]["definitions"] = json!([{"kind":"changeling"}]);
    let mut g = game(vec![c]);
    g["layers"] = json!([{"id":8,"timestamp":2,"selector":{"subtype":"Goblin"},"changes":[{"grant":"flying"}]}]);
    let r = ok(&g, vec![check()]);
    assert_eq!(r["evaluated"][0]["front"]["keywords"], json!(["flying"]));
    let mut blocker = creature(2, 1, json!({}));
    blocker["front"]["keywords"] = json!(["reach"]);
    let mut next = r["state"].clone();
    next["objects"].as_array_mut().unwrap().push(blocker);
    next["step"] = json!("declareBlockers");
    next["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}]});
    let block = cmd(
        1,
        json!({"type":"block","blocks":[{"blocker":2,"attacker":1}]}),
    );
    assert_eq!(
        ok(&next, vec![block.clone()])["state"]["combat"]["blocked"],
        json!([1])
    );
    next["objects"][1]["front"]["keywords"] = json!([]);
    assert_eq!(run(&next, vec![block])["reason"], "ineligibleBlock");
}
#[test]
fn armor_replaces_lethal_damage_not_zero_toughness() {
    let mut aura = permanent(
        2,
        0,
        json!({"types":["enchantment"],"subtypes":["Aura"],"enchant":"creature","traits23":{"umbraArmor":true}}),
    );
    aura["status"] = json!({"attachedTo":1});
    let g = game(vec![creature(1, 0, json!({})), aura]);
    let r = ok(&g, vec![apply(vec![hit(4)])]);
    assert_eq!(object(&r, 2)["zone"], "graveyard");
    assert_eq!(object(&r, 1)["id"], 1);
    assert_eq!(object(&r, 1)["status"]["damage"], 0);
    let r = ok(
        &g,
        vec![apply(vec![
            json!({"type":"modify","subject":{"object":1},"change":{"setToughness":0}}),
        ])],
    );
    assert_eq!(object(&r, 1)["zone"], "graveyard");
}
fn special(ins: Value) -> Value {
    cmd(0, json!({"type":"traits23","instruction":ins}))
}
#[test]
fn agenda_records_then_reveals_secret_name() {
    let mut g = game(vec![
        json!({"id":2,"card":2,"owner":0,"zone":"library","front":{"name":"Mountain","types":["land"]}}),
    ]);
    g["outsideCards"] = json!([{"card":1,"owner":0,"front":{"types":["conspiracy"],"traits23":{"hiddenAgenda":true,"agendaGrants":["indestructible"]}}}]);
    g["step"] = json!("untap");
    g["turn"] = json!(1);
    let set = ok(
        &g,
        vec![special(
            json!({"kind":"setAgenda","card":1,"name":"Mountain"}),
        )],
    );
    let o = object(&set, 1);
    assert_eq!(o["status"]["faceDown"], true);
    let r = ok(
        &set["state"],
        vec![
            check(),
            special(json!({"kind":"revealAgenda","object":o["id"]})),
            cmd(
                0,
                json!({"type":"move","object":2,"zone":"battlefield","player":0}),
            ),
        ],
    );
    assert_eq!(object(&r, 1)["status"]["faceDown"], false);
    assert_eq!(
        r["evaluated"][0]["front"]["keywords"],
        json!(["indestructible"])
    );
    assert!(r["events"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["details"]["name"] == "Mountain"));
}
#[test]
fn devoid_skips_color_selected_effect() {
    let mut c = creature(1, 0, json!({}));
    c["front"]["definitions"] = json!([{"kind":"devoid"}]);
    c["front"]["colors"] = json!([2]);
    let mut g = game(vec![c]);
    g["layers"] =
        json!([{"id":7,"timestamp":1,"selector":{"color":2},"changes":[{"grant":"flying"}]}]);
    let r = ok(&g, vec![check()]);
    assert_eq!(r["evaluated"][0]["front"]["colors"], json!([]));
    assert_eq!(r["evaluated"][0]["front"]["keywords"], json!([]));
    let mut next = r["state"].clone();
    next["objects"]
        .as_array_mut()
        .unwrap()
        .push(creature(2, 1, json!({})));
    next["step"] = json!("declareBlockers");
    next["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}}]});
    let block = cmd(
        1,
        json!({"type":"block","blocks":[{"blocker":2,"attacker":1}]}),
    );
    assert_eq!(
        ok(&next, vec![block.clone()])["state"]["combat"]["blocked"],
        json!([1])
    );
    next["objects"][0]["front"]["definitions"] = json!([]);
    assert_eq!(run(&next, vec![block])["reason"], "ineligibleBlock");
}
#[test]
fn ascend_counts_before_lethal_state_checks() {
    let mut cards: Vec<_> = (1..=9).map(|i| creature(i, 0, json!({}))).collect();
    cards.push(creature(10, 0, json!({"ascend":true})));
    cards[9]["status"] = json!({"damage":3});
    let r = ok(&game(cards), vec![check()]);
    assert_eq!(object(&r, 10)["zone"], "graveyard");
    assert_eq!(r["state"]["players"][0]["traits23"]["blessing"], true);
}
#[test]
fn companion_checks_deck_then_spends_three() {
    let mut g = game(vec![]);
    g["step"] = json!("untap");
    g["turn"] = json!(1);
    g["outsideCards"] = json!([{"card":20,"owner":0,"front":{"traits23":{"companionMaxMana":2}}}]);
    let set = ok(
        &g,
        vec![special(json!({"kind":"revealCompanion","card":20}))],
    );
    let mut main = set["state"].clone();
    main["step"] = json!("precombatMain");
    main["players"][0]["mana"] = json!([3, 0, 0, 0, 0, 0]);
    let r = ok(
        &main,
        vec![special(
            json!({"kind":"takeCompanion","payment":[3,0,0,0,0,0]}),
        )],
    );
    assert_eq!(object(&r, 20)["zone"], "hand");
    assert_eq!(r["state"]["players"][0]["mana"], json!([0, 0, 0, 0, 0, 0]));
}
#[test]
fn daybound_changes_face_before_untap() {
    let mut c = creature(1, 0, json!({"daybound":true}));
    c["back"] =
        json!({"name":"Night","types":["creature"],"toughness":4,"traits23":{"nightbound":true}});
    let mut g = game(vec![c]);
    g["step"] = json!("untap");
    g["traits23"] = json!({"night":false,"previousSpells":0});
    let r = ok(&g, vec![check()]);
    assert_eq!(r["evaluated"][0]["front"]["name"], "Night");
    assert_eq!(object(&r, 1)["status"]["transforms"], 1);
}
#[test]
fn sectors_require_other_controllers_to_choose_first() {
    let g = game(vec![
        creature(1, 0, json!({"spaceSculptor":true})),
        creature(2, 1, json!({})),
    ]);
    let r = run(&g, vec![check()]);
    assert_eq!(r["status"], "choiceRequired");
    assert_eq!(r["actor"], 1);
    assert_eq!(r["events"], json!([]));
    let mut answered = check();
    answered["choices"] = json!([2, 0]);
    let r = ok(&g, vec![answered]);
    assert_eq!(object(&r, 1)["status"]["traits23"]["sector"], "alpha");
    assert_eq!(object(&r, 2)["status"]["traits23"]["sector"], "gamma");
}
#[test]
fn living_metal_dies_only_on_controllers_turn() {
    for seat in [0, 1] {
        let g = game(vec![permanent(
            1,
            seat,
            json!({"types":["artifact"],"subtypes":["Vehicle"],"traits23":{"livingMetal":true}}),
        )]);
        let r = ok(&g, vec![check()]);
        assert_eq!(
            object(&r, 1)["zone"],
            if seat == 0 {
                "graveyard"
            } else {
                "battlefield"
            }
        );
    }
}
#[test]
fn solved_grants_keyword_after_end_step_trigger_resolves() {
    let mut g = game(vec![permanent(
        1,
        0,
        json!({"types":["enchantment"],"subtypes":["Case"],"traits23":{"toSolve":{"kind":"lifeAtLeast","amount":20},"solved":["indestructible"]}}),
    )]);
    g["step"] = json!("postcombatMain");
    let r = ok(
        &g,
        vec![
            pass(0),
            pass(1),
            pass(0),
            pass(1),
            apply(vec![json!({"type":"destroy","subject":{"object":1}})]),
        ],
    );
    assert_eq!(object(&r, 1)["zone"], "battlefield");
    assert_eq!(object(&r, 1)["status"]["traits23"]["solved"], true);
}
#[test]
fn max_speed_grants_indestructibility_at_four() {
    for speed in [3, 4] {
        let mut g = game(vec![creature(1, 0, json!({"maxSpeed":["indestructible"]}))]);
        g["players"][0]["traits23"] = json!({"speed":speed});
        let r = ok(&g, vec![apply(vec![hit(3)])]);
        assert_eq!(
            object(&r, 1)["zone"],
            if speed == 4 {
                "battlefield"
            } else {
                "graveyard"
            }
        );
    }
}
#[test]
fn engines_stack_only_one_speed_trigger_per_turn() {
    let g = game(vec![creature(1, 0, json!({"startYourEngines":true}))]);
    let lose = json!({"type":"change","subject":{"player":1},"kind":"loseLife","amount":2});
    let r = ok(
        &g,
        vec![check(), apply(vec![lose.clone(), lose]), pass(0), pass(1)],
    );
    assert_eq!(r["state"]["players"][0]["traits23"]["speed"], 2);
    assert_eq!(r["state"]["players"][1]["life"], 16);
}
#[test]
fn infinity_grants_indestructible_when_harnessed() {
    let g = game(vec![creature(1, 0, json!({"infinity":["indestructible"]}))]);
    let r = ok(
        &g,
        vec![apply(vec![
            json!({"type":"resource22","instruction":{"kind":"harness","subject":{"object":1}}}),
            hit(4),
        ])],
    );
    assert_eq!(object(&r, 1)["zone"], "battlefield");
    assert_eq!(object(&r, 1)["status"]["damage"], 4);
}
#[test]
fn power_up_reduces_entry_turn_cost_once() {
    let mut c = creature(1, 0, json!({"powerUp":[0]}));
    c["zone"] = json!("hand");
    c["controller"] = Value::Null;
    c["front"]["manaCost"] = json!({"generic":1,"required":[1,0,0,0,0,0]});
    c["front"]["abilities"] = json!([{"cost":{"generic":2},"effects":[{"type":"change","kind":"gainLife","subject":"controller","amount":3}]}]);
    let r = ok(
        &game(vec![c]),
        vec![cmd(
            0,
            json!({"type":"move","object":1,"zone":"battlefield","player":0}),
        )],
    );
    let id = object(&r, 1)["id"].clone();
    let activation = cmd(
        0,
        json!({"type":"activate","source":id,"ability":0,"proposal":{}}),
    );
    let r = ok(&r["state"], vec![activation.clone(), pass(0), pass(1)]);
    assert_eq!(r["state"]["players"][0]["life"], 23);
    assert_eq!(run(&r["state"], vec![activation])["rule"], "702.193a");
}
#[test]
fn teamwork_taps_checked_power_to_unlock_spell_effect() {
    let g = game(vec![
        creature(1, 0, json!({})),
        creature(2, 0, json!({})),
        json!({"id":3,"card":3,"owner":0,"zone":"hand","front":{"types":["sorcery"],"spell":{"cost":{}},"traits23":{"teamwork":4,"teamworkTarget":"player","teamworkEffects":[{"type":"change","kind":"gainLife","subject":{"target":0},"amount":4}]}}}),
    ]);
    let cast = |ids: Value| {
        cmd(
            0,
            json!({"type":"cast","card":3,"proposal":{"teamwork":ids,"targets":[{"player":1}]}}),
        )
    };
    let rejected = run(&g, vec![cast(json!([1]))]);
    assert_eq!(rejected["rule"], "702.194a");
    assert_eq!(object(&rejected, 1)["status"]["tapped"], false);
    let r = ok(&g, vec![cast(json!([1, 2])), pass(0), pass(1)]);
    assert_eq!(object(&r, 2)["status"]["tapped"], true);
    assert_eq!(r["state"]["players"][1]["life"], 24);
    let declined = ok(
        &g,
        vec![
            cmd(0, json!({"type":"cast","card":3,"proposal":{}})),
            pass(0),
            pass(1),
        ],
    );
    assert_eq!(declined["state"]["players"][1]["life"], 20);
}

#[test]
fn generated_absorb_harness_and_armor_match_lethal_boundary() {
    for amount in [2, 3, 4, 5] {
        for absorb in [0, 1, 2] {
            for harnessed in [false, true] {
                let mut c = creature(
                    1,
                    0,
                    json!({"absorb":[absorb],"infinity":["indestructible"]}),
                );
                c["status"] = json!({"harnessed":harnessed});
                let mut aura = permanent(
                    2,
                    0,
                    json!({"types":["enchantment"],"subtypes":["Aura"],"enchant":"creature","traits23":{"umbraArmor":true}}),
                );
                aura["status"] = json!({"attachedTo":1});
                let r = ok(&game(vec![c, aura]), vec![apply(vec![hit(amount)])]);
                let lethal = amount - absorb >= 3 && !harnessed;
                assert_eq!(object(&r, 1)["id"], 1);
                assert_eq!(
                    object(&r, 1)["status"]["damage"],
                    if lethal { 0 } else { amount - absorb }
                );
                assert_eq!(
                    object(&r, 2)["zone"],
                    if lethal { "graveyard" } else { "battlefield" }
                );
            }
        }
    }
}
