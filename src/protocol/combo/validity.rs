use super::{events, sba, triggers, Error, ObjectId, Pools};
use super::model::{Condition, Continuation, CounterKind, Cursor, Effect, Event, Frame, Input, Kind, ObjectRef,
    Origin, Profile, Recipient, Replacement, Scenario, TargetRule, Task, TriggerPattern, Victim};
use super::super::{state::Zone, zones};
use std::collections::HashSet;

fn unique<T: Eq + std::hash::Hash>(items: impl Iterator<Item = T>) -> bool {
    let mut seen = HashSet::new();
    items.into_iter().all(|item| seen.insert(item))
}

fn valid_program(state: &Scenario, program: &[super::model::Instruction], has_target: bool, damage_trigger: bool) -> bool {
    !program.is_empty() && program.iter().all(|instruction| {
        let target_effect = matches!(instruction.effect,
            Effect::Tap { object: ObjectRef::Target } | Effect::Untap { object: ObjectRef::Target }
            | Effect::Move { object: ObjectRef::Target, .. } | Effect::Sacrifice { object: ObjectRef::Target }
            | Effect::Destroy { object: ObjectRef::Target } | Effect::PutCounters { object: ObjectRef::Target, .. }
            | Effect::RemoveCounters { object: ObjectRef::Target, .. }
            | Effect::Damage { recipient: Recipient::Permanent { r#ref: ObjectRef::Target }, .. }
            | Effect::RepeatDamage { recipient: Recipient::Permanent { r#ref: ObjectRef::Target } });
        let target_condition = matches!(instruction.condition,
            Condition::OnBattlefield { object: ObjectRef::Target } | Condition::IsTapped { object: ObjectRef::Target }
            | Condition::HasCounters { object: ObjectRef::Target, .. });
        (has_target || (!target_effect && !target_condition)) && match &instruction.effect {
            Effect::CreateToken { definition } => state.profile(definition).is_some_and(|p| p.token),
            Effect::RepeatDamage { .. } => damage_trigger,
            _ => true,
        }
    })
}

fn profile(state: &Scenario, profile: &Profile) -> bool {
    !profile.definition_id.is_empty() && !profile.kinds.is_empty()
        && unique(profile.kinds.iter()) && profile.base_toughness.is_some() == profile.kinds.contains(&Kind::Creature)
        && (profile.enchanted.is_none() || (!profile.token && profile.kinds.contains(&Kind::Enchantment)))
        && profile.replacements.iter().all(|rule| match rule {
            Replacement::IncreaseTappedMana { extra_copies } => extra_copies.0.bits() != 0,
            Replacement::FewerCreatureCounters { amount, .. } => amount.0.bits() != 0,
            Replacement::RedirectControllerDamageToEnchanted => profile.enchanted.is_some(),
            Replacement::PreventDamageToController => true,
        })
        && profile.activated.iter().all(|a| a.cost.counters.as_ref().is_none_or(|(_, n)| n.0.bits() != 0)
            && match &a.target {
                TargetRule::None => valid_program(state, &a.effects, false, false) && (a.is_mana()
                    || !a.effects.iter().any(|i| matches!(i.effect, Effect::AddMana { .. }))),
                TargetRule::Permanent { kinds } => !kinds.is_empty() && valid_program(state, &a.effects, true, false),
            })
        && profile.triggered.iter().all(|t| valid_program(state, &t.effects, false,
            t.event == TriggerPattern::DamageToSource))
}

fn past(state: &Scenario, id: &ObjectId) -> bool { id.0 < state.game.next_object_id }

fn frame(state: &Scenario, frame: &Frame) -> bool {
    let definition = frame.origin.definition();
    let source = state.game.objects.iter().find(|o| o.id == frame.context.source);
    let valid_context = match &frame.origin {
        Origin::Activated { .. } => frame.context.event_amount.0.bits() == 0 && frame.context.death.is_none(),
        Origin::Triggered { index, .. } =>
            usize::try_from(&index.0).ok().and_then(|i| state.profile(definition)?.triggered.get(i))
                .is_some_and(|trigger| (trigger.event == TriggerPattern::DamageToSource)
                    == (frame.context.event_amount.0.bits() != 0)
                    && match (trigger.event, &frame.context.death) {
                        (TriggerPattern::SourceDies, Some(death)) => source.is_none()
                            && frame.context.source.0 < death.graveyard_object.0
                            && past(state, &death.graveyard_object) && death.card.0 < state.next_card_id
                            && unique(death.counters.iter().map(|c| &c.kind))
                            && death.counters.iter().all(|c| c.amount.0.bits() != 0
                                && [CounterKind::PlusOne.label(), CounterKind::MinusOne.label()]
                                    .contains(&c.kind.as_str()))
                            && state.game.objects.iter().find(|o| o.id == death.graveyard_object)
                                .is_none_or(|o| o.zone == Zone::Graveyard { player: o.card.owner }
                                    && o.card.id == death.card && o.card.definition_id == definition),
                        (TriggerPattern::SourceDies, None) | (_, Some(_)) => false,
                        (_, None) => true,
                    }),
    };
    past(state, &frame.context.source) && valid_context
        && source.is_none_or(|o|
            o.zone == Zone::Battlefield && o.controller == Some(frame.context.controller)
                && o.card.definition_id == definition)
        && state.target_rule(frame).is_some_and(|target| match target {
            TargetRule::None => frame.context.target.is_none(),
            TargetRule::Permanent { .. } => frame.context.target.as_ref().is_some_and(|id| past(state, id)),
        })
}

fn tasks(state: &Scenario, next: &Continuation) -> bool {
    next.tasks.iter().all(|task| match task {
        Task::Execute { frame: f, instruction, tapped_for_mana } =>
            frame(state, f) && state.program(f).is_some_and(|program| instruction.0 <= program.len().into())
                && (!*tapped_for_mana || state.ability(f).is_some_and(|a| a.is_mana() && a.cost.tap)),
        Task::Propose { event, applied } => {
            let ids_valid = match event {
                Event::Mana { source, .. } => source.as_ref().is_none_or(|id| past(state, id)),
                Event::Tapped { object, .. } | Event::Move { object, .. } | Event::Counters { object, .. } =>
                    past(state, object),
                Event::Damage { source, victim, .. } => past(state, source) && match victim {
                    Victim::Player { .. } => true,
                    Victim::Permanent { id } => past(state, id),
                },
                Event::Token { definition, .. } => state.profile(definition).is_some_and(|p| p.token),
                Event::Life { .. } | Event::None => true,
            };
            ids_valid && unique(applied.iter().map(|rule| (&rule.source, &rule.index)))
                && applied.iter().all(|rule| state.permanent(&rule.source)
                    .is_some_and(|(_, p)| rule.index.0 < p.replacements.len().into()))
        }
    })
}

fn choice(state: &Scenario, input: &Input, next: &Continuation) -> bool {
    match (input, next.tasks.first()) {
        (Input::Replacement { actor, options }, Some(Task::Propose { event, applied })) =>
            events::affected(state, event) == Some(*actor) && options.len() > 1
                && events::applicable(state, event, applied).iter().map(|(rule, _)| rule).eq(options),
        (Input::Optional { actor, frame: f, instruction },
            Some(Task::Execute { frame: following, instruction: then, tapped_for_mana: false })) =>
            frame(state, f) && *actor == f.context.controller && f.as_ref() == following
                && &instruction.0 + 1u8 == then.0
                && usize::try_from(&instruction.0).ok()
                    .and_then(|i| state.program(f)?.get(i))
                    .is_some_and(|i| i.optional && state.condition(&f.context, &i.condition)),
        (Input::OrderTriggers { actor, count }, None) => {
            let (holder, waiting) = triggers::next_group(state);
            holder == *actor && waiting.len() > 1 && count.0 == waiting.len().into()
                && !sba::pending(state) && state.outcome().is_none()
        }
        _ => false,
    }
}

pub(super) fn validate(state: &Scenario) -> Result<(), Error> {
    let valid = zones::valid(&state.game) && state.step.has_priority()
        && unique(state.catalog.iter().map(|p| &p.definition_id))
        && state.catalog.iter().all(|p| profile(state, p))
        && state.game.objects.iter().all(|object| {
            let c = &object.card.characteristics;
            object.card.id.0 < state.next_card_id && object.zone != Zone::Stack
                && !c.supertypes.iter().any(|n| n == "Legendary")
                && object.counters.iter().all(|counter| object.zone == Zone::Battlefield
                    && [CounterKind::PlusOne.label(), CounterKind::MinusOne.label()].contains(&counter.kind.as_str()))
                && state.profile(&object.card.definition_id).is_some_and(|p|
                    c.toughness == p.base_toughness && c.card_types.len() == p.kinds.len() && p.kinds.iter()
                        .all(|kind| c.card_types.iter().any(|name| name == kind.label())))
        })
        && unique(state.tapped.iter()) && state.tapped.iter().all(|id| state.permanent(id).is_some())
        && unique(state.summoning_sick.iter()) && state.summoning_sick.iter().all(|id| state.creature(id))
        && unique(state.damage.iter().map(|mark| &mark.object))
        && state.damage.iter().all(|mark| mark.amount.0.bits() != 0 && state.creature(&mark.object))
        && state.stack.iter().all(|f| frame(state, f))
        && state.waiting.iter().all(|f| frame(state, f) && matches!(f.origin, Origin::Triggered { .. }))
        && match &state.cursor {
            Cursor::Priority { .. } => state.outcome().is_none() && !sba::pending(state) && state.waiting.is_empty(),
            Cursor::Automatic { next } => tasks(state, next),
            Cursor::Choose { input, next } => tasks(state, next) && choice(state, input, next),
            Cursor::StepEnded => state.stack.is_empty() && state.mana == Pools::default()
                && state.outcome().is_none() && !sba::pending(state) && state.waiting.is_empty(),
            Cursor::GameOver { outcome } => state.outcome() == Some(*outcome) && state.waiting.is_empty(),
        };
    if valid { Ok(()) } else { Err(Error::InvalidState) }
}
