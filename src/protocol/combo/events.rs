use super::{trace, triggers, Error};
use super::model::{Continuation, Context, Cursor, DamageMark, Destination, Effect, Event, Input,
    Kind, MoveCause, ObjectRef, Recipient, Replacement, RuleRef, Scenario, Task, Victim};
use super::super::{
    play::model::Effect as LifeEffect,
    state::{CardId, Characteristics, Counter, GameObject, Nat, ObjectId, PhysicalCard, Player, Zone},
    zones::{self, Action, Placement},
};
use num_bigint::BigInt;
use serde_json::{json, Value};

pub(super) fn propose(effect: &Effect, ctx: &Context, tapped_for_mana: bool) -> Event {
    match effect {
        Effect::AddMana { player, mana, amount } => Event::Mana {
            player: ctx.player(*player), kind: *mana, amount: amount.clone(),
            source: tapped_for_mana.then(|| ctx.source.clone()),
        },
        Effect::Tap { object } | Effect::Untap { object } => {
            let tap = matches!(effect, Effect::Tap { .. });
            ctx.object(*object).map_or(Event::None, |id| Event::Tapped { object: id.clone(), tap })
        }
        Effect::PutCounters { object, kind, amount } | Effect::RemoveCounters { object, kind, amount } => {
            let remove = matches!(effect, Effect::RemoveCounters { .. });
            ctx.object(*object).map_or(Event::None, |id| Event::Counters {
                object: id.clone(), kind: *kind, amount: amount.clone(), remove,
            })
        }
        Effect::Move { object, destination } => {
            let id = match (object, &ctx.death) {
                (ObjectRef::Source, Some(death)) => Some(&death.graveyard_object),
                _ => ctx.object(*object),
            };
            id.map_or(Event::None, |id| Event::Move {
                object: id.clone(), destination: *destination, controller: ctx.controller, cause: MoveCause::Effect,
            })
        }
        Effect::Sacrifice { object } | Effect::Destroy { object } => {
            let cause = if matches!(effect, Effect::Sacrifice { .. }) { MoveCause::Sacrifice } else { MoveCause::Destroy };
            ctx.object(*object).map_or(Event::None, |id| Event::Move {
                object: id.clone(), destination: Destination::OwnerGraveyard, controller: ctx.controller, cause,
            })
        }
        Effect::Life { player, effect } => Event::Life { player: ctx.player(*player), effect: effect.clone() },
        Effect::CreateToken { definition } => Event::Token { controller: ctx.controller, definition: definition.clone() },
        Effect::Damage { recipient, amount } => damage(ctx, *recipient, amount),
        Effect::RepeatDamage { recipient } => damage(ctx, *recipient, &ctx.event_amount),
    }
}

