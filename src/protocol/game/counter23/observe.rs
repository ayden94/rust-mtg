use super::*;

pub(super) struct Triggered {
    pub pending: Pending,
    pub related: Option<Id>,
    pub effects: Vec<Effect>,
    pub rule: &'static str,
}

impl Triggered {
    pub(super) fn enqueue(self, tx: &mut Tx, source: &Object) -> Result<()> {
        if tx.game.range.is_some() {
            return Err(unsupported("801.7", "keywordTriggerRange"));
        }
        let controller = source.controller.unwrap_or(source.owner);
        let pending_target = match self.pending {
            Pending::Modular(_) => Some(TargetKind::ArtifactCreature),
            Pending::Backup { .. } => Some(TargetKind::Creature),
            _ => None,
        };
        tx.emit(&[self.rule, "603.2"], "triggered",
            json!({"source":source.id,"controller":controller,"counter23":self.pending,"related":self.related}));
        tx.game.waiting.push(Frame {
            counter23: Some(self.pending),
            battle23: None,
            cast23: None,
            pending_target,
            source: source.id,
            controller,
            related: self.related,
            effects: self.effects,
            last_known: Some(Box::new(source.front.clone())),
            last_controller: Some(controller),
            last_monstrous_x: source.status.monstrous_count,
            battle_trigger: source.front.types.contains(&Kind::Battle),
            spell: false,
            resources: Vec::new(),
            announced_x: None,
            ward_key: None,
            revealed: Vec::new(),
            transform_epoch: None,
            target_groups: Vec::new(),
            target_group_ids: Vec::new(),
            condition: None,
            resolved_targets: None,
            targets: Vec::new(),
            target_kind: TargetKind::Any,
            distribution: Vec::new(),
            related_components: Vec::new(),
        });
        Ok(())
    }
}

pub(super) fn stats(o: &Object) -> Option<(i64, i64)> {
    o.front
        .types
        .contains(&Kind::Creature)
        .then_some((o.front.power, o.front.toughness))
}

pub(super) fn evolves(o: &Object, other: Option<(i64, i64)>) -> bool {
    stats(o)
        .zip(other)
        .is_some_and(|((p, t), (a, b))| a > p || b > t)
}

pub(in crate::protocol::game) fn departed(game: &mut Game, last: &Object) {
    for f in game.stack.iter_mut().chain(&mut game.waiting) {
        if f.related == Some(last.id) {
            if let Some(Pending::Evolve { departed }) = &mut f.counter23 {
                *departed = stats(last);
            }
        }
    }
}

pub(in crate::protocol::game) fn observe(
    tx: &mut Tx,
    field: &[Object],
    event: &Occurrence,
) -> Result<()> {
    use Profile::*;
    if !matches!(
        event.event,
        Signal::Upkeep | Signal::Dies | Signal::Enters | Signal::EndStep
    ) {
        return Ok(());
    }
    let other = field
        .iter()
        .find(|o| Some(o.id) == event.object)
        .and_then(stats);
    for o in field {
        let own = o
            .controller
            .is_some_and(|s| teams26::controlled(&tx.game, event, s));
        let itself = Some(o.id) == event.object;
        let h = &o.status.counter23;
        let mut tribute = h.tribute.iter();
        for profile in &o.front.counter23 {
            tx.spend()?;
            let mut effects = Vec::new();
            let pending = match (event.event, profile) {
                (Signal::Upkeep, CumulativeUpkeep { cost }) if own => {
                    Pending::Cumulative(Box::new(cost.clone()))
                }
                (Signal::Upkeep, Echo { cost }) if own && h.echo_due => {
                    Pending::Echo(Box::new(cost.clone()))
                }
                (Signal::Upkeep, Fading { .. }) if own => Pending::Fade,
                (Signal::Upkeep, Vanishing { .. }) if own && o.status.time > 0 => {
                    Pending::RemoveTime
                }
                (Signal::EndStep, Impending { alternative, .. })
                    if own && h.impending == Some(*alternative) && o.status.time > 0 =>
                {
                    Pending::RemoveTime
                }
                (Signal::Dies, Modular { .. }) if itself => Pending::Modular(o.status.plus),
                (Signal::Dies, Persist) if itself && o.status.minus == 0 => Pending::Persist,
                (Signal::Dies, Undying) if itself && o.status.plus == 0 => Pending::Undying,
                (Signal::Enters, Graft { .. })
                    if !itself && o.status.plus > 0 && other.is_some() =>
                {
                    Pending::Graft
                }
                (Signal::Enters, Evolve) if own && evolves(o, other) => {
                    Pending::Evolve { departed: None }
                }
                (Signal::Enters, Fabricate { n }) if itself => Pending::Fabricate(*n),
                (Signal::Enters, Ravenous) if itself && h.x >= 5 => Pending::Ravenous,
                (Signal::Enters, Backup { n, below }) if itself => Pending::Backup {
                    n: *n,
                    below: below.clone(),
                },
                (Signal::Enters, Tribute { unpaid, .. }) if itself => {
                    let paid = tribute.next();
                    let Some(program) = unpaid.as_ref().filter(|_| paid == Some(&false)) else {
                        continue;
                    };
                    effects.clone_from(program);
                    Pending::Tribute
                }
                _ => continue,
            };
            Triggered {
                pending,
                related: event.related,
                effects,
                rule: profile.rule(),
            }
            .enqueue(tx, o)?;
        }
        if own && event.event == Signal::Upkeep && h.echo_due {
            tx.game.object_mut(o.id)?.status.counter23.echo_due = false;
        }
    }
    Ok(())
}

pub(in crate::protocol::game) fn remove_time(tx: &mut Tx, id: Id) -> Result<()> {
    let count = &mut tx.game.object_mut(id)?.status.time;
    if *count == 0 {
        return Ok(());
    }
    *count -= 1;
    let last = *count == 0;
    tx.emit(&["122.1"], "timeRemoved", json!({"object":id,"last":last}));
    if last {
        if let Some(o) = layers::evaluate(&tx.game)?.iter().find(|o| o.id == id) {
            for p in &o.front.counter23 {
                if matches!(p, Profile::Vanishing { .. }) {
                    tx.spend()?;
                    Triggered {
                        pending: Pending::Vanish,
                        related: None,
                        effects: Vec::new(),
                        rule: p.rule(),
                    }
                    .enqueue(tx, o)?;
                }
            }
        }
    }
    Ok(())
}
