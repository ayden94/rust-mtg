use super::*;

fn shared(step: &str) -> Value {
    json!({"players":[{"life":20,"team":0},{"life":20,"team":0},
        {"life":20,"team":1},{"life":20,"team":1}],
        "active":0,"priority":0,"turn":2,"step":step,"variant":"teams",
        "teams26":{},"objects":[],"nextId":10})
}

#[test]
fn second_head_phases_with_attached_equipment_before_team_untaps() {
    let mut game = shared("untap");
    game["objects"] = json!([
        {"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":2,"traits23":{"phasing":true}},
            "status":{"tapped":true}},
        {"id":2,"card":2,"owner":2,"controller":2,"zone":"battlefield",
            "front":{"types":["artifact"],"subtypes":["Equipment"]},"status":{"attachedTo":1}}
    ]);

    let result = run(
        &game,
        json!([{"actor":0,"action":{"type":"check"}}]),
        "applied",
    );

    assert_eq!(result["evaluated"], json!([]));
    for id in [0, 1] {
        assert_eq!(
            result["state"]["objects"][id]["status"]["traits23"]["phasedUnder"],
            1
        );
    }
    assert_eq!(result["state"]["objects"][0]["status"]["tapped"], true);
}

#[test]
fn joint_declarations_charge_each_attacker_and_blocker_controller_once() {
    let mut game = shared("declareAttackers");
    game["players"][1]["mana"] = json!([1, 0, 0, 0, 0, 0]);
    game["objects"] = json!([
        {"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":2,"combat24":{"attackTax":1}}},
        {"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":2}},
        {"id":3,"card":3,"owner":3,"controller":3,"zone":"battlefield",
            "front":{"types":["creature"],"toughness":2,"combat24":{"blockTax":1,"additionalBlocks":1}}},
        {"id":4,"card":4,"owner":3,"controller":3,"zone":"battlefield",
            "front":{"types":["land"],"manaLane":0}}
    ]);
    let actions = json!([{"actor":0,"action":{"type":"attack","attacks":[
        {"attacker":1,"defender":{"player":2}},{"attacker":2,"defender":{"player":3}}]}},
        pass(1),pass(3),{"actor":2,"action":{"type":"block","combat24":{"manaSources":[4]},"blocks":[
            {"blocker":3,"attacker":1},{"blocker":3,"attacker":2}]}}]);

    let result = run(&game, actions, "applied");

    assert_eq!(
        result["state"]["combat"]["blocks"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(result["state"]["objects"][3]["status"]["tapped"], true);
    let payers: Vec<_> = result["events"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["event"] == "declarationCostPaid")
        .map(|e| e["details"]["actor"].clone())
        .collect();
    assert_eq!(payers, vec![json!(1), json!(3)]);
    for s in [1, 3] {
        assert_eq!(result["state"]["players"][s]["mana"][0], 0);
    }
}

#[test]
fn hideaway_on_seat_31_keeps_the_card_private_from_its_primary() {
    let mut game = shared("upkeep");
    game["players"] = json!((0..32)
        .map(|s| json!({"life":20,"team":u8::from(s>=16)}))
        .collect::<Vec<_>>());
    game["objects"] = json!([
        {"id":1,"card":1,"owner":31,"zone":"hand","front":{"types":["land"],
            "links23":[{"kind":"hideaway","count":1}]}},
        {"id":2,"card":2,"owner":31,"zone":"library","front":{"name":"Private-Summit","types":["land"]}}
    ]);
    let actions = json!([{"actor":31,"action":{"type":"move","object":1,"player":31,"zone":"battlefield"}},
        pass(0),pass(31)]);

    let result = run(&game, actions, "applied");

    for viewer in [0, 16, 31] {
        let view = cli(
            json!({"version":8,"operation":"view","state":result["state"],"viewer":viewer}),
            "applied",
        );
        assert_eq!(view.to_string().contains("Private-Summit"), viewer == 31);
    }
}

#[test]
fn secondary_member_proposes_an_exact_cycle_with_one_pass_per_team() {
    let mut game = shared("upkeep");
    game["objects"] = json!([{"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
        "front":{"types":["artifact"],"abilities":[{"cost":{"tap":true},
        "effects":[{"type":"untap","subject":"source"}]}]}}]);
    let body = json!([{"actor":1,"action":{"type":"activate","source":1,"ability":0,"proposal":{}}},
        pass(0),pass(3)]);
    let native = run(&game, body.clone(), "applied");
    let proposal = json!([{"actor":1,"action":{"type":"loop25","instruction":{
        "type":"exact","rounds":1000,"body":body,"responses":[{"actor":2,"type":"accept"},
        {"actor":3,"type":"accept"},{"actor":0,"type":"accept"}]}}}]);

    let result = run(&game, proposal, "applied");

    assert_eq!(result["state"], native["state"]);
    assert_eq!(result["events"][0]["details"]["round"], 1000);
}

#[test]
fn concurrent_markers_stop_shortcut_negotiation_before_asking_unrelated_seats() {
    let game = melee("upkeep");
    let actions = json!([{"actor":31,"marker":1,"action":{"type":"loop25","instruction":{
        "type":"exact","rounds":2,"body":[pass(31)],"responses":[]}}}]);

    let result = run(&game, actions, "unsupported");

    assert_eq!(result["rule"], "807.5");
    assert_eq!(result["committed"], 0);
    assert_eq!(result["events"], json!([]));
}

#[test]
fn secondary_attack_trigger_credits_firebending_to_its_controller() {
    let mut game = shared("declareAttackers");
    game["objects"] = json!([{"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
      "front":{"types":["creature"],"power":2,"toughness":2,"battle23":[{"firebending":2}]}}]);
    let actions = json!([{"actor":0,"action":{"type":"attack","attacks":[{"attacker":1,"defender":{"player":3}}]}},pass(1),pass(2)]);

    let result = run(&game, actions, "applied");

    assert_eq!(result["state"]["players"][1]["mana"][3], 2);
    assert_eq!(result["state"]["players"][0]["mana"][3], 0);
}

#[test]
fn speed_observes_only_life_loss_within_its_controllers_radius() {
    let mut game = json!({"players":vec![json!({"life":20});5], "step":"upkeep","turn":2,"active":0,"priority":0,"nextId":1,"objects":[],"seats26":{"kind":"unequal","radii":[1,2,2,2,2]}});
    game["players"][0]["traits23"] = json!({"speed":1});
    let actions = json!([{"actor":2,"action":{"type":"apply","effects":[{"type":"change","kind":"loseLife","amount":1,"subject":"controller"}]}}]);

    let result = run(&game, actions, "applied");

    assert_eq!(result["state"]["players"][2]["life"], 19);
    assert_eq!(result["state"]["stack"], json!([]));
}

fn instant(id: u8, seat: u8) -> Value {
    json!({"id":id,"card":id,"owner":seat,"zone":"hand","front":{"types":["instant"],"spell":{"cost":{}}}})
}

fn cast(actor: u8, card: u8) -> Value {
    json!({"actor":actor,"action":{"type":"cast","card":card,"proposal":{}}})
}

#[test]
fn night_ends_when_one_head_casts_twice_but_not_when_each_casts_once() {
    for (first, night) in [(1, false), (0, true)] {
        let mut game = shared("endStep");
        game["traits23"] = json!({"night":true});
        game["objects"] = json!([instant(1, first), instant(2, 1)]);
        let actions = json!([
            cast(first, 1),
            cast(1, 2),
            pass(0),
            pass(2),
            pass(1),
            pass(3),
            pass(0),
            pass(2)
        ]);

        let result = run(&game, actions, "applied");

        assert_eq!(result["state"]["traits23"]["night"], night);
    }
}

#[test]
fn extort_drains_both_heads_but_counts_the_shared_loss_once() {
    let mut game = shared("upkeep");
    game["teams26"] = json!({"twoHeadedGiant":true});
    game["players"][0]["mana"] = json!([1, 0, 0, 0, 0, 0]);
    game["objects"] = json!([instant(1,0),{"id":2,"card":2,"owner":0,"controller":0,"zone":"battlefield",
        "front":{"types":["artifact"],"cast23":["extort"]}}]);
    let actions = json!([cast(0,1),pass(0),{"actor":2,"choices":[1],"action":{"type":"pass"}}]);

    let result = run(&game, actions, "applied");

    for (seat, life) in [22, 22, 18, 18].into_iter().enumerate() {
        assert_eq!(result["state"]["players"][seat]["life"], life);
    }
}

#[test]
fn team_orders_both_secondary_members_suspend_and_fading_triggers() {
    let mut game = shared("untap");
    game["objects"] = json!([{"id":1,"card":1,"owner":1,"controller":1,"zone":"battlefield",
        "front":{"types":["artifact"],"counter23":[{"kind":"fading","n":1}]}},
        {"id":2,"card":2,"owner":1,"zone":"exile","front":{"types":["instant"],
            "origin23":{"kind":"suspend","counters":2,"cost":{}}},"status":{"time":2}}]);

    let result = run(
        &game,
        json!([{"actor":0,"choices":[0],"action":{"type":"check"}}]),
        "applied",
    );

    let stack = &result["state"]["stack"];
    assert_eq!(stack[0]["source"], 1);
    assert_eq!(stack[1]["source"], 2);
    assert_eq!(stack[0]["controller"], 1);
}

#[test]
fn switching_markers_keeps_spell_and_graveyard_counts_on_their_own_turn() {
    let mut game = melee("upkeep");
    game["objects"] = json!([instant(1, 31), instant(2, 3)]);
    game["cast23"] = json!({"casts":2,"graves":3});
    let mut first = cast(31, 1);
    first["marker"] = json!(1);
    let mut second = cast(3, 2);
    second["marker"] = json!(2);

    let result = run(&game, json!([first, second]), "applied");

    let state = &result["state"];
    assert_eq!(state["cast23"]["casts"], 1);
    assert_eq!(state["cast23"]["graves"], 0);
    let saved = &state["seats26"]["markers"]["others"][0];
    assert_eq!(saved["number"], 1);
    assert_eq!(saved["casts"], 3);
    assert_eq!(saved["graves"], 3);
}
