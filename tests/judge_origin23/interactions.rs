use super::*;

#[test]
fn unrelated_exile_card_cannot_import_warp_permission() {
    let mut s = creature("dash", "exile");
    s["turn"] = json!(2);
    s["objects"][0]["status"] = json!({"origin23":{"warped":1}});
    let out = judge(&s, json!([normal(1)]), "invalidState");
    assert_eq!(out["reason"], "origin23History");
}

#[test]
fn generated_zero_toughness_beats_indestructible_and_preserves_death_rules() {
    for name in ["dash", "blitz", "warp", "unearth", "escape"] {
        for indestructible in [false, true] {
            let grave = matches!(name, "unearth" | "escape");
            let mut s = creature(name, if grave { "graveyard" } else { "hand" });
            s["objects"][0]["front"]["toughness"] = json!(0);
            if indestructible {
                s["objects"][0]["front"]["keywords"] = json!(["indestructible"]);
            }
            add(&mut s, "land", "library");
            let start = if name == "unearth" {
                prepare(1)
            } else {
                cast(1, 1)
            };
            let out = play(&s, json!([start, pass(0), pass(1)]));
            let expected = if name == "unearth" {
                "exile"
            } else {
                "graveyard"
            };
            assert_eq!(zone(&out), expected, "{name}");
            if name == "blitz" {
                let drawn = resolve(&out["state"]);
                assert_eq!(object(&drawn["state"], 2)["zone"], "hand");
            } else {
                assert_eq!(out["state"]["stack"], json!([]));
            }
        }
    }
}

#[test]
fn generated_blink_forgets_paid_ability_and_delayed_reference() {
    for name in ["warp", "blitz", "dash"] {
        let active = enter(&creature(name, "hand"));
        let blink = effect(json!({"type":"blink","subject":{"object":11}}));
        let returned = play(&active["state"], json!([blink]));
        let later = end(&returned["state"]);
        assert_eq!(zone(&later), "battlefield");
        assert_eq!(object(&later["state"], 1)["id"], 13);
        assert_eq!(later["evaluated"][0]["front"]["keywords"], json!([]));
    }
}

#[test]
fn harmonize_tap_and_jump_start_discard_reverse_on_failed_mana() {
    for kind in ["harmonize", "jumpStart"] {
        let tap = kind == "harmonize";
        let mut s = if tap {
            instant(kind, "graveyard")
        } else {
            state("instant", "graveyard", json!({"kind":kind}))
        };
        add(&mut s, "creature", if tap { "battlefield" } else { "hand" });
        let checkpoint = play(&s, json!([]));
        let p = if tap {
            json!({"origin23":"tap","specialObjects":[2],"paymentOrder":[0,1],"payment":[1,0,0,0,0,0]})
        } else {
            json!({"origin23":"cast","discard":[2],"paymentOrder":[1,0]})
        };
        let action = cmd(json!({"type":"cast","card":1,"proposal":p}));
        let out = judge(&checkpoint["state"], json!([action]), "illegal");
        assert_eq!(out["reason"], "manaPayment");
        assert_eq!(out["state"], checkpoint["state"]);
        assert_eq!(out["events"], json!([]));
    }
}

#[test]
fn jump_start_cost_discards_madness_and_trigger_stacks_above_spell() {
    let mut s = state("instant", "graveyard", json!({"kind":"jumpStart"}));
    add(&mut s, "creature", "hand");
    s["objects"][1]["front"]["origin23"] = json!({"kind":"madness","cost":{"generic":1}});
    let mut c = cast(1, 4);
    c["action"]["proposal"]["discard"] = json!([2]);
    let pending = play(&s, json!([c, pass(0)]));
    assert_eq!(pending["state"]["stack"][1]["source"], 10);
    rollback(&pending["state"], pay_trigger(0), "illegal");
    let over = play(&pending["state"], json!([pay_trigger(1)]));
    assert_eq!(over["state"]["stack"][0]["source"], 12);
    let out = end(&over["state"]);
    assert_eq!(zone(&out), "exile");
    assert_eq!(object(&out["state"], 2)["zone"], "battlefield");
}

#[test]
fn mayhem_without_cost_allows_one_discarded_land_play() {
    let s = state("land", "hand", json!({"kind":"mayhem"}));
    let out = play(
        &s,
        json!([discard(), cmd(json!({"type":"playLand","object":10}))]),
    );
    assert_eq!(zone(&out), "battlefield");
    assert_eq!(out["state"]["players"][0]["landsPlayed"], 1);
}

#[test]
fn countered_rebound_and_failed_retrace_leave_no_permission() {
    let s = state("instant", "hand", json!({"kind":"rebound"}));
    let out = play(&s, json!([normal(1), counter()]));
    assert_eq!(zone(&out), "graveyard");
    assert!(out["state"].get("delayed").is_none());
    let mut s = state("instant", "graveyard", json!({"kind":"retrace"}));
    add(&mut s, "instant", "hand");
    let mut c = cast(1, 4);
    c["action"]["proposal"]["specialObjects"] = json!([2]);
    rollback(&play(&s, json!([]))["state"], c, "illegal");
}

#[test]
fn explicit_prohibitions_defeat_flashback_and_suspend() {
    for kind in ["flashback", "suspend"] {
        let mut s = instant(
            kind,
            if kind == "suspend" {
                "hand"
            } else {
                "graveyard"
            },
        );
        let action = if kind == "suspend" {
            s["objects"][0]["front"]["origin23"]["counters"] = json!(1);
            prepare(1)
        } else {
            cast(1, 1)
        };
        s["permissions"] =
            json!([{"object":1,"actor":0,"zone":s["objects"][0]["zone"],"prohibit":true}]);
        assert_eq!(
            judge(&s, json!([action]), "illegal")["reason"],
            "cannotCast"
        );
    }
}