fn damage(ctx: &Context, recipient: Recipient, amount: &Nat) -> Event {
    let victim = match recipient {
        Recipient::Player { r#ref } => Victim::Player { id: ctx.player(r#ref) },
        Recipient::Permanent { r#ref } => {
            let Some(id) = ctx.object(r#ref) else { return Event::None };
            Victim::Permanent { id: id.clone() }
        }
    };
    Event::Damage { source: ctx.source.clone(), victim, amount: amount.clone() }
}

pub(super) fn applicable(state: &Scenario, event: &Event, used: &[RuleRef]) -> Vec<(RuleRef, Event)> {
    let mut choices = Vec::new();
    for object in &state.game.objects {
        if object.zone != Zone::Battlefield { continue; }
        let (Some(controller), Some(profile)) = (object.controller, state.profile(&object.card.definition_id))
            else { continue };
        for (index, rule) in profile.replacements.iter().enumerate() {
            let reference = RuleRef { source: object.id.clone(), index: Nat(index.into()) };
            if used.contains(&reference) { continue; }
            let next = match (rule, event) {
                (Replacement::IncreaseTappedMana { extra_copies },
                    Event::Mana { player, kind, amount, source: Some(source) })
                    if controller == *player && amount.0.bits() != 0 => Event::Mana {
                        player: *player, kind: *kind, amount: Nat(&amount.0 * (&extra_copies.0 + 1u8)),
                        source: Some(source.clone()),
                    },
                (Replacement::FewerCreatureCounters { kind, amount: reduction },
                    Event::Counters { object, kind: added, amount, remove: false })
                    if kind == added && amount.0.bits() != 0 && state.permanent(object).is_some_and(|(o, p)|
                        o.controller == Some(controller) && p.kinds.contains(&Kind::Creature)) =>
                    Event::Counters {
                        object: object.clone(), kind: *kind, remove: false,
                        amount: if amount >= reduction { Nat(&amount.0 - &reduction.0) } else { Nat::default() },
                    },
                (Replacement::RedirectControllerDamageToEnchanted,
                    Event::Damage { source, victim: Victim::Player { id }, amount })
                    if *id == controller && amount.0.bits() != 0 => {
                    let Some(enchanted) = profile.enchanted.as_ref().filter(|id| state.creature(id))
                        else { continue };
                    Event::Damage { source: source.clone(), victim: Victim::Permanent { id: enchanted.clone() },
                        amount: amount.clone() }
                }
                (Replacement::PreventDamageToController,
                    Event::Damage { victim: Victim::Player { id }, amount, .. })
                    if *id == controller && amount.0.bits() != 0 => Event::None,
                _ => continue,
            };
            choices.push((reference, next));
        }
    }
    choices
}

pub(super) fn affected(state: &Scenario, event: &Event) -> Option<Player> {
    match event {
        Event::Mana { player, .. } | Event::Life { player, .. } | Event::Token { controller: player, .. }
        | Event::Damage { victim: Victim::Player { id: player }, .. } => Some(*player),
        Event::Tapped { object, .. } | Event::Move { object, .. } | Event::Counters { object, .. }
        | Event::Damage { victim: Victim::Permanent { id: object }, .. } =>
            state.game.objects.iter().find(|o| o.id == *object)
                .map(|o| o.controller.unwrap_or(o.card.owner)),
        Event::None => None,
    }
}

pub(super) fn replace(
    mut next: Continuation, mut applied: Vec<RuleRef>, event: Event,
    choice: (RuleRef, Event), events: &mut Vec<Value>,
) -> Cursor {
    let (rule, changed) = choice;
    trace(events, "replaced", json!({"rule":rule,"before":event,"after":changed}),
        &["614.5","614.6","615.1","616.1"]);
    applied.insert(0, rule);
    next.tasks.insert(0, Task::Propose { event: changed, applied });
    Cursor::Automatic { next }
}

pub(super) struct Committed {
    pub(super) event: Event,
    pub(super) movement: Value,
}

fn life(state: &mut Scenario, player: Player, effect: &LifeEffect) {
    let value = match player {
        Player::P1 => &mut state.game.life.player_one_life.0,
        Player::P2 => &mut state.game.life.player_two_life.0,
    };
    match effect {
        LifeEffect::GainLife { amount } => *value += BigInt::from(amount.0.clone()),
        LifeEffect::LoseLife { amount } => *value -= BigInt::from(amount.0.clone()),
    }
}

pub(super) fn commit(
    state: &mut Scenario, event: Event, events: &mut Vec<Value>,
) -> Result<Committed, Error> {
    let (event, movement, rules) = match &event {
        Event::Mana { player, kind, amount, .. } => {
            let pool = match player { Player::P1 => &mut state.mana.p1, Player::P2 => &mut state.mana.p2 };
            pool.add(*kind, amount);
            (event, Value::Null, &["106.4","605.3b"][..])
        }
        Event::Tapped { object, tap } => {
            if state.permanent(object).is_none() || state.tapped.contains(object) == *tap {
                return commit(state, Event::None, events);
            }
            if *tap { state.tapped.insert(0, object.clone()); }
            else { state.tapped.retain(|id| id != object); }
            (event, Value::Null, &["701.26"][..])
        }
        Event::Counters { object, kind, amount, remove } => {
            let Some(object) = state.game.objects.iter_mut().find(|o| o.id == *object && o.zone == Zone::Battlefield)
                else { return commit(state, Event::None, events); };
            let before = kind.count(object);
            let changed = if *remove { before.clone().min(amount.clone()) } else { amount.clone() };
            if changed.0.bits() == 0 { return commit(state, Event::None, events); }
            let after = if *remove { before.0 - &changed.0 } else { before.0 + &changed.0 };
            object.counters.retain(|counter| counter.kind != kind.label());
            if after.bits() != 0 {
                object.counters.insert(0, Counter { kind: kind.label().into(), amount: Nat(after) });
            }
            let actual = Event::Counters { object: object.id.clone(), kind: *kind, amount: changed, remove: *remove };
            (actual, Value::Null, &["122"][..])
        }
        Event::Move { object, destination, controller, cause } => {
            let Some(o) = state.game.objects.iter().find(|o| o.id == *object)
                else { return commit(state, Event::None, events); };
            let profile = state.profile(&o.card.definition_id).ok_or(Error::InvalidTransition)?;
            let zone = match destination {
                Destination::Battlefield => Zone::Battlefield,
                Destination::OwnerGraveyard => Zone::Graveyard { player: o.card.owner },
                Destination::OwnerHand => Zone::Hand { player: o.card.owner },
                Destination::Exile => Zone::Exile,
            };
            if zone == Zone::Battlefield && profile.enchanted.is_some() && o.zone != Zone::Battlefield {
                return Err(Error::InvalidTransition);
            }
            if o.zone == zone || profile.token && o.zone != Zone::Battlefield
                || *cause == MoveCause::Sacrifice && (o.zone != Zone::Battlefield || o.controller != Some(*controller))
                || *cause == MoveCause::Destroy && (o.zone != Zone::Battlefield || profile.indestructible)
            { return commit(state, Event::None, events); }
            let sick = zone == Zone::Battlefield && profile.kinds.contains(&Kind::Creature);
            let controller = (zone == Zone::Battlefield).then_some(*controller);
            let id = object.clone();
            let mut movement = zones::apply(&mut state.game, Action::Move {
                source: id.clone(), destination: zone, placement: Placement::Top, controller,
            }).map_err(|error| Error::Primitive { error })?;
            movement.as_object_mut().ok_or(Error::InvalidTransition)?.remove("type");
            state.tapped.retain(|other| *other != id);
            state.summoning_sick.retain(|other| *other != id);
            state.damage.retain(|mark| mark.object != id);
            if sick {
                state.summoning_sick.insert(0, serde_json::from_value(movement["newId"].clone())
                    .map_err(|_| Error::InvalidTransition)?);
            }
            let rule: &[&str] = match cause {
                MoveCause::Sacrifice => &["400.7","701.21"],
                MoveCause::Destroy => &["400.7","701.8"],
                MoveCause::StateBased => &["400.7","704.5"],
                MoveCause::Effect => &["400.7"],
            };
            (event, movement, rule)
        }
        Event::Life { player, effect } => {
            life(state, *player, effect);
            (event, Value::Null, &["119"][..])
        }
        Event::Damage { victim, amount, .. } => {
            if amount.0.bits() == 0 { return commit(state, Event::None, events); }
            match victim {
                Victim::Player { id } => life(state, *id, &LifeEffect::LoseLife { amount: amount.clone() }),
                Victim::Permanent { id } if state.creature(id) => {
                    let total = Nat(state.marked(id).0 + &amount.0);
                    state.damage.retain(|mark| mark.object != *id);
                    state.damage.insert(0, DamageMark { object: id.clone(), amount: total });
                }
                Victim::Permanent { .. } => return commit(state, Event::None, events),
            }
            (event, Value::Null, &["120.3","120.4"][..])
        }
        Event::Token { controller, definition } => {
            let profile = state.profile(definition).filter(|p| p.token).ok_or(Error::InvalidTransition)?;
            let characteristics = Characteristics::permanent(definition.clone(),
                profile.kinds.iter().map(|kind| kind.label().to_owned()).collect(), profile.base_toughness.clone());
            let fresh = ObjectId(state.game.next_object_id.clone());
            if profile.kinds.contains(&Kind::Creature) {
                state.summoning_sick.insert(0, fresh.clone());
            }
            state.game.objects.insert(0, GameObject {
                id: fresh, controller: Some(*controller), zone: Zone::Battlefield, counters: Vec::new(),
                card: PhysicalCard { id: CardId(state.next_card_id.clone()), definition_id: definition.clone(),
                    owner: *controller, characteristics },
            });
            state.game.next_object_id.0 += 1u8;
            state.next_card_id.0 += 1u8;
            (event, Value::Null, &["111","701.7"][..])
        }
        Event::None => (event, Value::Null, &["614.6"][..]),
    };
    trace(events, "committed", json!({"event":event,"movement":movement}), rules);
    Ok(Committed { event, movement })
}

pub(super) fn process(
    state: &mut Scenario, mut next: Continuation, event: Event, applied: Vec<RuleRef>,
    events: &mut Vec<Value>,
) -> Result<(), Error> {
    if applied.is_empty() { trace(events, "proposed", json!({"event":event}), &["614.1","615.1"]); }
    let mut choices = applicable(state, &event, &applied);
    state.cursor = match choices.len() {
        0 => {
            let before = triggers::potential_sources(state);
            let committed = commit(state, event, events)?;
            triggers::register(state, &before, &committed, events)?;
            Cursor::Automatic { next }
        }
        1 => replace(next, applied, event, choices.remove(0), events),
        _ => {
            let actor = affected(state, &event).ok_or(Error::InvalidTransition)?;
            let input = Input::Replacement { actor, options: choices.into_iter().map(|(rule, _)| rule).collect() };
            trace(events, "choice", json!({"input":input}), &["616.1"]);
            next.tasks.insert(0, Task::Propose { event, applied });
            Cursor::Choose { input, next }
        }
    };
    Ok(())
}
