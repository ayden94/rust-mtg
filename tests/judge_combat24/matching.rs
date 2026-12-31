use super::*;

#[test]
fn all_two_by_two_declarations_match_the_independent_requirement_oracle() {
    // Bits 0,1 connect blocker 3 to A,B; bits 2,3 connect blocker 4.
    // A has menace; B accepts only one blocker. Both blockers want A;
    // one also wants B. An omitted taxed blocker need not volunteer.
    for extra in [false, true] {
        let mut b = creature(3, 1, &["mustBlock"]);
        b["front"]["combat24"] = json!({"additionalBlocks":u8::from(extra),"blockTax":1});
        let mut second = creature(2, 0, &[]);
        second["front"]["combat24"] = json!({"maximumBlockers":1});
        let mut game = state(
            "declareBlockers",
            vec![creature(1, 0, &["menace"]), second, b, creature(4, 1, &[])],
        );
        game["players"][1]["mana"] = json!([1, 0, 0, 0, 0, 0]);
        game["combat"] = json!({"attacks":[{"attacker":1,"defender":{"player":1}},{"attacker":2,"defender":{"player":1}}]});
        game["combatRules"] = json!([{"kind":"mustBlockAttacker","attacker":1,"blocker":3},{"kind":"mustBlockAttacker","attacker":1,"blocker":4},{"kind":"mustBlockAttacker","attacker":2,"blocker":3}]);
        // Explicit feasible matchings: nobody, B alone, both on A,
        // or both on A with blocker 3 also on B (permission required).
        let legal = if extra {
            &[0u8, 2, 8, 5, 7][..]
        } else {
            &[0u8, 2, 8, 5][..]
        };
        for mask in 0u8..16 {
            let taxed = mask & 3 != 0;
            let score = |m: u8| u8::from(m & 3 != 0) + (m & 7).count_ones() as u8;
            let best = legal
                .iter()
                .copied()
                .filter(|m| taxed || m & 3 == 0)
                .map(score)
                .max()
                .unwrap();
            let edges: Vec<_> = [(3, 1), (3, 2), (4, 1), (4, 2)]
                .into_iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, e)| e)
                .collect();
            let out = run(&game, vec![block(&edges)]);
            let accepted = legal.contains(&mask) && score(mask) == best;
            assert_eq!(
                out["status"],
                if accepted { "applied" } else { "illegal" },
                "mask={mask} extra={extra}: {out}"
            );
            assert_eq!(
                out["state"]["players"][1]["mana"][0],
                u8::from(!accepted || !taxed)
            );
        }
    }
}

#[test]
fn stealing_a_shared_blocker_removes_all_edges_but_does_not_unblock_attackers() {
    let mut b = creature(3, 1, &[]);
    b["front"]["combat24"] = json!({"additionalBlocks":1});
    let g = state(
        "declareAttackers",
        vec![creature(1, 0, &[]), creature(2, 0, &["trample"]), b],
    );
    let steal = cmd(
        0,
        json!({"type":"apply","effects":[{"type":"modify","subject":{"object":3},"change":{"control":0}}]}),
    );
    let out = run(
        &g,
        vec![
            attack(&[1, 2], player(1)),
            pass(0),
            pass(1),
            block(&[(3, 1), (3, 2)]),
            steal,
            pass(0),
            pass(1),
        ],
    );
    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["state"]["combat"]["blocks"], json!([]));
    assert_eq!(out["state"]["combat"]["blocked"], json!([1, 2]));
    assert_eq!(
        run(&out["state"], vec![assign(vec![hit(2, player(1), 3)])])["state"]["players"][1]["life"],
        17
    );
}
