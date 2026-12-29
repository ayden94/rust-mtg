use super::layers::{Effect, Permanent, evaluate};
use super::{Keyword, Seat, combat::{Attack, Block, CombatError, Combatant, Hit, StrikeStep,
    check_damage, declare_attackers, declare_blockers}};
use crate::protocol::state::{Int, Nat, ObjectId};
use serde_json::{Value, json};

const PERMANENT: &str = r#"{
    "object":1,"controller":1,"keywords":[],"text":[],"characteristics":{
        "name":"Test","colors":[],"colorIndicator":[],"supertypes":[],"cardTypes":["Artifact"],
        "subtypes":["A"],"abilityRefs":[],"power":2,"toughness":3
    }
}"#;

#[test]
fn layer_dependency_bypasses_earlier_timestamp_when_prerequisite_changes_targets() {
    let base: Permanent = serde_json::from_str(PERMANENT).expect("permanent");
    let effects: Vec<Effect> = serde_json::from_value(json!([
        {"id":1,"timestamp":1,"characteristicDefining":false,"selector":{"hasType":{"cardType":"Creature"}},
         "changes":[{"addType":{"cardType":"Enchantment"}}]},
        {"id":2,"timestamp":2,"characteristicDefining":false,"selector":{"object":{"id":1}},
         "changes":[{"addType":{"cardType":"Creature"}}]}
    ])).expect("effect recipes");

    let evaluated = evaluate(&[base], &effects);

    assert_eq!(evaluated[0].characteristics.card_types, ["Artifact", "Creature", "Enchantment"]);
}

#[test]
fn layer_effect_keeps_targets_after_its_control_change_invalidates_selector() {
    let base: Permanent = serde_json::from_str(PERMANENT).expect("permanent");
    let effects: Vec<Effect> = serde_json::from_value(json!([
        {"id":1,"timestamp":1,"characteristicDefining":false,"selector":{"controlledBy":{"controller":1}},
         "changes":[{"setController":{"controller":2}},{"setStats":{"power":4,"toughness":5}}]}
    ])).expect("effect recipes");

    let evaluated = evaluate(&[base], &effects);

    assert_eq!(serde_json::to_value(&evaluated[0]).expect("evaluated object")["characteristics"]["power"], 4);
}

fn creature(object: u8, controller: u8, power: u8, toughness: u8, keywords: Vec<Keyword>) -> Combatant {
    Combatant {
        object: ObjectId(Nat(object.into())),
        controller: Seat(Nat(controller.into())),
        power: Int(power.into()),
        toughness: Int(toughness.into()),
        tapped: false,
        summoning_sick: false,
        damage: Nat::default(),
        keywords,
    }
}

#[test]
fn trampling_first_striker_requires_lethal_assignment_and_cannot_hit_twice() {
    let attacker = creature(1, 1, 4, 2, vec![Keyword::FirstStrike, Keyword::Trample, Keyword::Deathtouch]);
    let blocker = creature(2, 2, 2, 3, vec![]);
    let active = attacker.controller.clone();
    let defender = blocker.controller.clone();
    let board = [attacker, blocker];
    let attacks: Vec<Attack> = serde_json::from_value(json!([{"attacker":1,"defender":2}])).expect("attacks");
    let (mut engagements, _) = declare_attackers(&board, &active, std::slice::from_ref(&defender), attacks)
        .expect("legal attackers");
    let blocks: Vec<Block> = serde_json::from_value(json!([{"blocker":2,"attacker":1}])).expect("blocks");
    declare_blockers(&board, &defender, &mut engagements, &blocks).expect("legal blockers");
    let to_defender: Vec<Hit> = serde_json::from_value(json!([
        {"source":1,"victim":{"player":{"seat":2}},"amount":4}
    ])).expect("trample proposal");
    let with_lethal: Vec<Hit> = serde_json::from_value(json!([
        {"source":1,"victim":{"player":{"seat":2}},"amount":3},
        {"source":1,"victim":{"creature":{"object":2}},"amount":1}
    ])).expect("deathtouch proposal");

    assert_eq!(check_damage(&board, &engagements, &StrikeStep::First, &to_defender, Some(&active)),
        Err(CombatError::Damage));
    assert_eq!(check_damage(&board, &engagements, &StrikeStep::First, &with_lethal, Some(&active)), Ok(()));
    let second = StrikeStep::Second { first_eligible: vec![board[0].object.clone()] };
    assert_eq!(check_damage(&board, &engagements, &second, &with_lethal, Some(&active)), Err(CombatError::Damage));
    assert_eq!(check_damage(&board, &engagements, &StrikeStep::Single, &with_lethal, Some(&active)), Ok(()));
}

