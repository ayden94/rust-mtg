use super::*;

fn creature(id: u8, owner: u8, keywords: &[&str]) -> Value {
    json!({"id":id,"card":id,"owner":owner,"controller":owner,"zone":"battlefield",
        "front":{"types":["creature"],"power":3,"toughness":3,"keywords":keywords}})
}

fn board() -> Value {
    let mut state = game("declareAttackers");
    state["objects"] = json!([
        creature(1, 0, &["vigilance"]),
        creature(2, 1, &["mustAttack", "menace"]),
        creature(3, 2, &["mustBlock"]),
        creature(4, 3, &[])
    ]);
    state["combatRules"] = json!([{"kind":"attackerLimit","player":0,"maximum":1},
        {"kind":"cantAttackAlone","attacker":2}]);
    state
}

fn joint() -> Value {
    json!({"actor":0,"action":{"type":"attack","attacks":[
        {"attacker":1,"defender":{"player":2}},{"attacker":2,"defender":{"player":3}}]}})
}

#[test]
fn empty_block_still_belongs_to_defending_team_after_last_attacker_leaves() {
    let state = game("declareBlockers");

    let result = run(
        &state,
        json!([{"actor":2,"action":{"type":"block","blocks":[]}}]),
        "applied",
    );

    assert_eq!(result["state"]["combat"]["blockSeats"], json!([2]));
    assert_eq!(result["state"]["combat"]["declared"], true);
}

#[test]
fn departed_defender_gets_no_damage_but_teammate_can_still_block() {
    let mut state = game("declareAttackers");
    state["objects"] = json!([creature(1, 1, &["trample"]), creature(2, 3, &[])]);
    let actions = json!([{"actor":0,"action":{"type":"attack","attacks":[{"attacker":1,"defender":{"player":2}}]}},
        {"actor":2,"action":{"type":"concede"}},pass(0),pass(3),
        {"actor":3,"action":{"type":"block","blocks":[{"blocker":2,"attacker":1}]}},
        pass(0),pass(3),{"actor":0,"action":{"type":"assign","hits":[
            {"source":1,"victim":{"object":2},"amount":3},{"source":2,"victim":{"object":1},"amount":3}]}}]);

    let result = run(&state, actions, "applied");

    assert_eq!(result["state"]["players"][2]["lost"], true);
    assert_eq!(result["state"]["players"][3]["life"], 20);
    assert_eq!(result["evaluated"], json!([]));
}

#[test]
fn joint_attack_maximizes_requirements_and_forbids_attacking_an_ally() {
    let mut omit = joint();
    omit["action"]["attacks"].as_array_mut().unwrap().pop();
    let mut ally = joint();
    ally["action"]["attacks"][1]["defender"] = json!({"player":0});
    let mut alone = joint();
    alone["action"]["attacks"].as_array_mut().unwrap().remove(0);

    for (action, reason) in [
        (omit, "attackRequirement"),
        (ally, "illegalDefender"),
        (alone, "attackGroup"),
    ] {
        let out = run(&board(), json!([action]), "illegal");

        assert_eq!(out["reason"], reason);
        assert_eq!(out["events"], json!([]));
        assert_eq!(out["state"]["combat"]["attacks"], json!([]));
    }
}

#[test]
fn menace_requires_a_joint_block_and_both_sides_assign_before_deaths() {
    let state = board();
    let block = json!({"actor":2,"action":{"type":"block","blocks":[
        {"blocker":3,"attacker":2},{"blocker":4,"attacker":2}]}});
    let mut one = block.clone();
    one["action"]["blocks"].as_array_mut().unwrap().pop();
    let assign = json!({"actor":0,"action":{"type":"assign","hits":[
        {"source":1,"victim":{"player":2},"amount":3},
        {"source":2,"victim":{"object":3},"amount":3},
        {"source":3,"victim":{"object":2},"amount":3},
        {"source":4,"victim":{"object":2},"amount":3}]}});

    let rejected = run(&state, json!([joint(), pass(1), pass(3), one]), "illegal");
    let result = run(
        &state,
        json!([joint(), pass(1), pass(3), block, pass(0), pass(2), assign]),
        "applied",
    );

    assert_eq!(rejected["reason"], "menace");
    assert_eq!(rejected["committed"], 3);
    assert_eq!(rejected["state"]["combat"]["blocks"], json!([]));
    assert_eq!(result["state"]["players"][2]["life"], 17);
    let dead: Vec<_> = result["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["zone"] == "graveyard")
        .map(|o| o["card"].as_u64().unwrap())
        .collect();
    assert_eq!(dead, vec![3, 2]);
}

#[test]
fn generated_combat_damage_lifelink_infect_and_sba_match_independent_pool_totals() {
    for giant in [false, true] {
        for infect in [false, true] {
            for recipient in [2usize, 3] {
                for hit in [1, 2, 3, 4] {
                    let mut state = game("combatDamage");
                    state["teams26"] = json!({"twoHeadedGiant":giant});
                    let mut keywords = vec!["lifelink"];
                    if infect {
                        keywords.push("infect");
                    }
                    let mut attacker = creature(1, 1, &keywords);
                    attacker["front"]["power"] = json!(hit);
                    state["objects"] = json!([attacker]);
                    state["combat"] =
                        json!({"attacks":[{"attacker":1,"defender":{"player":recipient}}]});
                    for seat in [2, 3] {
                        state["players"][seat]["life"] = json!(3);
                        state["players"][seat]["poison"] = json!(if giant { 12 } else { 7 });
                    }
                    let action = json!({"actor":0,"action":{"type":"assign","hits":[
                        {"source":1,"victim":{"player":recipient},"amount":hit}]}});

                    let out = run(
                        &state,
                        json!([action]),
                        if giant && hit >= 3 {
                            "gameOver"
                        } else {
                            "applied"
                        },
                    );

                    let players = &out["state"]["players"];
                    assert_eq!(players[0]["life"], if giant { 20 + hit } else { 20 });
                    assert_eq!(players[1]["life"], 20 + hit);
                    for seat in [2, 3] {
                        let dealt = if giant || seat == recipient { hit } else { 0 };
                        assert_eq!(players[seat]["life"], if infect { 3 } else { 3 - dealt });
                        assert_eq!(
                            players[seat]["poison"],
                            (if giant { 12 } else { 7 }) + if infect { dealt } else { 0 }
                        );
                        assert_eq!(players[seat]["lost"], dealt >= 3);
                    }
                }
            }
        }
    }
}
