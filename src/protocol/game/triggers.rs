use super::*;
use crate::judge_triggers::transition;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Condition {
    LifeAtLeast { amount: i64 },
    LifeAtMost { amount: i64 },
    DrawsAtLeast { count: u64 },
    YourTurn {},
    EmptyHand {},
}

pub(super) fn matches(game: &Game, condition: &Condition, controller: Seat) -> Result<bool> {
    let player = game.player(controller)?;
    Ok(match condition {
        Condition::LifeAtLeast { amount } => player.life >= *amount,
        Condition::LifeAtMost { amount } => player.life <= *amount,
        Condition::DrawsAtLeast { count } => player.draws >= *count,
        Condition::YourTurn {} => game.active == controller,
        Condition::EmptyHand {} => !game
            .objects
            .iter()
            .any(|o| o.zone == Zone::Hand && o.owner == controller),
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transform_epoch: Option<u64>,
    pub controller: Seat,
    pub source: Id,
    pub last_known: Option<Box<Face>>,
    pub last_controller: Option<Seat>,
    trigger: Trigger,
    each_this_turn: bool,
    remembered: Option<Id>,
}

impl Delayed {
    pub(super) fn validate(&self, game: &Game) -> Result<()> {
        game.player(self.controller)?;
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
        if !self.each_this_turn
            && matches!(
                self.trigger.event,
                Signal::Enters | Signal::Leaves | Signal::Dies | Signal::Damage
            )
        {
            return Err(unsupported("603.7b", "delayedEventBatch"));
        }
        if self.trigger.itself
            && (self.source == 0
                || !matches!(
                    self.trigger.event,
                    Signal::Enters
                        | Signal::Leaves
                        | Signal::Dies
                        | Signal::Attacks
                        | Signal::Cast
                        | Signal::Damage
                ))
        {
            return Err(unsupported("603.7", "delayedSelfEvent"));
        }
        Ok(())
    }

    fn enqueue(&self, tx: &mut Tx, occurrence: &Occurrence) -> Result<()> {
        let trigger = &self.trigger;
        let mut related = occurrence.related;
        if trigger.event == Signal::Attacks && !trigger.itself && !self.each_this_turn {
            let mut candidates = Vec::new();
            for i in 0..tx.game.combat.attacks.len() {
                tx.spend()?;
                candidates.push(tx.game.combat.attacks[i].attacker);
            }
            let options = candidates.iter().map(|id| json!(id)).collect();
            related = Some(candidates[tx.choose(self.controller, "603.7b", options)?]);
        }
        let related = self.remembered.or(related);
        tx.game.waiting.push(Frame {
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
            related,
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

pub(super) fn observe(tx: &mut Tx, field: &[Object], occurrence: &Occurrence) -> Result<()> {
    for mut delayed in std::mem::take(&mut tx.game.delayed) {
        tx.spend()?;
        delayed.validate(&tx.game)?;
        let controller = delayed.controller;
        if !tx.game.live(controller) {
            continue;
        }
        // Preserve the last evaluated source, not the controller of the
        // delayed ability, when the two diverge before a zone change.
        if occurrence.event == Signal::Leaves && occurrence.object == Some(delayed.source) {
            let last = field
                .iter()
                .find(|o| o.id == delayed.source)
                .ok_or(Stop::InvalidState {
                    reason: "delayedSource",
                })?;
            delayed.last_known = Some(Box::new(last.front.clone()));
            delayed.last_controller = last.controller;
        }
        let trigger = &delayed.trigger;
        let event_matches = trigger.event == occurrence.event
            && (!trigger.controlled || occurrence.actor == controller)
            && (!trigger.itself || occurrence.object == Some(delayed.source));
        let condition = match &trigger.condition {
            Some(predicate) if event_matches => matches(&tx.game, predicate, controller)?,
            _ => true,
        };
        let decision = transition(delayed.each_this_turn, false, event_matches, condition);
        if decision.enqueue {
            delayed.enqueue(tx, occurrence)?;
        }
        if decision.retain {
            tx.game.delayed.push(delayed);
        }
    }
    Ok(())
}

pub(super) fn expire(game: &mut Game) {
    game.delayed
        .retain(|d| transition(d.each_this_turn, true, false, false).retain);
}