#[test]
fn departing_priority_holder_hands_off_without_counting_a_pass() {
    use super::seating::{AfterPass, Outcome, Priority, Seating};
    let a = Seat(Nat(1u8.into()));
    let b = Seat(Nat(2u8.into()));
    let c = Seat(Nat(3u8.into()));
    let mut seats = Seating::new(vec![a.clone(), b.clone(), c.clone()]).expect("three distinct seats");
    let AfterPass::HandOff(at_b) = Priority::new(a.clone()).pass(&seats, &a, false).expect("pass")
        else { panic!("an incomplete pass cycle must hand off"); };
    assert_eq!(at_b.holder, b);
    assert_eq!(at_b.take_action(&seats, &a), None);
    assert_eq!(at_b.take_action(&seats, &b), Some(Priority::new(b.clone())));

    assert!(seats.leave(&b));
    let at_c = at_b.on_departure(&seats).expect("second living seat");

    assert_eq!(at_c, Priority::new(c.clone()));
    let AfterPass::HandOff(at_a) = at_c.pass(&seats, &c, false).expect("pass")
        else { panic!("the remaining seat has not passed in the new cycle"); };
    assert_eq!(at_a.pass(&seats, &a, false), Some(AfterPass::ResolveTop));
    assert_eq!(seats.apnap(&b), vec![c.clone(), a.clone()]);
    assert!(seats.leave(&a));
    assert_eq!(seats.outcome(), Some(Outcome::Winner { seat: c }));
}

#[test]
fn departing_defender_removes_damage_target_without_skipping_combat_windows() {
    use super::combat::{Combat, CombatAction, CombatCursor, CombatEvent};
    let attacker = creature(1, 1, 4, 2, vec![]);
    let active = attacker.controller.clone();
    let defender = Seat(Nat(2u8.into()));
    let board = [attacker];
    let mut combat = Combat::new(active.clone(), vec![defender.clone(), Seat(Nat(3u8.into()))]);
    let attacks: Vec<Attack> = serde_json::from_value(json!([{"attacker":1,"defender":2}])).expect("attacks");
    let event = combat.advance(&board, CombatAction::Attack { actor: active.clone(), attacks })
        .expect("attack");
    let Some(CombatEvent::TapAttackers { objects }) = event else { panic!("attack must emit taps"); };
    assert_eq!(objects, [board[0].object.clone()]);
    combat.advance(&board, CombatAction::EndPriority).expect("blocker choice opens");
    assert!(matches!(combat.cursor, CombatCursor::Blockers { .. }));

    combat.departure(&defender);

    assert!(matches!(combat.cursor, CombatCursor::AfterBlockers));
    assert_eq!(combat.participants().count(), 1);
    assert_eq!(combat.engagements().len(), 1);
    assert!(matches!(combat.advance(&board, CombatAction::Block { actor: defender, blocks: vec![] }),
        Err(CombatError::WrongStep)));
    combat.advance(&board, CombatAction::EndPriority).expect("damage window opens");
    let obsolete: Vec<Hit> = serde_json::from_value(json!([
        {"source":1,"victim":{"player":{"seat":2}},"amount":4}
    ])).expect("old proposal");
    assert!(matches!(combat.advance(&board, CombatAction::Assign { batch: obsolete }),
        Err(CombatError::Damage)));
    combat.remove(&board[0].object);
    assert_eq!(combat.participants().count(), 0);
    let event = combat.advance(&board, CombatAction::Assign { batch: vec![] }).expect("empty damage");
    assert!(matches!(event, Some(CombatEvent::DealDamage { batch }) if batch.is_empty()));
    combat.advance(&board, CombatAction::EndPriority).expect("end combat");
    assert!(matches!(combat.cursor, CombatCursor::EndCombat));
    combat.clear_participants();
}

