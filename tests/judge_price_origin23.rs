pub mod price23;
mod ruling;
use price23::*;
use serde_json::{json, Value};

fn mixed(zone: &str, origin: Value, power: Value) -> Value {
    let mut g = game(power);
    g["objects"][0]["zone"] = json!(zone);
    g["objects"][0]["front"]["origin23"] = origin;
    spell(&mut g)["cost"] = json!({"generic":4});
    g
}

fn flashback(power: Value) -> Value {
    mixed(
        "graveyard",
        json!({"kind":"flashback","cost":{"generic":1}}),
        power,
    )
}

fn rejected(g: Value, action: Value, reason: &str) {
    let checkpoint = applied(g, vec![])["state"].clone();
    let out = run(checkpoint.clone(), vec![action]);
    assert_eq!(out["reason"], reason);
    assert_eq!(out["state"], checkpoint);
    assert_eq!(out["events"], json!([]));
}

#[test]
fn flashback_exiles_even_when_buyback_is_paid() {
    let g = flashback(json!({"kind":"buyback","cost":{"life":2}}));
    let out = resolve(
        g,
        json!({"origin23":"cast","payment":[1,0,0,0,0,0],
        "price23":{"take":[{"index":0}]}}),
    );
    assert_eq!(life(&out), 18);
    assert_eq!(card(&out, 1)["zone"], "exile");
}

#[test]
fn flashback_kicker_binds_text_and_reverses_early_life_payment_on_underpayment() {
    let g = flashback(
        json!({"kind":"kicker","cost":{"life":2},"linked":{"effects":[
        {"type":"change","subject":"controller","kind":"gainLife","amount":5}]}}),
    );
    let mut p = json!({"origin23":"cast","price23":{"take":[{"index":0}]},"paymentOrder":[1,0]});
    rejected(g.clone(), cast(p.clone()), "manaPayment");
    p["payment"] = json!([1, 0, 0, 0, 0, 0]);
    let out = resolve(g, p);
    assert_eq!(life(&out), 23);
    assert_eq!(mana(&out)[0], 3);
    assert_eq!(card(&out, 1)["zone"], "exile");
}

#[test]
fn cleave_cannot_replace_flashback_but_can_pay_for_jump_start() {
    let cleave = json!({"kind":"cleave","cost":{"life":3},"bracketed":{}});
    let p = json!({"origin23":"cast","price23":{"take":[{"index":0}]}});
    rejected(
        flashback(cleave.clone()),
        cast(p.clone()),
        "multipleAlternativeCosts",
    );
    let mut g = mixed("graveyard", json!({"kind":"jumpStart"}), cleave);
    g["objects"][3]["zone"] = json!("hand");
    let mut p = p;
    p["discard"] = json!([4]);
    let out = resolve(g, p);
    assert_eq!(card(&out, 4)["zone"], "graveyard");
    assert_eq!(card(&out, 1)["zone"], "exile");
    assert_eq!(life(&out), 17);
}

#[test]
fn foretell_preparation_cannot_spend_spell_convoke() {
    let g = mixed(
        "hand",
        json!({"kind":"foretell","cost":{}}),
        json!({"kind":"convoke"}),
    );
    let prepare = json!({"actor":0,"action":{"type":"origin23","card":1,"proposal":{
        "payment":[1,0,0,0,0,0],"price23":{"substitute":[{"kind":"convoke","object":2}]}}}});
    rejected(g, prepare, "unexpectedCastChoices");
}

#[test]
fn fused_spell_can_pay_buyback_printed_on_its_right_half() {
    let mut g = mixed("hand", json!({"kind":"fuse"}), json!({"kind":"convoke"}));
    g["objects"][0]["split"] = json!({"types":["instant"],"spell":{"cost":{"generic":1},
        "price23":[{"kind":"buyback","cost":{"life":2}}]}});
    let out = resolve(
        g,
        json!({"origin23":"cast","payment":[4,0,0,0,0,0],
        "price23":{"take":[{"index":1}],"substitute":[{"kind":"convoke","object":2}]}}),
    );
    assert_eq!(card(&out, 1)["zone"], "hand");
    assert_eq!(life(&out), 18);
    assert_eq!(card(&out, 2)["status"]["tapped"], true);
}

#[test]
fn offering_changes_timing_not_flashback_zone_or_prohibitions() {
    let mut g = flashback(json!({"kind":"offering","quality":{"type":"artifact"}}));
    g["objects"][0]["front"]["types"] = json!(["sorcery"]);
    g["step"] = json!("upkeep");
    let mut p = sacrifice();
    rejected(g.clone(), cast(p.clone()), "cannotCast");
    p["origin23"] = json!("cast");
    let out = resolve(g.clone(), p.clone());
    assert_eq!(card(&out, 2)["zone"], "graveyard");
    assert_eq!(card(&out, 1)["zone"], "exile");
    g["permissions"] = json!([{"object":1,"actor":0,"zone":"graveyard","prohibit":true}]);
    rejected(g, cast(p), "cannotCast");
}

#[test]
fn madness_trigger_allows_kicker_but_not_a_second_alternative() {
    let mut g = mixed(
        "hand",
        json!({"kind":"madness","cost":{"generic":1}}),
        json!({"kind":"cleave","cost":{},"bracketed":{}}),
    );
    spell(&mut g)["price23"]
        .as_array_mut()
        .unwrap()
        .push(json!({"kind":"kicker","cost":{"life":2}}));
    let discard = json!({"actor":0,"action":{"type":"apply","effects":[
        {"type":"discard","subject":"controller","count":1}]}});
    let pending = applied(g, vec![discard, pass(0)])["state"].clone();
    let mut accept = json!({"actor":1,"choices":[1],"action":{"type":"passWithCast","proposal":{
        "price23":{"take":[{"index":0}]}}}});
    rejected(pending.clone(), accept.clone(), "multipleAlternativeCosts");
    accept["action"]["proposal"] =
        json!({"price23":{"take":[{"index":1}]},"payment":[1,0,0,0,0,0]});
    let out = applied(pending, vec![accept]);
    assert_eq!(card(&out, 1)["zone"], "stack");
    assert_eq!(life(&out), 18);
    assert_eq!(mana(&out)[0], 3);
}

#[test]
fn rebound_and_buyback_let_the_controller_choose_the_departure() {
    let g = mixed(
        "hand",
        json!({"kind":"rebound"}),
        json!({"kind":"buyback","cost":{}}),
    );
    let pending = applied(
        g,
        vec![
            cast(json!({"payment":[4,0,0,0,0,0],"price23":{"take":[{"index":0}]}})),
            pass(0),
        ],
    );
    let request = run(pending["state"].clone(), vec![pass(1)]);
    assert_eq!(request["status"], "choiceRequired");
    assert_eq!(request["state"], pending["state"]);
    for (choice, zone) in [(0, "hand"), (1, "exile")] {
        let mut choose = pass(1);
        choose["choices"] = json!([choice]);
        let out = applied(pending["state"].clone(), vec![choose]);
        assert_eq!(card(&out, 1)["zone"], zone);
        assert_eq!(
            out["state"]["delayed"].as_array().map_or(0, Vec::len),
            choice
        );
    }
}
