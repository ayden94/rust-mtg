use super::*;
use crate::judge_triggers::transition;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Condition {
    CitysBlessing {},
    MaxSpeed {},
    EnduringStory {},
    BeforeExhaust {},
    LifeAtLeast { amount: i64 },
    LifeAtMost { amount: i64 },
    DrawsAtLeast { count: u64 },
    YourTurn {},
    EmptyHand {},
}

pub(super) fn matches(game: &Game, condition: &Condition, controller: Seat) -> Result<bool> {
    let player = game.player(controller)?;
    Ok(match condition {
        Condition::CitysBlessing {} => player.traits23.as_ref().is_some_and(|s| s.blessing),
        Condition::MaxSpeed {} => player.traits23.as_ref().is_some_and(|s| s.speed == 4),
        Condition::EnduringStory {} => player.enduring_story,
        Condition::BeforeExhaust {} => player.exhaust_turn != Some(game.turn),
        Condition::LifeAtLeast { amount } => player.life >= *amount,
        Condition::LifeAtMost { amount } => player.life <= *amount,
        Condition::DrawsAtLeast { count } => player.draws >= *count,
        Condition::YourTurn {} => game.active_player(controller),
        Condition::EmptyHand {} => !game
            .objects
            .iter()
            .any(|o| o.zone == Zone::Hand && o.owner == controller),
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    NextDeath {
        trigger: Trigger,
        remember: Option<Subject>,
    },
    Next {
        trigger: Trigger,
        remember: Option<Subject>,
    },
    EachThisTurn {
        trigger: Trigger,
        remember: Option<Subject>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Delayed {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    batch_death: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transform_epoch: Option<u64>,
    pub controller: Seat,
    pub source: Id,
    pub last_known: Option<Box<Face>>,
    pub last_controller: Option<Seat>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_monstrous_x: Option<u64>,
    trigger: Trigger,
    pub(super) each_this_turn: bool,
    remembered: Option<Id>,
}

impl Delayed {
    pub(super) fn validate(&self, game: &Game) -> Result<()> {
        if self.trigger.teams26.is_some() {
            return Err(unsupported("805.4d", "delayedPerPlayerStep"));
        }
        game.player(self.controller)?;
        if game.range.is_some() && (self.batch_death || self.trigger.target.is_some()) {
            return Err(unsupported("801.7", "triggerEventParticipants"));
        }
        if let Some(last) = self.last_controller {
            game.player(last)?;
        }
        if self.source >= game.next_id
            || self
                .remembered
                .is_some_and(|id| id == 0 || id >= game.next_id)
        {
            return Err(Stop::InvalidState {
                reason: "delayedIdentity",
            });
        }
        // These packets can arrive one at a time even for a simultaneous
        // event. Picking the first packet would substitute engine order for
        // the controller's decision. Attack declarations expose the batch.
        if self.batch_death && (self.each_this_turn || self.trigger.event != Signal::Dies) {
            return Err(unsupported("603.7b", "expectedOneShotDeath"));
        }
        if !self.each_this_turn
            && !self.batch_death
            && matches!(
                self.trigger.event,
                Signal::Enters
                    | Signal::Leaves
                    | Signal::Dies
                    | Signal::Damage
                    | Signal::BecomesUnattached
                    | Signal::BecomesTapped
                    | Signal::BecomesUntapped
            )
        {
            return Err(unsupported("603.7b", "delayedEventBatch"));
        }
        if self.trigger.itself
            && (self.source == 0
                || !matches!(
                    self.trigger.event,
                    Signal::Enters
                        | Signal::BecomesUnattached
                        | Signal::BecomesTapped
                        | Signal::BecomesUntapped
                        | Signal::Fights
                        | Signal::Leaves
                        | Signal::Dies
                        | Signal::Mutates
                        | Signal::Attacks
                        | Signal::Cast
                        | Signal::Damage
                        | Signal::ChangesFace
                        | Signal::SacrificedClue
                        | Signal::Regenerated
                        | Signal::BecameMonstrous
                        | Signal::BecameSuspected
                        | Signal::SuspicionCleared
                ))
        {
            return Err(unsupported("603.7", "delayedSelfEvent"));
        }
        Ok(())
    }

    fn enqueue(&self, tx: &mut Tx, occurrence: &Occurrence) -> Result<()> {
        let trigger = &self.trigger;
        let related = self.remembered.or(occurrence.related);
        tx.game.waiting.push(Frame {
            counter23: None,
            battle23: None,
            pending_target: trigger.target,
            cast23: None,
            battle_trigger: self
                .last_known
                .as_ref()
                .is_some_and(|f| f.types.contains(&Kind::Battle)),
            resources: Vec::new(),
            announced_x: None,
            ward_key: None,
            revealed: Vec::new(),
            transform_epoch: self.transform_epoch,
            resolved_targets: None,
            source: self.source,
            controller: self.controller,
            spell: false,
            targets: Vec::new(),
            target_groups: Vec::new(),
            target_group_ids: Vec::new(),
            effects: trigger.effects.clone(),
            target_kind: TargetKind::Any,
            distribution: Vec::new(),
            last_known: self.last_known.clone(),
            last_controller: self.last_controller,
            last_monstrous_x: self.last_monstrous_x,
            related,
            related_components: Vec::new(),
            condition: trigger.condition.clone(),
        });
        tx.emit(
            &["603.7", "603.7b"],
            "triggered",
            json!({"source":self.source,"controller":self.controller,"signal":trigger.event,
                "actor":occurrence.actor,"related":related,"delayed":true}),
        );
        Ok(())
    }
}

pub(super) fn schedule(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    let (trigger, remember, each_this_turn) = match instruction {
        Instruction::NextDeath { trigger, remember } => (trigger, remember, false),
        Instruction::Next { trigger, remember } => (trigger, remember, false),
        Instruction::EachThisTurn { trigger, remember } => (trigger, remember, true),
    };
    let remembered = if let Some(subject) = remember {
        match effects::subject(&tx.game, frame, subject)? {
            Some(Target::Object(id)) => Some(id),
            Some(Target::Player(_)) => return Err(unsupported("603.7c", "rememberPlayer")),
            None => return Err(unsupported("603.7c", "missingRememberedObject")),
        }
    } else {
        None
    };
    let departed = tx.departed.get(&frame.source);
    let delayed = Delayed {
        batch_death: matches!(instruction, Instruction::NextDeath { .. }),
        transform_epoch: tx
            .game
            .objects
            .iter()
            .find(|o| o.id == frame.source)
            .map(|o| o.status.transforms),
        source: frame.source,
        controller: frame.controller,
        last_known: departed
            .map(|(face, _)| Box::new(face.clone()))
            .or_else(|| frame.last_known.clone())
            .or_else(|| {
                tx.game
                    .objects
                    .iter()
                    .find(|o| o.id == frame.source)
                    .map(|o| Box::new(o.front.clone()))
            }),
        last_controller: departed
            .map(|(_, controller)| *controller)
            .or(frame.last_controller)
            .or(Some(frame.controller)),
        trigger: trigger.clone(),
        last_monstrous_x: status22::monstrous_x(tx, frame),
        each_this_turn,
        remembered,
    };
    delayed.validate(&tx.game)?;
    if tx.game.delayed.len() >= 1024 {
        return Err(capacity());
    }
    tx.game.delayed.push(delayed);
    let origin = if frame.spell {
        "603.7d"
    } else if frame.source != 0 {
        "603.7e"
    } else {
        "603.7"
    };
    tx.emit(
        &["603.7a", origin],
        "scheduled",
        json!({"source":frame.source,"controller":frame.controller,"signal":trigger.event,
            "eachThisTurn":each_this_turn,"remembered":remembered}),
    );
    Ok(())
}

pub(super) fn observe(tx: &mut Tx, field: &[Object], events: &[Occurrence]) -> Result<()> {
    let mut listeners = std::mem::take(&mut tx.game.delayed);
    if events.len() > 1 && listeners.iter().any(|d| d.batch_death) {
        let order = tx.game.apnap();
        listeners.sort_by_key(|d| order.iter().position(|&seat| seat == d.controller));
    }
    for mut delayed in listeners {
        tx.spend()?;
        delayed.validate(&tx.game)?;
        let controller = delayed.controller;
        if !tx.game.live(controller) {
            continue;
        }
        // Preserve the last evaluated source, not the controller of the
        // delayed ability, when the two diverge before a zone change.
        if events
            .iter()
            .any(|e| e.event == Signal::Leaves && e.object == Some(delayed.source))
        {
            let last = field
                .iter()
                .find(|o| o.id == delayed.source)
                .ok_or(Stop::InvalidState {
                    reason: "delayedSource",
                })?;
            delayed.last_known = Some(Box::new(last.front.clone()));
            delayed.last_controller = last.controller;
            delayed.last_monstrous_x = last.status.monstrous_count;
        }
        let trigger = &delayed.trigger;
        let mut candidates = Vec::new();
        for event in events {
            tx.spend()?;
            if trigger.event == event.event
                && seats26::local(tx, field, (controller, event))
                && face_matches(trigger, field, event)
                && (!trigger.controlled || teams26::controlled(&tx.game, event, controller))
                && (!trigger.itself || event.object == Some(delayed.source))
            {
                candidates.push(event);
            }
        }
        let event_matches = !candidates.is_empty();
        let condition = match &trigger.condition {
            Some(predicate) if event_matches => matches(&tx.game, predicate, controller)?,
            _ => true,
        };
        let decision = transition(delayed.each_this_turn, false, event_matches, condition);
        if decision.enqueue {
            let count =
                crate::judge_trigger20::match_count(delayed.each_this_turn, candidates.len());
            if count < candidates.len() {
                let choice = tx.choose(
                    controller,
                    "603.7b",
                    candidates.iter().map(|e| json!(e.object)).collect(),
                )?;
                delayed.enqueue(tx, candidates[choice])?;
            } else {
                for event in candidates {
                    delayed.enqueue(tx, event)?;
                }
            }
        }
        if decision.retain {
            tx.game.delayed.push(delayed);
        }
    }
    Ok(())
}

pub(super) fn face_matches(t: &Trigger, field: &[Object], event: &Occurrence) -> bool {
    t.into.as_ref().is_none_or(|s| {
        event.event == Signal::ChangesFace
            && field
                .iter()
                .any(|o| Some(o.id) == event.object && layers::selects(s, o))
    })
}

pub(super) fn expire(game: &mut Game) {
    game.delayed
        .retain(|d| transition(d.each_this_turn, true, false, false).retain);
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExileLink {
    pub source: Id,
    slot: u8,
}

fn require_source(frame: &Frame) -> Result<()> {
    if frame.source == 0 || frame.spell {
        return Err(unsupported("607.2a", "linkedAbilitySource"));
    }
    Ok(())
}

pub(super) fn linked_exile(tx: &mut Tx, frame: &Frame, slot: u8, id: Option<Id>) -> Result<()> {
    require_source(frame)?;
    let Some(id) = id else {
        return Ok(());
    };
    let card = tx.game.object(id)?;
    if card.zone == Zone::Stack {
        return Err(unsupported("607.2a", "linkedExileStack"));
    }
    let player = card.owner;
    if tx.game.range.is_some() {
        return Err(unsupported("801.10", "linkedExileRange"));
    }
    let new = zones::relocate(
        tx,
        Movement {
            id,
            zone: Zone::Exile,
            player,
            bottom: false,
        },
    )?;
    if new != id && tx.game.object(new)?.zone == Zone::Exile {
        tx.game.object_mut(new)?.status.exile_link = Some(ExileLink {
            source: frame.source,
            slot,
        });
        tx.emit(
            &["607.2a"],
            "linkedExile",
            json!({"source":frame.source,"slot":slot,"object":new}),
        );
    }
    Ok(())
}

pub(super) fn linked_return(tx: &mut Tx, frame: &Frame, slot: u8) -> Result<()> {
    require_source(frame)?;
    if tx.game.range.is_some() {
        return Err(unsupported("801.10", "linkedExileRange"));
    }
    let mut matches = Vec::new();
    for i in 0..tx.game.objects.len() {
        tx.spend()?;
        let o = &tx.game.objects[i];
        if o.status.exile_link.as_ref().is_some_and(|l| {
            crate::judge_trigger20::linked(
                frame.source,
                slot,
                l.source,
                l.slot,
                o.zone == Zone::Exile,
            )
        }) {
            matches.push((o.id, o.owner));
        }
    }
    if matches.len() > 1 {
        return Err(unsupported("607.3", "multipleLinkedReturns"));
    }
    if let Some((id, player)) = matches.pop() {
        zones::relocate(
            tx,
            Movement {
                id,
                zone: Zone::Hand,
                player,
                bottom: false,
            },
        )?;
    }
    Ok(())
}

pub(super) fn reflexive_sacrifice(
    tx: &mut Tx,
    frame: &Frame,
    id: Option<Id>,
    target: Option<TargetKind>,
    effects: &[Effect],
) -> Result<()> {
    let Some(id) = id else {
        return Ok(());
    };
    let Some(object) = layers::evaluate(&tx.game)?.into_iter().find(|o| o.id == id) else {
        return Ok(());
    };
    if object.controller != Some(frame.controller)
        || tx.choose(frame.controller, "608.2d", vec![json!(false), json!(true)])? == 0
    {
        return Ok(());
    }
    tx.emit(&["701.21a"], "sacrificed", json!({"object":id}));
    let new = zones::sacrifice(tx, id)?;
    if new == id {
        return Ok(());
    }
    let departed = tx.departed.get(&frame.source);
    tx.game.waiting.push(Frame {
        counter23: None,
        battle23: None,
        resources: Vec::new(),
        announced_x: None,
        ward_key: None,
        revealed: Vec::new(),
        target_group_ids: Vec::new(),
        battle_trigger: false,
        related_components: Vec::new(),
        source: frame.source,
        controller: frame.controller,
        spell: false,
        pending_target: target,
        cast23: None,
        target_groups: Vec::new(),
        targets: Vec::new(),
        resolved_targets: None,
        target_kind: TargetKind::Any,
        distribution: Vec::new(),
        condition: None,
        effects: effects.to_vec(),
        transform_epoch: tx
            .game
            .objects
            .iter()
            .find(|o| o.id == frame.source)
            .map(|o| o.status.transforms),
        last_known: departed
            .map(|(face, _)| Box::new(face.clone()))
            .or_else(|| frame.last_known.clone()),
        last_controller: departed.map(|(_, seat)| *seat).or(frame.last_controller),
        last_monstrous_x: status22::monstrous_x(tx, frame),
        related: Some(new),
    });
    tx.emit(
        &["603.12"],
        "triggered",
        json!({"source":frame.source,"controller":frame.controller,"related":new,"reflexive":true}),
    );
    Ok(())
}

pub(super) fn choose_target(tx: &mut Tx, frame: &mut Frame) -> Result<bool> {
    if let [Effect::Perform { instruction }] = frame.effects.as_slice() {
        if let mechanics::Instruction::Support { count } = **instruction {
            let limit = usize::from(count);
            frame.pending_target = None;
            frame.target_kind = TargetKind::Creature;
            let mut candidates = Vec::new();
            for o in layers::evaluate(&tx.game)? {
                tx.spend()?;
                let target = Target::Object(o.id);
                if o.id != frame.source
                    && effects::legal(&tx.game, frame, &target, TargetKind::Creature)?
                {
                    candidates.push(target);
                }
            }
            while frame.targets.len() < limit && !candidates.is_empty() {
                tx.spend()?;
                let mut options: Vec<_> = candidates.iter().map(|t| json!(t)).collect();
                options.push(Value::Null);
                let pick = tx.choose(frame.controller, "701.41a", options)?;
                if pick == candidates.len() {
                    break;
                }
                frame.targets.push(candidates.remove(pick));
            }
            hidden22::ward_targets(tx, frame, &[])?;
            return Ok(true);
        }
    }
    let Some(kind) = frame.pending_target.take() else {
        return Ok(true);
    };
    let mut options = Vec::new();
    let candidates: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .map(Target::Player)
        .chain(tx.game.objects.iter().map(|o| Target::Object(o.id)))
        .collect();
    for target in candidates {
        tx.spend()?;
        if effects::legal(&tx.game, frame, &target, kind)? {
            options.push(target);
        }
    }
    if options.is_empty() {
        tx.emit(
            &["603.3d"],
            "triggerRemoved",
            json!({"source":frame.source,"controller":frame.controller}),
        );
        return Ok(false);
    }
    let which = tx.choose(
        frame.controller,
        "603.3d",
        options.iter().map(|t| json!(t)).collect(),
    )?;
    frame.target_kind = kind;
    frame.targets.push(options.swap_remove(which));
    hidden22::ward_targets(tx, frame, &[])?;
    Ok(true)
}
