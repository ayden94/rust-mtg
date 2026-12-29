mod ruling;

use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn request(objects: Value) -> Value {
    json!({
        "version":8,"operation":"view","viewer":0,
        "state":{"players":[{"life":20},{"life":20}],"active":0,"priority":0,
                 "turn":1,"nextId":999999,"objects":objects}
    })
}

fn run(input: &Value, exit: i32) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(exit));
    assert!(output.stderr.is_empty());
    let reply: Value = ruling::response(&output.stdout);
    assert_eq!(reply["version"], 8);
    let text = reply.to_string();
    for secret in ["SECRET", "881234", "991234", "999999"] {
        assert!(!text.contains(secret), "{reply}");
    }
    reply
}

#[test]
fn view_hidden_zones_discloses_counts_and_only_viewers_hand() {
    let mut input = request(json!([
        {"zone":"library","owner":0,"id":881234,"card":991234,"front":{"name":"SECRET"}},
        {"zone":"library","owner":1,"id":2,"card":2,"front":{"name":"SECRET"}},
        {"zone":"hand","owner":1,"id":3,"card":3,"front":{"name":"SECRET"}},
        {"zone":"hand","owner":0,"id":4,"card":4,"front":{"name":"Mine"},"back":{"name":"Other"}},
        {"zone":"exile","owner":0,"id":5,"card":5,"front":{"name":"SECRET"},"status":{"faceDown":true}},
        {"zone":"exile","owner":1,"id":6,"card":6,"front":{"name":"Public"}},
        {"zone":"command","owner":1,"id":7,"card":7,"front":{"name":"Commander"}},
        {"zone":"graveyard","owner":1,"id":8,"card":8,"front":{"name":"Dead"}}
    ]));
    input["state"]["variant"] = json!("teams");
    input["state"]["players"] = json!([{"team":0,"life":20},{"team":0,"life":20},
        {"team":1,"life":20},{"team":1,"life":20}]);

    let reply = run(&input, 0);

    assert_eq!(reply["status"], "applied");
    assert!(reply.get("state").is_none() && reply.get("evaluated").is_none());
    let view = &reply["view"];
    for i in 0..2 {
        assert_eq!(view["players"][i]["handCount"], 1);
        assert_eq!(view["players"][i]["libraryCount"], 1);
        assert_eq!(view["players"][i]["exileCount"], 1);
    }
    let objects = view["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 4);
    assert_eq!(objects[0]["front"]["name"], "Mine");
    assert_eq!(objects[0]["back"]["name"], "Other");
    assert_eq!(objects[1]["front"]["name"], "Public");
    assert_eq!(objects[2]["front"]["name"], "Commander");
    assert_eq!(objects[3]["front"]["name"], "Dead");
}

#[test]
fn view_face_down_permanent_uses_layer_controller_not_owner_for_inspection() {
    let mut input = request(json!([
        {"zone":"battlefield","owner":0,"controller":0,"id":881234,"card":991234,
         "front":{"name":"Underneath"},"back":{"name":"Reverse"},
         "status":{"faceDown":true,"plus":1,"copy":{"name":"SECRET"},"attachedTo":881234}}
    ]));
    input["state"]["layers"] = json!([
        {"id":1,"timestamp":2,"selector":"all","changes":[{"control":1},{"grant":"flying"}]}
    ]);

    let owner = run(&input, 0);
    input["viewer"] = json!(1);
    let controller = run(&input, 0);

    let masked = &owner["view"]["objects"][0];
    assert_eq!(masked["controller"], 1);
    assert_eq!(masked["characteristics"]["power"], 3);
    assert_eq!(masked["characteristics"]["keywords"], json!(["flying"]));
    assert!(!owner.to_string().contains("Underneath"));
    assert!(!owner.to_string().contains("Reverse"));
    let visible = &controller["view"]["objects"][0];
    assert_eq!(visible["front"]["name"], "Underneath");
    assert_eq!(visible["back"]["name"], "Reverse");
    assert_eq!(visible["characteristics"], masked["characteristics"]);
}

#[test]
fn view_stack_filters_private_references_programs_and_last_known_faces() {
    let mut input = request(json!([
        {"zone":"hand","owner":1,"id":881234,"card":991234,"front":{"name":"SECRET"}},
        {"zone":"stack","owner":0,"controller":1,"id":4,"card":9,
         "front":{"name":"Hidden spell"},"status":{"faceDown":true}},
        {"zone":"battlefield","owner":1,"controller":1,"id":5,"card":8,
         "front":{"name":"Shown","abilities":[{"effects":[{"type":"tap","subject":{"object":881234}}]}]}}
    ]));
    input["state"]["players"][0]["commanderDamage"] = json!({"991234":3});
    input["state"]["stack"] = json!([
        {"source":881234,"controller":1,"spell":false,"related":881234,
         "targets":[{"object":881234},{"object":5},{"player":0}],"effects":[],
         "lastKnown":{"name":"SECRET"}},
        {"source":4,"controller":1,"spell":true,"targets":[],
         "effects":[{"type":"unsupported","rule":"SECRET"}]}
    ]);
    input["state"]["waiting"] = json!([input["state"]["stack"][0]]);

    let reply = run(&input, 0);
    input["viewer"] = json!(1);
    input["state"]["objects"][0]["front"]["name"] = json!("Mine");
    let controller = run(&input, 0);

    let view = &reply["view"];
    assert!(!reply.to_string().contains("Hidden spell"));
    assert_eq!(view["objects"][0]["characteristics"]["power"], 2);
    assert_eq!(view["stack"][0]["sourceIndex"], Value::Null);
    assert_eq!(
        view["stack"][0]["targets"],
        json!([null,{"index":1},{"player":0}])
    );
    assert_eq!(view["stack"][1]["sourceIndex"], 0);
    assert_eq!(
        controller["view"]["objects"][1]["front"]["name"],
        "Hidden spell"
    );
}

#[test]
fn view_ended_game_reveals_face_down_permanents_but_not_exile() {
    let mut input = request(json!([
        {"zone":"battlefield","owner":1,"controller":1,"id":1,"card":1,
         "front":{"name":"Revealed"},"status":{"faceDown":true}},
        {"zone":"exile","owner":0,"id":2,"card":2,
         "front":{"name":"SECRET"},"status":{"faceDown":true}}
    ]));
    input["state"]["outcome"] = json!("draw");

    let reply = run(&input, 0);

    assert_eq!(reply["view"]["objects"][0]["front"]["name"], "Revealed");
    assert_eq!(reply["view"]["objects"].as_array().unwrap().len(), 1);
}

#[test]
fn view_bad_seat_or_private_decode_error_never_echoes_input() {
    let mut input = request(json!([
        {"zone":"hand","owner":0,"id":1,"card":1,"front":{"name":"SECRET"}}
    ]));
    input["viewer"] = json!(2);

    let bad_seat = run(&input, 1);
    input["viewer"] = json!(0);
    input["state"]["objects"][0]["front"]["types"] = json!(["SECRET"]);
    let bad_type = run(&input, 1);

    assert_eq!(bad_seat["status"], "invalidState");
    assert_eq!(bad_type["status"], "invalidRequest");
    assert!(bad_seat.get("view").is_none() && bad_type.get("view").is_none());
}
