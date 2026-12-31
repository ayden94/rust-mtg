use super::*;
use Profile::*;

impl Profile {
    fn rule(&self) -> &'static str {
        match self {
            Cycling => "702.29a",
            Typecycling(_) => "702.29e",
            Transmute => "702.53a",
            Forecast => "702.57b",
            AuraSwap => "702.65a",
            Fortify => "702.67a",
            Transfigure => "702.71a",
            Reinforce(_) => "702.77a",
            LevelUp => "702.87a",
            Scavenge => "702.97a",
            Outlast => "702.107a",
            Crew(_) => "702.122a",
            Embalm => "702.128a",
            Eternalize => "702.129a",
            Encore => "702.141a",
            Reconfigure => "702.151a",
            Craft(_) => "702.167a",
            Saddle(_) => "702.171a",
            Exhaust => "702.177a",
            Station => "702.184a",
        }
    }

    pub(in crate::protocol::game) fn announce(
        &self,
        tx: &mut Tx,
        activation: Activation<'_>,
    ) -> Result<Ability> {
        let Activation {
            actor,
            origin,
            index,
            proposal,
        } = activation;
        let source = origin.id;
        let mut a = origin.front.abilities[index].clone();
        let zone = match self {
            Cycling | Typecycling(_) | Transmute | Forecast | Reinforce(_) => Zone::Hand,
            Embalm | Eternalize | Encore | Scavenge => Zone::Graveyard,
            _ => Zone::Battlefield,
        };
        if origin.zone != zone
            || !modes::allows_activation_zone(&a, origin.zone, zone)
            || zone != Zone::Battlefield
                && (origin.owner != actor || origin.token || origin.status.face_down)
        {
            return Err(illegal(self.rule(), "activationZone"));
        }
        if !matches!(self, Forecast | Exhaust)
            && (!a.effects.is_empty()
                || !a.modes.is_empty()
                || a.selection.is_some()
                || a.max_targets != 0
                || a.divide.is_some()
                || a.loyalty_debit.is_some())
        {
            return Err(unsupported(self.rule(), "mixedKeywordText"));
        }
        if !matches!(
            self,
            Cycling | Typecycling(_) | Forecast | AuraSwap | Reinforce(_) | Crew(_) | Exhaust
        ) {
            a.sorcery_only = true;
        }
        let mut choice = proposal.active23.as_ref();
        let cycling = matches!(self, Cycling | Typecycling(_));
        if cycling && tx.game.player(actor)?.cant_cycle {
            return Err(illegal("702.29f", "cantCycle"));
        }
        if cycling || matches!(self, Transmute | Reinforce(_)) {
            add(&mut a, Payment::Discard { cycling });
        }
        if zone == Zone::Graveyard {
            add(&mut a, Payment::Exile)
        }
        let target = Subject::Target(0);
        match self {
            Cycling => a.effects.push(change(Subject::Controller, Change::Draw, 1)),
            Typecycling(_) | Transmute | Transfigure => {
                let Some(Choice::Shuffle(permutation)) = choice.take() else {
                    return Err(Stop::InvalidRequest {
                        reason: "shuffleRecord",
                    });
                };
                if matches!(self, Transfigure) {
                    a.mandatory.push(Cost {
                        sacrifice: true,
                        ..Cost::default()
                    })
                }
                a.effects
                    .push(self.search(origin.front.mana_value, permutation)?);
            }
            Forecast => {
                if !tx.game.active_player(actor)
                    || tx.game.step != Step::Upkeep
                    || origin.status.active23.forecast.get(&index) == Some(&tx.game.turn)
                {
                    return Err(illegal(self.rule(), "forecastWindow"));
                }
                let turn = tx.game.turn;
                tx.game
                    .object_mut(source)?
                    .status
                    .active23
                    .forecast
                    .insert(index, turn);
            }
            Exhaust => {
                if origin.status.active23.exhausted.contains(&index) {
                    return Err(illegal(self.rule(), "alreadyExhausted"));
                }
                tx.game
                    .object_mut(source)?
                    .status
                    .active23
                    .exhausted
                    .push(index);
                tx.game.player_mut(actor)?.exhaust_turn = Some(tx.game.turn);
            }
            AuraSwap => work(&mut a, Work::AuraSwap),
            Fortify | Reconfigure => {
                if matches!(self, Reconfigure) && matches!(choice, Some(Choice::Detach)) {
                    choice = None;
                    let Some(attachments::Host::Object(id)) = origin.status.attached_to else {
                        return Err(illegal(self.rule(), "unattached"));
                    };
                    if !definitions::inspect(&tx.game, id)?
                        .types
                        .contains(&Kind::Creature)
                    {
                        return Err(illegal(self.rule(), "notCreature"));
                    }
                    a.effects.push(Effect::Detach {
                        item: Subject::Source,
                    });
                } else {
                    one(
                        &mut a,
                        if matches!(self, Fortify) {
                            TargetKind::ControlledLand
                        } else {
                            TargetKind::OtherControlledCreature
                        },
                    );
                    a.effects.push(Effect::Attach {
                        item: Subject::Source,
                        host: target,
                    });
                }
            }
            Reinforce(n) => {
                one(&mut a, TargetKind::Creature);
                a.effects.push(change(target, Change::Plus, *n))
            }
            LevelUp => work(&mut a, Work::LevelUp),
            Scavenge => {
                one(&mut a, TargetKind::Creature);
                work(&mut a, Work::Scavenge)
            }
            Outlast => {
                a.mandatory.push(Cost {
                    tap: true,
                    ..Cost::default()
                });
                a.effects.push(change(Subject::Source, Change::Plus, 1))
            }
            Crew(_) | Saddle(_) | Station => {
                let Some(Choice::Tap(members)) = choice.take() else {
                    return Err(Stop::InvalidRequest {
                        reason: "tapSelection",
                    });
                };
                a.cost.get_or_insert_default();
                add(
                    &mut a,
                    Payment::Assist {
                        members: members.clone(),
                        profile: self.clone(),
                    },
                );
                if matches!(self, Crew(_)) {
                    work(&mut a, Work::Crew)
                }
                if matches!(self, Saddle(_)) {
                    work(&mut a, Work::Saddle)
                }
            }
            Embalm => work(&mut a, Work::Embalm),
            Eternalize => work(&mut a, Work::Eternalize),
            Encore => work(&mut a, Work::Encore),
            Craft(requirements) => {
                let Some(Choice::Materials(ids)) = choice.take() else {
                    return Err(Stop::InvalidRequest {
                        reason: "craftSelection",
                    });
                };
                if requirements.is_empty() || ids.len() != requirements.len() {
                    return Err(illegal(self.rule(), "materialCount"));
                }
                add(
                    &mut a,
                    Payment::Craft {
                        materials: ids
                            .iter()
                            .copied()
                            .zip(requirements.iter().cloned())
                            .collect(),
                    },
                );
                work(&mut a, Work::Craft);
            }
        }
        if choice.is_some() {
            return Err(illegal(self.rule(), "unexpectedKeywordChoice"));
        }
        tx.emit(
            &[self.rule(), "602.2a"],
            "keywordActivated",
            json!({"source":source,"ability":index,"keyword":self}),
        );
        Ok(a)
    }
}

fn add(a: &mut Ability, payment: Payment) {
    a.mandatory.push(Cost {
        special: vec![component(payment)],
        ..Cost::default()
    });
}

fn one(a: &mut Ability, kind: TargetKind) {
    a.target_kind = kind;
    a.min_targets = 1;
    a.max_targets = 1;
}

fn change(subject: Subject, kind: Change, amount: u64) -> Effect {
    Effect::Change {
        subject,
        kind,
        amount,
    }
}

fn work(a: &mut Ability, op: Work) {
    a.effects.push(Effect::Active23 {
        instruction: Box::new(op),
    });
}
