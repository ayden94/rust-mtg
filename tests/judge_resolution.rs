mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(game: &Value, actions: Value) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":game,"actions":actions});
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let response = ruling::response(&output.stdout);
    assert!(output.status.success(), "{response}");
    response
}

fn state() -> Value {
    json!({"players":[{"life":20},{"life":20}],"turn":2,"active":0,"priority":0,
    "nextId":10,"objects":[
        {"id":1,"card":1,"owner":0,"controller":0,"zone":"battlefield",
         "front":{"types":["creature"],"power":2,"toughness":2}},
        {"id":2,"card":2,"owner":0,"zone":"hand","front":{"types":["sorcery"]}}
    ]})
}

fn resolve(game: &Value, action: Value) -> Value {
    run(
        game,
        json!([
            {"actor":0,"action":action},
            {"actor":0,"action":{"type":"pass"}},
            {"actor":1,"action":{"type":"pass"}}
        ]),
    )
}

#[test]
fn distributing_a_single_spell_hits_two_targets_but_gains_life_once() {
    let mut game = state();
    game["players"] = json!([{"life":1},{"life":1}]);
    game["objects"][1]["front"]["keywords"] = json!(["lifelink"]);
    game["objects"][1]["front"]["spell"] = json!({
        "cost":{},"minTargets":2,"maxTargets":2,"divide":2,"effects":[
            {"type":"distribute","kind":"damage"},
            {"type":"change","kind":"loseLife","subject":"controller","amount":1}
        ]
    });
    game["replacements"] = json!([{"id":3,"kind":"gainLife","rewrite":{"reduce":1}}]);

    let result = resolve(
        &game,
        json!({"type":"cast","card":2,"proposal":{
            "targets":[{"object":1},{"player":1}],"distribution":[1,1]
        }}),
    );

    assert_eq!(
        result["state"]["outcome"]["winners"],
        json!([0]),
        "{result}"
    );
    assert_eq!(result["state"]["players"][0]["life"], 1);
}

#[test]
fn sacrifice_during_resolution_preserves_just_granted_lifelink() {
    let mut game = state();
    game["players"][0]["life"] = json!(2);
    game["objects"][0]["front"]["abilities"] = json!([{"cost":{},"effects":[
        {"type":"modify","subject":"source","change":{"grant":"lifelink"}},
        {"type":"sacrifice","subject":"source"},
        {"type":"change","kind":"damage","subject":"controller","amount":2}
    ]}]);

    let result = resolve(
        &game,
        json!({"type":"activate","source":1,"ability":0,"proposal":{}}),
    );

    assert_eq!(result["status"], "applied", "{result}");
    assert_eq!(result["state"]["players"][0]["life"], 2);
    assert_eq!(result["state"]["outcome"], Value::Null);
}

#[test]
fn shroud_granted_mid_resolution_does_not_invalidate_connive_target() {
    let mut game = state();
    game["objects"][0]["owner"] = json!(1);
    game["objects"][0]["controller"] = json!(1);
    game["objects"][1]["front"]["spell"] = json!({
        "cost":{},"minTargets":1,"maxTargets":1,"targetKind":"creature","effects":[
            {"type":"modify","subject":{"target":0},"change":{"grant":"shroud"}},
            {"type":"perform","instruction":{"kind":"connive","count":1,"subject":{"target":0}}}
        ]
    });

    let result = resolve(
        &game,
        json!({"type":"cast","card":2,"proposal":{"targets":[{"object":1}]}}),
    );

    assert_eq!(
        result["state"]["outcome"]["winners"],
        json!([0]),
        "{result}"
    );
    assert!(result["state"]["players"][1]["lost"].as_bool().unwrap());
}

#[test]
fn preliminary_legend_choice_can_be_replayed_together_with_later_payment_choice() {
    let mut game = state();
    let legend = json!({"types":["artifact"],"name":"Singleton","legendary":true});
    game["objects"][0]["front"] = legend.clone();
    game["objects"].as_array_mut().unwrap().push(json!({
        "id":3,"card":3,"owner":0,"controller":0,"zone":"battlefield","front":legend
    }));
    game["objects"][1]["front"]["spell"] = json!({"cost":{"life":1}});
    game["replacements"] = json!([{"id":5,"kind":"loseLife","optional":true,"rewrite":"prevent"}]);
    let mut command =
        json!({"actor":0,"action":{"type":"cast","card":2,"proposal":{}},"choices":[0]});

    let prompt = run(&game, json!([command]));
    assert_eq!(prompt["status"], "choiceRequired", "{prompt}");
    command["choices"] = json!([0, 1]);
    let resumed = run(&prompt["state"], json!([command]));
    let direct = run(&game, json!([command]));

    assert_eq!(resumed["status"], "applied");
    assert_eq!(resumed["state"], direct["state"]);
    assert_eq!(resumed["events"], direct["events"]);
}
