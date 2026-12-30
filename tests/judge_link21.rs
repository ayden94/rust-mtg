mod ruling;

use serde_json::{json, Value};
use std::process::{Command, Stdio};

fn run(state: &Value, actions: Vec<Value>) -> Value {
    let request = json!({"version":8,"operation":"adjudicate","state":state,"actions":actions});
    cli(request)
}

fn cli(request: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    serde_json::to_writer(child.stdin.take().unwrap(), &request).unwrap();
    let output = child.wait_with_output().unwrap();
    let out = ruling::response(&output.stdout);
    let rejected = matches!(
        out["status"].as_str(),
        Some("illegal" | "invalidRequest" | "invalidState")
    );
    assert_eq!(output.status.success(), !rejected, "{out}");
    out
}

fn board(objects: Vec<Value>) -> Value {
    json!({"players":[{"life":20},{"life":20}],"active":0,"priority":0,
           "turn":2,"nextId":20,"objects":objects})
}

fn permanent(id: u64, seat: u8) -> Value {
    json!({"id":id,"card":id,"owner":seat,"controller":seat,"zone":"battlefield",
           "front":{"types":["creature"],"power":2,"toughness":3}})
}

fn aura(enchant: &str, kind: &str) -> Value {
    json!({"id":1,"card":1,"owner":0,"zone":"hand","front":{
        "types":["enchantment"],"subtypes":["Aura"],"colors":[3],"enchant":enchant,
        "spell":{"cost":{},"minTargets":1,"maxTargets":1,"targetKind":kind}}})
}

