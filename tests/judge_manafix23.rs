#[path = "counter23/fixture.rs"]
pub mod fixture;
mod ruling;
use fixture::*;
use serde_json::{json, Value};

const WHITE: [u64; 6] = [1, 0, 0, 0, 0, 0];
const BLUE: [u64; 6] = [0, 1, 0, 0, 0, 0];
const RED: [u64; 6] = [0, 0, 0, 1, 0, 0];

fn board(helper: [u64; 6]) -> Value {
    let mut spell = hand(1, json!([{"kind":"sunburst"}]));
    spell["front"]["spell"] = json!({"cost":{"generic":2},"price23":[{"kind":"assist"}]});
    let mut s = game(json!([spell]));
    s["players"][0]["mana"] = json!(WHITE);
    s["players"][1]["mana"] = json!(helper);
    s
}

fn assist(helper: [u64; 6]) -> Value {
    let mut cmd = cast(json!({"payment":WHITE,"price23":{"assist":{"player":1,"payment":helper}}}));
    cmd["choices"] = json!([1]);
    cmd
}

#[test]
fn sunburst_counts_distinct_colors_from_both_players() {
    for (helper, colors) in [(BLUE, 2), (WHITE, 1)] {
        let out = ok(&board(helper), json!([assist(helper), pass(0), pass(1)]));

        assert_eq!(card(&out, 1)["status"]["plus"], colors);
    }
}

#[test]
fn increment_triggers_on_combined_spending_of_the_same_color() {
    let mut s = board(WHITE);
    s["objects"]
        .as_array_mut()
        .unwrap()
        .push(permanent(2, json!([{"kind":"increment"}])));

    let out = ok(&s, json!([assist(WHITE), pass(0), pass(1)]));

    assert_eq!(card(&out, 2)["status"]["plus"], 1);
    assert_eq!(card(&out, 1)["zone"], "stack");
}

#[test]
fn declined_assist_reduction_and_convoke_are_not_mana_spent() {
    let mut s = board(BLUE);
    s["objects"]
        .as_array_mut()
        .unwrap()
        .push(permanent(2, json!([{"kind":"increment"}])));
    s["objects"][1]["front"]["colors"] = json!([1]);
    s["objects"][0]["front"]["spell"] = json!({"cost":{"generic":2,"required":BLUE},
        "reduction":1,"price23":[{"kind":"assist"},{"kind":"convoke"}]});
    let mut cmd = assist(BLUE);
    cmd["choices"] = json!([0]);
    cmd["action"]["proposal"]["price23"]["substitute"] =
        json!([{"kind":"convoke","object":2,"color":1}]);

    let out = ok(&s, json!([cmd, pass(0), pass(1)]));

    assert_eq!(card(&out, 1)["zone"], "battlefield");
    assert_eq!(card(&out, 1)["status"]["plus"], 1);
    assert_eq!(card(&out, 2)["status"]["plus"], 0);
    assert_eq!(out["state"]["players"][1]["mana"], json!(BLUE));
}

#[test]
fn assist_spends_firebending_red_only_on_successful_payment() {
    let mut s = board([0; 6]);
    s["active"] = json!(1);
    s["priority"] = json!(1);
    s["step"] = json!("declareAttackers");
    s["objects"][0]["front"]["keywords"] = json!(["flash"]);
    s["objects"].as_array_mut().unwrap().push(
        json!({"id":2,"card":2,"owner":1,"controller":1,"zone":"battlefield",
        "front":{"types":["creature"],"power":2,"toughness":2,"battle23":[{"firebending":1}]}}),
    );
    let attack = json!({"actor":1,"action":{"type":"attack","attacks":[{"attacker":2,"defender":{"player":0}}]}});
    let combat = ok(&s, json!([attack, pass(1), pass(0), pass(1)]));
    let ready = &combat["state"];
    assert_eq!(ready["players"][1]["battle23"], 1);
    let mut short = assist(RED);
    short["action"]["proposal"]["payment"] = json!([0, 0, 0, 0, 0, 0]);
    let failed = run(ready, json!([short]));
    assert_eq!(failed["reason"], "manaPayment");
    assert_eq!(failed["state"], *ready);
    let paid = ok(ready, json!([assist(RED)]));

    assert_eq!(card(&paid, 1)["zone"], "stack");
    assert_eq!(paid["state"]["players"][1]["mana"][3], 0);
    assert_eq!(
        paid["state"]["players"][1]["battle23"]
            .as_u64()
            .unwrap_or(0),
        0
    );
}
