mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn game() -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,"turn":2,
    "nextId":100,"objects":[
        {"id":1,"card":11,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":2,"toughness":2}},
        {"id":2,"card":12,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":3,"toughness":3}},
        {"id":3,"card":13,"owner":1,"controller":1,"zone":"battlefield",
         "front":{"types":["creature"],"power":1,"toughness":1}},
        {"id":4,"card":14,"owner":1,"zone":"library","front":{"types":["instant"]},
         "back":{"types":["land"]}},
        {"id":5,"card":15,"owner":0,"zone":"library","front":{"types":["land"]}},
        {"id":6,"card":16,"owner":1,"zone":"hand","front":{"types":["land"]}},
        {"id":7,"card":17,"owner":0,"zone":"hand","front":{"types":["instant"]}}
    ]})
}

fn perform(instruction: Value, choices: &[usize]) -> Value {
    json!({"actor":0,"choices":choices,"action":{"type":"apply",
        "effects":[{"type":"perform","instruction":instruction}]}})
}

fn run(state: Value, actions: Vec<Value>, status: &str) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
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
    let result = child.wait_with_output().unwrap();
    let out: Value = ruling::response(&result.stdout);
    assert_eq!(out["status"], status, "{out}");
    let failure = matches!(status, "invalidState" | "illegal");
    assert_eq!(result.status.code(), Some(i32::from(failure)));
    out
}

fn object(out: &Value, id: u64) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap()
}

#[test]
fn proliferate_selects_entire_counter_sets_and_replays_before_replacements() {
    let mut state = game();
    state["objects"][0]["status"] = json!({"plus":2,"loyalty":3,"defense":4});
    state["objects"][1]["status"] = json!({"minus":1});
    state["players"][1]["poison"] = json!(2);
    state["replacements"] = json!([{"id":21,"source":null,"kind":"plus",
        "target":{"object":1},"rewrite":{"multiply":2}}]);
    let action = |choices: &[usize]| {
        perform(
            json!({"kind":"proliferate","subject":"controller"}),
            choices,
        )
    };

    let pending = run(state.clone(), vec![action(&[1, 0])], "choiceRequired");
    let out = run(state, vec![action(&[1, 0, 1])], "applied");

    assert_eq!(pending["options"], json!([null,{"player":1}]));
    assert_eq!(pending["events"], json!([]));
    assert_eq!(object(&pending, 1)["status"]["plus"], 2);
    let status = &object(&out, 1)["status"];
    assert_eq!(status["plus"], 4);
    assert_eq!(status["loyalty"], 4);
    assert_eq!(status["defense"], 5);
    assert_eq!(object(&out, 2)["status"]["minus"], 1);
    assert_eq!(out["state"]["players"][1]["poison"], 3);
}

#[test]
fn proliferate_invalid_selection_and_overflow_never_commit_changes() {
    let mut state = game();
    state["objects"][0]["status"] = json!({"defense":u64::MAX});
    let instruction = json!({"kind":"proliferate","subject":"controller"});

    for (choice, status) in [(0, "applied"), (1, "suspended"), (2, "illegal")] {
        let out = run(
            state.clone(),
            vec![perform(instruction.clone(), &[choice])],
            status,
        );

        assert_eq!(object(&out, 1)["status"]["defense"], u64::MAX);
        assert_eq!(out["committed"], usize::from(choice == 0));
    }
}

#[test]
fn populate_copies_layer_one_but_not_counters_taps_or_temporary_stats() {
    let mut state = game();
    state["objects"][0]["token"] = json!(true);
    state["objects"][0]["status"] = json!({"plus":5,"tapped":true,"timestamp":2,
        "copy":{"name":"Bird","types":["creature"],"power":1,"toughness":1}});
    state["layers"] = json!([{"id":20,"timestamp":3,"source":null,"selector":{"object":1},
        "changes":[{"adjust":{"power":4,"toughness":4}}]}]);
    let action = perform(json!({"kind":"populate","subject":"controller"}), &[]);

    let out = run(state, vec![action], "applied");

    let copy = object(&out, 100);
    assert_eq!(copy["front"]["name"], "Bird");
    assert_eq!(copy["front"]["power"], 1);
    assert_eq!(copy["status"]["plus"], 0);
    assert_eq!(copy["status"]["tapped"], false);
    assert_eq!(copy["token"], true);
}

#[test]
fn bolster_uses_evaluated_ties_and_adapt_checks_existing_plus_counters() {
    let mut state = game();
    state["objects"][0]["status"] = json!({"plus":1});
    let bolster = json!({"kind":"bolster","subject":"controller","count":2});
    let adapt = json!({"kind":"adapt","subject":{"object":2},"count":4});

    let pending = run(
        state.clone(),
        vec![perform(bolster.clone(), &[])],
        "choiceRequired",
    );
    let out = run(
        state,
        vec![perform(bolster, &[1]), perform(adapt, &[])],
        "applied",
    );

    assert_eq!(pending["options"], json!([1, 2]));
    assert_eq!(object(&out, 2)["status"]["plus"], 2);
}