#[test]
fn battle_commits_both_lethal_hits_before_collecting_deaths() {
    use super::{battle::{Battle, BattleTrace, Battlefield}, combat::{Combat, CombatAction}};
    let a = Seat(Nat(1u8.into()));
    let b = Seat(Nat(2u8.into()));
    let life = json!([{"seat":1,"life":20},{"seat":2,"life":20}]);
    let mut p: Value = serde_json::from_str(PERMANENT).expect("permanent");
    p["characteristics"]["cardTypes"] = json!(["Creature"]);
    p["characteristics"]["toughness"] = json!(2);
    p["keywords"] = json!(["lifelink"]);
    p["text"] = json!([{"whenSubtypeDies":{"subtype":"A","controlledOnly":false,
        "token":{"subtype":"Token","colors":[],"power":1,"toughness":1,"tapped":false}}}]);
    let mut blocker = p.clone();
    blocker["object"] = json!(2);
    blocker["controller"] = json!(2);
    blocker["keywords"] = json!([]);
    blocker["text"] = json!([]);
    let field: Battlefield = serde_json::from_value(json!({
        "printed":[p,blocker],"status":[],"effects":[],"faceDown":[]
    })).expect("field");
    let mut battle = Battle {
        seats: serde_json::from_value(life).expect("seats"), field, combat: Combat::new(a.clone(), vec![b.clone()]),
        next_object_id: Nat(3u8.into()), waiting: Vec::new(),
    };
    let mut face = battle.field.printed[0].clone();
    face.characteristics.name = "Changed".to_owned();
    assert!(battle.change_facing(face, false).is_empty());
    let effect = serde_json::from_value(json!({
        "id":1,"timestamp":1,"characteristicDefining":false,"selector":{"object":{"id":1}},
        "changes":[{"setStats":{"power":2,"toughness":2}}]
    })).expect("effect");
    assert!(battle.install_effect(effect).expect("new effect").is_empty());
    let attacks = serde_json::from_value(json!([{"attacker":1,"defender":2}])).expect("attacks");
    let blocks = serde_json::from_value(json!([{"blocker":2,"attacker":1}])).expect("blocks");
    let batch = serde_json::from_value(json!([
        {"source":1,"victim":{"creature":{"object":2}},"amount":2},
        {"source":2,"victim":{"creature":{"object":1}},"amount":2}
    ])).expect("batch");
    for action in [
        CombatAction::Attack { actor: a, attacks }, CombatAction::EndPriority,
        CombatAction::Block { actor: b.clone(), blocks }, CombatAction::EndPriority,
    ] {
        battle.advance_combat(action).expect("legal combat prefix");
    }

    battle.advance_combat(CombatAction::Assign { batch }).expect("commit full batch");
    let events = battle.settle_batch(Vec::new());

    assert_eq!(battle.seats[0].life, Int(22u8.into()));
    assert!(matches!(&events[..], [BattleTrace::Died { objects }, BattleTrace::Queued { triggers }]
        if objects == &[ObjectId(Nat(1u8.into())), ObjectId(Nat(2u8.into()))] && triggers.len() == 2));
    assert!(battle.field.printed.is_empty());
    battle.departure(&b);
    assert_eq!(battle.seats.len(), 1);
}
