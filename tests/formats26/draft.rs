use super::*;

fn card(id: u64) -> Value {
    json!({"id":id,"front":{"name":format!("Pick-{id}"),"types":["creature"],"power":1,"toughness":1}})
}

fn table() -> Value {
    let rounds = (0..3)
        .map(|r| {
            (0..3)
                .map(|seat| {
                    let id = 1 + 6 * r + seat * 2;
                    vec![card(id), card(id + 1)]
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut s = json!({"players":[{},{},{}],"turn":1,"active":1,"priority":1,"nextId":1,"objects":[],
        "formats26":{"draft":{"round":1,"rounds":rounds,"piles":[[],[],[]]}}});
    let packs = &mut s["formats26"]["draft"]["rounds"][0];
    packs[0][0] = json!({"id":1,"front":{"name":"Secret"},"agenda":1,
        "conspiracy":{"continuous":[{"selector":{"type":"creature"},"chosen":true,"yours":true,
        "changes":[{"adjust":{"power":3,"toughness":0}}]}]}});
    packs[1][0]["draft"] = json!("faceUp");
    packs[2][0]["draft"] = json!("noteColor");
    s
}

fn pick(actor: u8, choices: &[usize]) -> Value {
    json!({"actor":actor,"action":{"type":"draftPick"},"choices":choices})
}

fn picks() -> Vec<Value> {
    let mut actions = Vec::new();
    for r in 0..3 {
        actions.extend([
            pick(2, if r == 0 { &[0, 4] } else { &[0] }),
            pick(0, &[0]),
            pick(1, &[0]),
            pick(1, &[]),
            pick(0, &[]),
            pick(2, &[]),
        ]);
    }
    actions
}

fn build() -> Value {
    let order = (0..40).collect::<Vec<_>>();
    let mut decks =
        vec![json!({"main":[],"basics":[40,0,0,0,0],"shuffle":order,"mulligans":[]}); 3];
    decks[0] = json!({"main":[6],"basics":[39,0,0,0,0],"shuffle":order,"mulligans":[],
        "command":[{"card":1,"names":["Pick-6"]}]});
    json!({"actor":1,"action":{"type":"construct","decks":decks}})
}

#[test]
fn incomplete_note_and_duplicate_pick_restore_private_decision_boundary() {
    let s = table();
    let note = run(&s, json!([pick(2, &[0])]), "choiceRequired");
    assert_eq!(note["options"], json!([0, 1, 2, 3, 4]));
    assert_eq!(note["actor"], 2);
    assert_eq!(note["events"], json!([]));
    assert_eq!(note["state"]["formats26"]["draft"]["piles"][2], json!([]));
    let early = run(
        &note["state"],
        json!([pick(2, &[0, 4]), pick(2, &[])]),
        "illegal",
    );
    assert_eq!(early["committed"], 1);
    assert_eq!(early["rule"], "905.1a");
    assert_eq!(view(&early["state"], 2)["pack"], Value::Null);
    let denied = run(&early["state"], json!([pass(1)]), "illegal");
    assert_eq!(denied["rule"], "905.2a");
    assert_eq!(denied["state"], early["state"]);
}

#[test]
fn draft_views_expose_only_current_pack_owner_pile_public_picks_and_notes() {
    let first = run(&table(), json!(&picks()[..3]), "applied");
    let v = view(&first["state"], 2);
    assert_eq!(v["pack"][0]["id"], 4);
    assert_eq!(v["piles"][0]["cards"], json!([]));
    assert_eq!(v["piles"][1]["cards"][0]["id"], 3);
    assert_eq!(v["notes"][0]["color"], 4);
    assert!(!v.to_string().contains("Secret"));
    assert!(!v.to_string().contains("Pick-10"));
    assert_eq!(view(&first["state"], 0)["piles"][2]["cards"], json!([]));
    let done = run(&first["state"], json!(&picks()[3..]), "applied");
    let v = view(&done["state"], 0);
    assert_eq!(v["piles"][1]["cards"], json!([]));
    let ids = v["piles"][0]["cards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(ids, [1, 6, 7, 10, 13, 18]);
}

#[test]
fn failed_pool_construction_or_invalid_shuffle_never_consumes_the_draft() {
    let done = run(&table(), json!(picks()), "applied");
    for (path, bad, rule) in [
        ("/0/main", json!([3]), "905.1d"),
        ("/0/main", json!([1]), "315.3"),
        ("/0/main", json!([6, 6]), "905.1d"),
        ("/0/command/0/names", json!([]), "702.106a"),
        ("/2/basics/0", json!(39), "100.2b"),
        ("/2/shuffle/39", json!(1), "103.3"),
    ] {
        let mut cmd = build();
        *cmd["action"]["decks"].pointer_mut(path).unwrap() = bad;
        let rejected = run(&done["state"], json!([cmd]), "illegal");
        assert_eq!(rejected["rule"], rule);
        assert_eq!(rejected["state"], done["state"]);
        assert_eq!(rejected["events"], json!([]));
    }
}

#[test]
fn built_game_preserves_physical_cards_and_reveals_only_the_named_bonus_at_priority() {
    let mut actions = picks();
    actions.push(build());
    let start = run(&table(), json!(actions), "applied");
    let s = &start["state"];
    assert_eq!(s["active"], 1);
    assert_eq!(s["priority"], 1);
    assert_eq!(s["step"], "upkeep");
    assert_eq!(s["objects"][0]["card"], 6);
    for owner in 0..3 {
        assert_eq!(s["players"][owner]["life"], 20);
        assert_eq!(
            s["objects"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|o| o["owner"] == owner && o["zone"] == "hand")
                .count(),
            7
        );
    }
    let owner = view(s, 0);
    assert_eq!(owner["sideboard"].as_array().unwrap().len(), 4);
    assert_eq!(owner["command"][0]["names"], json!(["Pick-6"]));
    let observer = view(s, 1);
    assert_eq!(observer["notes"][0]["color"], 4);
    assert_eq!(
        observer["command"][0],
        json!({"owner":0,"faceDown":true,"inGame":true})
    );
    let mut reveal =
        json!({"actor":1,"action":{"type":"revealAgenda","source":owner["command"][0]["source"]}});
    assert_eq!(run(s, json!([reveal]), "illegal")["rule"], "702.106c");
    reveal["actor"] = json!(0);
    assert_eq!(run(s, json!([reveal]), "illegal")["rule"], "117.1");
    let before = run(
        s,
        json!([{"actor":0,"action":{"type":"move","object":s["objects"][0]["id"],"zone":"battlefield","player":0}},
        pass(1),pass(2)]),
        "applied",
    );
    assert_eq!(before["evaluated"][0]["front"]["power"], 1);
    let after = run(&before["state"], json!([reveal]), "applied");
    assert_eq!(after["evaluated"][0]["front"]["power"], 4);
    assert_eq!(after["state"]["passed"], json!([]));
    assert_eq!(after["state"]["stack"], json!([]));
    assert_eq!(
        view(&after["state"], 1)["command"][0]["names"],
        json!(["Pick-6"])
    );
    let left = run(
        s,
        json!([{"actor":0,"action":{"type":"concede"}}]),
        "applied",
    );
    assert_eq!(view(&left["state"], 1)["command"][0]["name"], "Secret");
}