#[test]
fn blight_and_adapt_leave_opposing_pairs_to_state_based_actions() {
    let blight = perform(
        json!({"kind":"blight","subject":"controller","count":1}),
        &[1],
    );
    let adapt = perform(
        json!({"kind":"adapt","subject":{"object":2},"count":3}),
        &[],
    );

    let out = run(game(), vec![blight, adapt], "applied");

    assert_eq!(object(&out, 2)["status"]["plus"], 2);
    assert_eq!(object(&out, 2)["status"]["minus"], 0);
}

#[test]
fn support_resolves_only_remaining_legal_creature_targets() {
    let mut state = game();
    state["stack"] = json!([{"source":1,"controller":0,"spell":false,
        "targetKind":"creature","targets":[{"object":2},{"object":90}],
        "effects":[{"type":"perform","instruction":{"kind":"support","count":2}}]}]);
    let passes = vec![
        json!({"actor":0,"action":{"type":"pass"}}),
        json!({"actor":1,"action":{"type":"pass"}}),
    ];

    let out = run(state, passes, "applied");

    assert_eq!(object(&out, 2)["status"]["plus"], 1);
    assert_eq!(out["state"]["stack"], json!([]));
}

#[test]
fn amass_grows_one_army_and_gained_types_are_not_copiable() {
    let mut state = game();
    state["layers"] = json!([{"id":20,"timestamp":1,"source":null,"selector":"all",
        "changes":[{"adjust":{"power":0,"toughness":1}}]}]);
    let amass = |s| {
        perform(
            json!({"kind":"amass","subject":"controller","subtype":s,"count":2}),
            &[],
        )
    };
    let populate = perform(json!({"kind":"populate","subject":"controller"}), &[]);

    let out = run(
        state,
        vec![amass("Zombie"), amass("Orc"), populate],
        "applied",
    );

    assert_eq!(object(&out, 100)["status"]["plus"], 4);
    assert_eq!(
        object(&out, 102)["front"]["subtypes"],
        json!(["Zombie", "Army"])
    );
    assert_eq!(
        out["evaluated"][1]["front"]["subtypes"],
        json!(["Zombie", "Army", "Orc"])
    );
}

#[test]
fn explore_uses_controller_library_and_handles_land_nonland_and_empty() {
    let explore = |id| perform(json!({"kind":"explore","subject":{"object":id}}), &[]);
    let nonland = perform(json!({"kind":"explore","subject":{"object":3}}), &[1]);

    let out = run(game(), vec![explore(1), nonland, explore(1)], "applied");

    assert_eq!(object(&out, 100)["zone"], "hand");
    assert_eq!(object(&out, 100)["card"], 15);
    assert_eq!(object(&out, 101)["zone"], "graveyard");
    assert_eq!(object(&out, 101)["card"], 14);
    assert_eq!(object(&out, 1)["status"]["plus"], 1);
    assert_eq!(object(&out, 3)["status"]["plus"], 1);
    assert_eq!(out["state"]["players"][0]["draws"], 0);
}

#[test]
fn connive_replays_post_draw_hand_and_tracks_discarded_nonland() {
    let action = |choices: &[usize]| {
        perform(
            json!({"kind":"connive","subject":{"object":3},"count":1}),
            choices,
        )
    };

    let pending = run(game(), vec![action(&[])], "choiceRequired");
    let out = run(game(), vec![action(&[0])], "applied");
    let land = run(game(), vec![action(&[1])], "applied");

    assert_eq!(pending["actor"], 1);
    assert_eq!(pending["options"], json!([100, 6]));
    assert_eq!(pending["state"]["nextId"], 100);
    assert_eq!(pending["events"], json!([]));
    assert_eq!(object(&out, 101)["card"], 14);
    assert_eq!(object(&out, 101)["zone"], "graveyard");
    assert_eq!(object(&out, 3)["status"]["plus"], 1);
    assert_eq!(object(&land, 3)["status"]["plus"], 0);
    assert_eq!(object(&land, 100)["zone"], "hand");
}

#[test]
fn connive_n_discards_in_chosen_order_despite_prevented_draws() {
    let mut state = game();
    state["players"][1]["cantDraw"] = json!(true);
    state["objects"][3]["zone"] = json!("hand");
    let action = perform(
        json!({"kind":"connive","subject":{"object":3},"count":2}),
        &[1],
    );

    let out = run(state, vec![action], "applied");

    assert_eq!(out["state"]["objects"][0]["card"], 16);
    assert_eq!(out["state"]["objects"][1]["card"], 14);
    assert_eq!(object(&out, 3)["status"]["plus"], 1);
}

#[test]
fn investigate_reuses_activatable_clue_creation() {
    let action = perform(json!({"kind":"investigate","subject":{"player":1}}), &[]);

    let out = run(game(), vec![action], "applied");

    let clue = object(&out, 100);
    assert_eq!(clue["controller"], 1);
    assert_eq!(clue["front"]["subtypes"], json!(["Clue"]));
    assert_eq!(clue["front"]["abilities"][0]["cost"]["sacrifice"], true);
}