fn card(out: &Value, id: u64) -> &Value {
    out["state"]["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["card"] == id)
        .unwrap()
}

fn cmd(actor: u8, action: Value) -> Value {
    json!({"actor":actor,"action":action})
}

fn pass(actor: u8) -> Value {
    cmd(actor, json!({"type":"pass"}))
}

fn cast(target: Value) -> Value {
    cmd(
        0,
        json!({"type":"cast","card":1,"proposal":{"targets":[target]}}),
    )
}

fn apply(effect: Value) -> Value {
    cmd(0, json!({"type":"apply","effects":[effect]}))
}

fn check() -> Value {
    cmd(0, json!({"type":"check"}))
}

fn replace_target(target: Value) -> Value {
    apply(json!({"type":"retarget","instruction":{
        "kind":"chooseNew","subject":{"spell":{"object":20}},"targets":[target]}}))
}

#[test]
fn changed_mutate_target_still_requires_same_owner_and_nonhuman() {
    let spell = json!({"id":1,"card":1,"owner":0,"zone":"hand","front":{
        "types":["creature"],"power":2,"toughness":2,"spell":{"cost":{}},"mutate":{}}});
    let mut announce = cast(json!({"object":2}));
    announce["action"]["proposal"]["mutate"] = json!(true);
    for (owner, human, valid) in [(0, true, false), (1, false, false), (0, false, true)] {
        let mut candidate = permanent(3, 1);
        candidate["owner"] = json!(owner);
        if human {
            candidate["front"]["subtypes"] = json!(["Human"]);
        }
        let game = board(vec![spell.clone(), permanent(2, 0), candidate]);

        let out = run(
            &game,
            vec![announce.clone(), replace_target(json!({"object":3}))],
        );

        assert_eq!(out["committed"], if valid { 2 } else { 1 }, "{out}");
        assert_eq!(
            out["state"]["stack"][0]["targets"][0]["object"],
            if valid { 3 } else { 2 }
        );
    }
}

#[test]
fn changing_aura_hosts_uses_the_same_restriction_as_casting() {
    let player = board(vec![aura("player", "player")]);
    let out = run(
        &player,
        vec![
            cast(json!({"player":0})),
            replace_target(json!({"player":1})),
            pass(0),
            pass(1),
        ],
    );
    assert_eq!(card(&out, 1)["status"]["attachedTo"], json!({"player":1}));
    let grave =
        |id, kind| json!({"id":id,"card":id,"owner":0,"zone":"graveyard","front":{"types":[kind]}});
    for (kind, valid) in [("creature", true), ("land", false)] {
        let game = board(vec![
            aura("graveyardCreature", "graveyardCard"),
            grave(2, "creature"),
            grave(3, kind),
        ]);

        let out = run(
            &game,
            vec![
                cast(json!({"object":2})),
                replace_target(json!({"object":3})),
                pass(0),
                pass(1),
            ],
        );

        if valid {
            assert_eq!(card(&out, 1)["status"]["attachedTo"], 3);
        } else {
            assert_eq!(out["reason"], "illegalNewTarget");
            assert_eq!(out["committed"], 1);
        }
    }
}

#[test]
fn an_ineligible_live_protector_is_replaced_even_mid_attack() {
    let mut ordinary = siege();
    ordinary["id"] = json!(3);
    ordinary["card"] = json!(3);
    ordinary["front"]["subtypes"] = json!([]);
    ordinary["status"]["protector"] = json!(0);
    let mut game = board(vec![permanent(1, 0), siege(), ordinary]);
    game["step"] = json!("declareAttackers");
    let copy = apply(json!({"type":"copy","subject":{"object":2},"from":{"object":3}}));

    let out = run(&game, vec![attack(), copy]);

    assert_eq!(card(&out, 2)["status"]["protector"], 0, "{out}");
    assert_eq!(out["state"]["combat"]["attackingNothing"], json!([1]));
    assert_eq!(out["state"]["combat"]["defenders"]["1"], 1);
    assert_eq!(card(&out, 2)["status"]["defense"], 4);
}

#[test]
fn copying_itself_applies_exceptions_and_retains_the_same_identity() {
    let game = board(vec![permanent(1, 0)]);
    let copy = apply(
        json!({"type":"copy","subject":{"object":1},"from":{"object":1},
        "exceptions":{"power":7,"grant":["flying"]}}),
    );

    let out = run(&game, vec![copy]);

    assert_eq!(out["evaluated"][0]["front"]["power"], 7);
    assert_eq!(out["evaluated"][0]["front"]["keywords"], json!(["flying"]));
    assert_eq!(card(&out, 1)["id"], 1);
}

#[test]
fn player_aura_distinguishes_seat_from_object_and_falls_off_on_exit() {
    let mut game = board(vec![aura("player", "player")]);
    game["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    let cast = cast(json!({"player":1}));

    let out = run(&game, vec![cast, pass(0), pass(1), pass(2)]);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(card(&out, 1)["status"]["attachedTo"], json!({"player":1}));
    let leave = run(&out["state"], vec![cmd(1, json!({"type":"concede"}))]);
    assert_eq!(card(&leave, 1)["zone"], "graveyard");
}

#[test]
fn graveyard_aura_rechecks_zone_on_resolution_and_retires_old_identity() {
    let host = json!({"id":2,"card":2,"zone":"graveyard","owner":1,"front":{"types":["creature"]}});
    let game = board(vec![aura("graveyardCreature", "graveyardCard"), host]);
    let exile = apply(json!({"type":"move","subject":{"object":2},"zone":"exile"}));
    let cast = cast(json!({"object":2}));

    let attached = run(&game, vec![cast.clone(), pass(0), pass(1)]);
    let gone = run(&attached["state"], vec![exile.clone()]);
    let fizzled = run(&game, vec![cast, exile, pass(0), pass(1)]);

    assert_eq!(card(&attached, 1)["status"]["attachedTo"], 2);
    assert_eq!(card(&gone, 1)["zone"], "graveyard");
    assert_eq!(card(&fizzled, 1)["zone"], "graveyard");
    assert_eq!(fizzled["state"]["nextId"], 23);
}

#[test]
fn protection_rejects_player_target_without_spending_or_moving_card() {
    let mut game = board(vec![aura("player", "player")]);
    game["players"][1]["protection"] = json!([{"color":3}]);

    let out = run(&game, vec![cast(json!({"player":1}))]);

    assert_eq!(out["status"], "illegal", "{out}");
    assert_eq!(out["state"]["nextId"], 20);
    assert_eq!(card(&out, 1)["zone"], "hand");
    assert_eq!(out["events"], json!([]));
}

#[test]
fn granting_aura_exception_never_overrides_an_independent_protection() {
    let mut spell = aura("creature", "creature");
    spell["front"]["grantsProtection"] = json!({"quality":{"color":3},"except":"thisAura"});
    let game = board(vec![spell, permanent(2, 0)]);

    let out = run(&game, vec![cast(json!({"object":2})), pass(0), pass(1)]);

    assert_eq!(card(&out, 1)["zone"], "battlefield");
    let mut next = out["state"].clone();
    next["objects"][1]["front"]["protection"] = json!([{"color":3}]);
    let removed = run(&next, vec![check()]);
    assert_eq!(card(&removed, 1)["zone"], "graveyard");
}

#[test]
fn existing_attachment_exception_does_not_admit_a_new_matching_item() {
    let mut spell = aura("creature", "creature");
    spell["front"]["grantsProtection"] = json!({"quality":{"color":3},"except":"alreadyAttached"});
    let mut old = permanent(3, 0);
    old["front"] = json!({"types":["artifact"],"subtypes":["Equipment"],"colors":[3]});
    let mut new = old.clone();
    new["id"] = json!(4);
    new["card"] = json!(4);
    old["status"] = json!({"attachedTo":2});
    let game = board(vec![spell, permanent(2, 0), old, new]);
    let add = apply(json!({"type":"attach","item":{"object":4},"host":{"object":2}}));

    let out = run(
        &game,
        vec![cast(json!({"object":2})), pass(0), pass(1), add],
    );

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(card(&out, 3)["status"]["attachedTo"], 2);
    assert!(card(&out, 4)["status"]["attachedTo"].is_null());
    assert_eq!(card(&out, 1)["zone"], "battlefield");
}

fn siege() -> Value {
    let mut battle = permanent(2, 0);
    battle["front"] = json!({"types":["battle"],"subtypes":["Siege"],"defense":4});
    battle["status"] = json!({"defense":4,"protector":1});
    battle
}

fn attack() -> Value {
    cmd(
        0,
        json!({"type":"attack","attacks":[{"attacker":1,"defender":{"object":2}}]}),
    )
}

#[test]
fn siege_entry_choice_rolls_back_then_departure_repairs_protector() {
    let mut battle = siege();
    battle["zone"] = json!("hand");
    battle["controller"] = Value::Null;
    battle["status"] = json!({});
    let mut game = board(vec![battle]);
    game["players"] = json!([{"life":20},{"life":20},{"life":20}]);
    let mut enter = cmd(
        0,
        json!({"type":"move","object":2,"zone":"battlefield","player":0,"bottom":false}),
    );

    let prompt = run(&game, vec![enter.clone()]);

    assert_eq!(prompt["status"], "choiceRequired", "{prompt}");
    assert_eq!(prompt["options"], json!([1, 2]));
    assert_eq!(card(&prompt, 2)["zone"], "hand");
    assert_eq!(prompt["state"]["nextId"], 20);
    enter["choices"] = json!([1]);
    let entered = run(&game, vec![enter]);
    assert_eq!(card(&entered, 2)["status"]["protector"], 2);
    assert_eq!(card(&entered, 2)["status"]["defense"], 4);
    let left = run(&entered["state"], vec![cmd(2, json!({"type":"concede"}))]);
    assert_eq!(card(&left, 2)["status"]["protector"], 1);
}

#[test]
fn siege_controller_attacks_but_only_protector_blocks_and_damage_hits_battle() {
    let mut game = board(vec![
        permanent(1, 0),
        siege(),
        permanent(3, 1),
        permanent(4, 0),
    ]);
    game["step"] = json!("declareAttackers");
    let block = |id| {
        cmd(
            1,
            json!({"type":"block","blocks":[{"blocker":id,"attacker":1}]}),
        )
    };

    let out = run(&game, vec![attack(), pass(0), pass(1)]);

    assert_eq!(out["state"]["combat"]["defenders"]["1"], 1, "{out}");
    assert_eq!(run(&out["state"], vec![block(4)])["status"], "illegal");
    assert_eq!(run(&out["state"], vec![block(3)])["status"], "applied");
    let empty = cmd(1, json!({"type":"block","blocks":[]}));
    let hit = cmd(
        0,
        json!({"type":"assign","hits":[{"source":1,"victim":{"object":2},"amount":2}]}),
    );
    let dealt = run(&out["state"], vec![empty, pass(0), pass(1), hit]);
    assert_eq!(card(&dealt, 2)["status"]["defense"], 2, "{dealt}");
    assert_eq!(dealt["state"]["players"][1]["life"], 20);
}

#[test]
fn siege_last_counter_stops_without_committing_unmodeled_transformed_cast() {
    let game = board(vec![siege()]);
    let hit = apply(json!({"type":"change","subject":{"object":2},"kind":"damage","amount":4}));

    let out = run(&game, vec![hit]);

    assert_eq!(out["status"], "unsupported", "{out}");
    assert_eq!(out["rule"], "310.12b");
    assert_eq!(card(&out, 2)["status"]["defense"], 4);
    assert_eq!(out["events"], json!([]));
}

#[test]
fn spell_host_is_not_the_permanent_created_on_resolution() {
    let mut enchant = aura("spell", "spell");
    enchant["front"]["keywords"] = json!(["flash"]);
    let mut game = board(vec![
        enchant,
        json!({"id":2,"card":2,"owner":1,"zone":"stack","controller":1,
            "front":{"types":["artifact"]}}),
    ]);
    game["stack"] = json!([{"source":2,"controller":1,"spell":true,"targets":[],"effects":[]}]);

    let out = run(&game, vec![cast(json!({"object":2})), pass(0), pass(1)]);

    assert_eq!(card(&out, 1)["status"]["attachedTo"], 2);
    let view = cli(json!({"version":8,"operation":"view","state":out["state"],"viewer":1}));
    let link = &view["view"]["objects"][0]["permanent"]["attachedTo"];
    assert_eq!(link, &json!({"index":1}));
    let resolved = run(&out["state"], vec![pass(0), pass(1)]);
    assert_eq!(card(&resolved, 1)["zone"], "graveyard");
    assert_eq!(card(&resolved, 2)["zone"], "battlefield");
}

#[test]
fn nonspell_player_choice_and_direct_move_preserve_only_legal_links() {
    let mut enchant = aura("player", "player");
    enchant["front"]["abilities"] = json!([{"cost":{},"effects":[
        {"type":"change","subject":"enchanted","kind":"loseLife","amount":3}]}]);
    let game = board(vec![enchant, permanent(2, 0)]);
    let mut enter = cmd(
        0,
        json!({"type":"move","object":1,"zone":"battlefield","player":0}),
    );
    let link = |host| apply(json!({"type":"attach","item":{"object":20},"host":host}));
    let activate = cmd(
        0,
        json!({"type":"activate","source":20,"ability":0,"proposal":{}}),
    );

    let prompt = run(&game, vec![enter.clone()]);

    assert_eq!(prompt["options"], json!([{"player":0},{"player":1}]));
    enter["choices"] = json!([0]);
    let out = run(
        &game,
        vec![
            enter,
            link(json!({"player":1})),
            link(json!({"object":2})),
            activate,
            pass(0),
            pass(1),
        ],
    );
    assert_eq!(card(&out, 1)["status"]["attachedTo"], json!({"player":1}));
    assert_eq!(out["state"]["players"][1]["life"], 17);
    assert_eq!(out["state"]["players"][0]["life"], 20);
}

#[test]
fn player_protection_prevents_damage_and_buries_a_matching_aura() {
    let mut source = permanent(2, 0);
    source["front"]["colors"] = json!([3]);
    source["front"]["abilities"] = json!([{"cost":{},"effects":[
        {"type":"change","subject":{"player":1},"kind":"damage","amount":3}]}]);
    let mut enchant = aura("player", "player");
    enchant["zone"] = json!("battlefield");
    enchant["controller"] = json!(0);
    enchant["status"] = json!({"attachedTo":{"player":1}});
    let mut game = board(vec![enchant, source]);
    game["players"][1]["protection"] = json!([{"color":3}]);
    let activate = cmd(
        0,
        json!({"type":"activate","source":2,"ability":0,"proposal":{}}),
    );

    let out = run(&game, vec![activate, pass(0), pass(1)]);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(out["state"]["players"][1]["life"], 20);
    assert_eq!(card(&out, 1)["zone"], "graveyard");
}

#[test]
fn all_auras_exception_retains_old_links_but_does_not_allow_targeting() {
    let mut grant = aura("creature", "creature");
    grant["front"]["grantsProtection"] = json!({"quality":{"color":3},"except":"allAuras"});
    let mut old = aura("creature", "creature");
    old["id"] = json!(3);
    old["card"] = json!(3);
    old["zone"] = json!("battlefield");
    old["controller"] = json!(0);
    old["status"] = json!({"attachedTo":2});
    let game = board(vec![grant, permanent(2, 1), old]);

    let out = run(&game, vec![cast(json!({"object":2})), pass(0), pass(1)]);

    assert_eq!(card(&out, 1)["zone"], "battlefield");
    assert_eq!(card(&out, 3)["zone"], "battlefield");
    let mut next = out["state"].clone();
    let mut new = aura("creature", "creature");
    new["id"] = json!(4);
    new["card"] = json!(4);
    next["objects"].as_array_mut().unwrap().push(new);
    let mut attempt = cast(json!({"object":2}));
    attempt["action"]["card"] = json!(4);
    assert_eq!(run(&next, vec![attempt])["status"], "illegal");
}

#[test]
fn zero_defense_waits_for_siege_trigger_but_not_an_activation_or_non_siege() {
    let mut battle = siege();
    battle["status"]["defense"] = json!(0);
    let mut game = board(vec![battle]);
    game["stack"] = json!([{"source":2,"controller":0,"spell":false,"battleTrigger":true,
        "targets":[],"effects":[]}]);

    let kept = run(&game, vec![check()]);

    assert_eq!(card(&kept, 2)["zone"], "battlefield");
    let finished = run(&kept["state"], vec![pass(0), pass(1)]);
    assert_eq!(card(&finished, 2)["zone"], "graveyard");
    let mut ordinary = game.clone();
    ordinary["objects"][0]["front"]["subtypes"] = json!([]);
    assert_eq!(card(&run(&ordinary, vec![check()]), 2)["zone"], "graveyard");
    game["stack"][0]["battleTrigger"] = json!(false);
    assert_eq!(card(&run(&game, vec![check()]), 2)["zone"], "graveyard");
}

#[test]
fn protector_cannot_attack_and_control_change_removes_battle_from_combat() {
    let mut game = board(vec![permanent(1, 0), siege()]);
    game["step"] = json!("declareAttackers");
    let mut forbidden = game.clone();
    forbidden["objects"][1]["controller"] = json!(1);
    forbidden["objects"][1]["status"]["protector"] = json!(0);
    let control = apply(json!({"type":"modify","subject":{"object":2},"change":{"control":1}}));

    let denied = run(&forbidden, vec![attack()]);
    let changed = run(&game, vec![attack(), control, pass(0), pass(1)]);

    assert_eq!(denied["status"], "illegal");
    assert_eq!(card(&denied, 1)["status"]["tapped"], false);
    assert_eq!(changed["state"]["combat"]["attackingNothing"], json!([1]));
    assert_eq!(card(&changed, 2)["status"]["protector"], 0);
    let empty = cmd(1, json!({"type":"block","blocks":[]}));
    let no_damage = cmd(0, json!({"type":"assign","hits":[]}));
    let out = run(&changed["state"], vec![empty, pass(0), pass(1), no_damage]);
    assert_eq!(out["status"], "applied", "{out}");
}

#[test]
fn departed_protector_is_replaced_only_after_the_attack_ends() {
    let mut game = board(vec![permanent(1, 0), siege()]);
    game["step"] = json!("declareAttackers");
    game["players"] = json!([{"life":20},{"life":20},{"life":20}]);

    let left = run(&game, vec![attack(), cmd(1, json!({"type":"concede"}))]);

    assert_eq!(left["status"], "applied", "{left}");
    assert!(card(&left, 2)["status"]["protector"].is_null());
    let kill = apply(json!({"type":"destroy","subject":{"object":1}}));
    let ended = run(&left["state"], vec![kill]);
    assert_eq!(card(&ended, 2)["status"]["protector"], 2);
}

#[test]
fn defending_player_trigger_refers_to_protector_not_battle_controller() {
    let mut attacker = permanent(1, 0);
    attacker["front"]["triggers"] = json!([{"event":"attacks","itself":true,
        "effects":[{"type":"change","subject":"defendingPlayer","kind":"loseLife","amount":2}]}]);
    let mut game = board(vec![attacker, siege()]);
    game["step"] = json!("declareAttackers");

    let out = run(&game, vec![attack(), pass(0), pass(1)]);

    assert_eq!(out["state"]["players"][1]["life"], 18);
    assert_eq!(out["state"]["players"][0]["life"], 20);
}

#[test]
fn battle_type_detaches_equipment_and_reassigns_an_illegal_protector() {
    let mut gear = permanent(2, 0);
    gear["front"] = json!({"types":["artifact","battle"],"subtypes":["Equipment"]});
    gear["status"] = json!({"defense":2,"attachedTo":1,"protector":1});
    let game = board(vec![permanent(1, 0), gear]);

    let out = run(&game, vec![check()]);

    assert_eq!(out["status"], "applied", "{out}");
    assert_eq!(card(&out, 2)["status"]["protector"], 0);
    assert!(card(&out, 2)["status"]["attachedTo"].is_null());
}
