use super::*;

pub(super) fn overload(a: &mut Ability) -> Result<()> {
    let invalid = || unsupported("702.96a", "overloadText");
    if a.selection.is_some()
        || a.divide.is_some()
        || !a.modes.is_empty()
        || a.min_targets != 1
        || a.max_targets != 1
        || !matches!(
            a.target_kind,
            TargetKind::Creature
                | TargetKind::Permanent
                | TargetKind::ControlledLand
                | TargetKind::CreaturePowerAtMost(_)
                | TargetKind::Player
                | TargetKind::Opponent
        )
    {
        return Err(invalid());
    }
    for effect in &mut a.effects {
        let action = match *effect {
            Effect::Change {
                subject: Subject::Target(0),
                kind,
                amount,
            } => Each::Change { kind, amount },
            Effect::Tap {
                subject: Subject::Target(0),
            } => Each::Tap,
            Effect::Untap {
                subject: Subject::Target(0),
            } => Each::Untap,
            Effect::Destroy {
                subject: Subject::Target(0),
            } => Each::Destroy,
            Effect::Move {
                subject: Subject::Target(0),
                zone,
            } => Each::Move(zone),
            _ => return Err(invalid()),
        };
        *effect = instruction(Instruction::Each {
            group: a.target_kind,
            action,
        });
    }
    a.min_targets = 0;
    a.max_targets = 0;
    Ok(())
}

pub(super) fn awaken(count: u64) -> Clause {
    let mut effects = vec![Effect::Change {
        subject: Subject::Target(0),
        kind: Change::Plus,
        amount: count,
    }];
    for change in [
        Modification::AddType(Kind::Creature),
        Modification::AddSubtype("Elemental".to_owned()),
        Modification::Set {
            power: 0,
            toughness: 0,
        },
        Modification::Grant(Keyword::Haste),
    ] {
        effects.push(Effect::Modify {
            subject: Subject::Target(0),
            change,
        });
    }
    Clause {
        targets: vec![TargetKind::ControlledLand],
        effects,
    }
}

impl Plan {
    pub(super) fn splice(
        &mut self,
        tx: &mut Tx,
        (spell, actor): (&Object, Seat),
        (a, ids): (&mut Ability, &[Id]),
    ) -> Result<()> {
        let mut seen = BTreeSet::new();
        for &id in ids {
            tx.spend()?;
            let o = tx.game.object(id)?;
            if !seen.insert(id) || o.owner != actor || o.zone != Zone::Hand || o.token {
                return Err(illegal("702.47b", "spliceCard"));
            }
            let face = definitions::inspect(&tx.game, id)?;
            let add = face.spell.ok_or_else(|| illegal("702.47a", "noSplice"))?;
            let [Power::Splice { quality, cost }] = add.price23.as_slice() else {
                return Err(illegal("702.47a", "noSplice"));
            };
            if !layers::selects(quality, spell) {
                return Err(illegal("702.47a", "spliceQuality"));
            }
            if add.selection.is_some()
                || add.divide.is_some()
                || !add.modes.is_empty()
                || add.min_targets != add.max_targets
                || add.max_targets > 1
            {
                return Err(unsupported("702.47b", "spliceGroups"));
            }
            a.mandatory.push(cost.clone());
            self.clauses.push(Clause {
                targets: vec![add.target_kind; usize::from(add.max_targets)],
                effects: add.effects,
            });
        }
        if !ids.is_empty() {
            tx.emit(
                &["702.47a", "702.47b", "701.20a"],
                "reveal",
                json!({"objects":ids,"player":actor}),
            );
            tx.irreversible = true;
            for &id in ids {
                choices22::observe_reveal(tx, actor, id)?;
            }
            self.revealed.extend_from_slice(ids);
        }
        Ok(())
    }

    pub(in crate::protocol::game) fn split_targets(&self, p: &mut Proposal) -> Result<Vec<Target>> {
        let n = self
            .clauses
            .iter()
            .try_fold(p.targets.len(), |n, c| n.checked_sub(c.targets.len()))
            .ok_or_else(|| illegal("601.2c", "priceTargets"))?;
        Ok(p.targets.split_off(n))
    }

    pub(in crate::protocol::game) fn bind(
        self,
        tx: &mut Tx,
        frame: &mut Frame,
        extra: Vec<Target>,
    ) -> Result<()> {
        if !self.paid.picks.is_empty() || self.paid.life_symbols != 0 {
            tx.game.object_mut(frame.source)?.status.price23 = Some(self.paid);
        }
        frame.revealed.extend(self.revealed);
        frame.effects.splice(..0, self.gifts);
        if !extra.is_empty() {
            if !frame.distribution.is_empty() {
                return Err(unsupported("601.2d", "priceDivision"));
            }
            if frame.target_groups.is_empty() {
                frame
                    .target_groups
                    .resize(frame.targets.len(), frame.target_kind);
                frame.target_group_ids.resize(frame.targets.len(), 0);
            }
            frame.targets.extend(extra);
        }
        for clause in self.clauses {
            let mut slots = Vec::new();
            for kind in clause.targets {
                tx.spend()?;
                let i = frame.target_groups.len();
                let group = frame.target_group_ids.last().map_or(0, |n| n + 1);
                frame.target_groups.push(kind);
                frame.target_group_ids.push(group);
                slots.push(Some(i));
                if frame.targets[i] == Target::Object(frame.source)
                    || effects::subject(&tx.game, frame, &Subject::Target(i))?.is_none()
                {
                    return Err(illegal("601.2c", "priceTarget"));
                }
            }
            for mut effect in clause.effects {
                tx.spend()?;
                if modes::bind(tx, &mut effect, &slots)? {
                    frame.effects.push(effect);
                }
            }
        }
        Ok(())
    }
}
