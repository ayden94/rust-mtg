use super::*;
use crate::judge_effects::{fight_damage, permanent_target};

mod cards;
pub(super) use cards::{order, position};
pub(super) mod permanents;
pub(super) use permanents::{modify_many, turn_face, uncover};
mod retarget;
pub(super) use permanents::modify;
pub(super) use permanents::set_tapped;

pub(super) fn legal(game: &Game, frame: &Frame, target: &Target, kind: TargetKind) -> Result<bool> {
    use TargetKind::*;
    let id = match *target {
        Target::Player(seat) => {
            let opponent = game.opponents(frame.controller, seat);
            let eligible = match kind {
                Any | Player => game.live(seat),
                Opponent => opponent,
                Teammate => {
                    game.live(seat)
                        && seat != frame.controller
                        && game.variant == Variant::Teams
                        && !opponent
                }
                _ => false,
            };
            if !eligible || !range::in_range(game, frame.controller, seat) {
                return Ok(false);
            }
            let player = game.player(seat)?;
            return Ok(crate::judge_effects::allows_target(
                player.shroud,
                player.hexproof,
                opponent,
            ) && attachments::nonpermanent_target(game, frame, target)?);
        }
        Target::Object(id) => id,
    };
    let Some(object) = game.objects.iter().find(|o| o.id == id) else {
        return Ok(false);
    };
    if object.zone != Zone::Battlefield
        && !range::in_range(
            game,
            frame.controller,
            object.controller.unwrap_or(object.owner),
        )
    {
        return Ok(false);
    }
    match kind {
        Spell => Ok(object.zone == Zone::Stack
            && (!seats26::melee(game) || game.stack.iter().any(|f| f.spell && f.source == id))
            && !(frame.spell && frame.source == id)
            && attachments::nonpermanent_target(game, frame, target)?),
        GraveyardCard => Ok(object.zone == Zone::Graveyard
            && !object.token
            && attachments::nonpermanent_target(game, frame, target)?),
        OwnSpiritAtMost(limit) => {
            if object.owner != frame.controller || object.zone != Zone::Graveyard || object.token {
                return Ok(false);
            }
            let face = definitions::inspect(game, id)?;
            Ok(face.mana_value <= limit
                && face.subtypes.iter().any(|s| s == "Spirit")
                && attachments::nonpermanent_target(game, frame, target)?)
        }
        Player | Opponent | Teammate => Ok(false),
        Any
        | Creature
        | ArtifactCreature
        | CreaturePowerAtMost(_)
        | Permanent
        | ControlledLand
        | OtherControlledCreature => {
            let Some(o) = permanent(game, id)? else {
                return Ok(false);
            };
            if !range::reaches_object(game, frame.controller, &o) {
                return Ok(false);
            }
            let face = &o.front;
            if kind == ArtifactCreature && !face.types.contains(&Kind::Artifact) {
                return Ok(false);
            }
            if let Some(pending) = &frame.battle23 {
                if !pending.target(game, frame, &o)? {
                    return Ok(false);
                }
            }
            if kind == OtherControlledCreature
                && (id == frame.source || o.controller != Some(frame.controller))
            {
                return Ok(false);
            }
            if matches!(kind, CreaturePowerAtMost(limit) if face.power > limit) {
                return Ok(false);
            }
            if kind == ControlledLand
                && (!face.types.contains(&Kind::Land) || o.controller != Some(frame.controller))
            {
                return Ok(false);
            }
            if !permanent_target(
                kind == Any,
                matches!(
                    kind,
                    Creature | ArtifactCreature | CreaturePowerAtMost(_) | OtherControlledCreature
                ),
                face.types.contains(&Kind::Creature),
                face.types.contains(&Kind::Planeswalker) || face.types.contains(&Kind::Battle),
                face.keywords.contains(&Keyword::Shroud),
                face.keywords.contains(&Keyword::Hexproof),
                game.opponents(frame.controller, o.controller.unwrap_or(o.owner)),
            ) {
                return Ok(false);
            }
            attachments::targetable(game, frame, &o)
        }
    }
}

fn permanent(game: &Game, id: Id) -> Result<Option<Object>> {
    Ok(layers::evaluate(game)?.into_iter().find(|o| o.id == id))
}

pub(super) fn subject(game: &Game, frame: &Frame, s: &Subject) -> Result<Option<Target>> {
    let target = lookup(game, frame, s)?;
    if game.seats26.is_none() {
        return Ok(target);
    }
    Ok(match target {
        Some(Target::Player(p)) if !range::in_range(game, frame.controller, p) => None,
        Some(Target::Object(id)) => {
            let original = game.object(id)?;
            let evaluated = if original.zone == Zone::Battlefield {
                permanent(game, id)?
            } else {
                None
            };
            range::reaches_object(
                game,
                frame.controller,
                evaluated.as_ref().unwrap_or(original),
            )
            .then_some(Target::Object(id))
        }
        other => other,
    })
}

fn lookup(game: &Game, frame: &Frame, s: &Subject) -> Result<Option<Target>> {
    let id = match *s {
        Subject::SoulbondPartner => {
            let field = layers::evaluate(game)?;
            let Some(a) = field.iter().find(|o| o.id == frame.source) else {
                return Ok(None);
            };
            let Some(links23::Link::Paired {
                partner,
                controller,
            }) = a.status.links23
            else {
                return Ok(None);
            };
            return Ok(field
                .iter()
                .find(|b| {
                    b.id == partner
                        && crate::judge_links23::eligible_pair(
                            a.id,
                            b.id,
                            controller,
                            a.controller,
                            b.controller,
                            a.front.types.contains(&Kind::Creature)
                                && b.front.types.contains(&Kind::Creature),
                            true,
                        )
                })
                .map(|b| Target::Object(b.id)));
        }
        Subject::AmassedArmy => match frame
            .resolved_targets
            .as_ref()
            .and_then(|r| r.amassed_army.get())
        {
            Some(id) => id,
            None => return Ok(None),
        },
        Subject::ClashWinner => {
            return Ok(frame
                .resolved_targets
                .as_ref()
                .and_then(|r| r.clash_winner.get())
                .filter(|&seat| game.live(seat))
                .map(Target::Player));
        }
        Subject::Enchanted => {
            let Some(source) = game.objects.iter().find(|o| o.id == frame.source) else {
                return Err(unsupported("303.4m", "missingAttachmentHistory"));
            };
            match source.status.attached_to {
                Some(attachments::Host::Object(id)) => id,
                Some(attachments::Host::Player { player }) => {
                    return Ok(game.live(player).then_some(Target::Player(player)));
                }
                None => return Ok(None),
            }
        }
        Subject::AttackingPlayer => {
            let mut attackers = game
                .combat
                .blocks
                .iter()
                .filter(|b| b.blocker == frame.source);
            let attack = attackers
                .next()
                .ok_or_else(|| unsupported("805.10c", "missingAttackerHistory"))?;
            if attackers.next().is_some() {
                return Err(unsupported("805.10c", "multipleAttackingPlayers"));
            }
            let seat = permanent(game, attack.attacker)?
                .and_then(|o| o.controller)
                .ok_or_else(|| unsupported("805.10c", "missingAttackerHistory"))?;
            return Ok(game.live(seat).then_some(Target::Player(seat)));
        }
        Subject::DefendingPlayer => {
            let seat = game
                .combat
                .defenders
                .get(&frame.source)
                .copied()
                .or_else(|| {
                    game.combat.attacks.iter().find_map(|a| match a.defender {
                        Target::Player(s) if a.attacker == frame.source => Some(s),
                        _ => None,
                    })
                })
                .ok_or_else(|| unsupported("508.5", "missingDefenderHistory"))?;
            return Ok(game.live(seat).then_some(Target::Player(seat)));
        }
        Subject::RingBearer(seat) => {
            return Ok(layers::evaluate(game)?
                .iter()
                .find(|o| o.controller == Some(seat) && variant22::ring(game, o).is_some())
                .map(|o| Target::Object(o.id)));
        }
        Subject::Controller => {
            return Ok(game
                .live(frame.controller)
                .then_some(Target::Player(frame.controller)))
        }
        Subject::Player(p) => return Ok(game.live(p).then_some(Target::Player(p))),
        Subject::Source => frame.source,
        Subject::BlightedCreature => match frame
            .resolved_targets
            .as_ref()
            .and_then(|r| r.blighted.get())
        {
            Some(id) => id,
            None => return Ok(None),
        },
        Subject::Related if !frame.related_components.is_empty() => {
            return Err(unsupported("731.3c", "multipleRelatedObjects"));
        }
        Subject::Related => match frame.related {
            Some(id) => id,
            None => return Ok(None),
        },
        Subject::Object(id) => id,
        Subject::Target(i) => {
            // All instructions, including nested keyword actions, use the
            // target check made at the start of this resolution (608.2b).
            // A subsequent move still retires the chosen object identity.
            if let Some(checked) = &frame.resolved_targets {
                return match checked.targets.get(i) {
                    Some(Some(Target::Object(id))) => subject(game, frame, &Subject::Object(*id)),
                    Some(Some(Target::Player(p))) => subject(game, frame, &Subject::Player(*p)),
                    _ => Ok(None),
                };
            }
            let Some(t) = frame.targets.get(i) else {
                return Ok(None);
            };
            let kind = frame
                .target_groups
                .get(i)
                .copied()
                .unwrap_or(frame.target_kind);
            return Ok(legal(game, frame, t, kind)?.then(|| t.clone()));
        }
    };
    Ok(game
        .objects
        .iter()
        .any(|o| o.id == id && !traits23::phased_out(o))
        .then_some(Target::Object(id)))
}

struct Resolution<'a> {
    frame: &'a Frame,
}

impl Resolution<'_> {
    fn get(&self, game: &Game, s: &Subject) -> Result<Option<Target>> {
        subject(game, self.frame, s)
    }

    fn object(&self, game: &Game, s: &Subject) -> Result<Option<Id>> {
        Ok(match self.get(game, s)? {
            Some(Target::Object(id)) => Some(id),
            _ => None,
        })
    }

    fn adjustment(&self, tx: &Tx, target: Target, kind: Change, amount: u64) -> Adjustment {
        let frame = self.frame;
        let departed = tx.departed.get(&frame.source);
        Adjustment {
            source: (frame.source != 0).then_some(frame.source),
            face: departed
                .map(|(face, _)| face.clone())
                .or_else(|| frame.last_known.as_deref().cloned())
                .or_else(|| {
                    tx.game
                        .objects
                        .iter()
                        .find(|o| o.id == frame.source)
                        .map(|o| o.front.clone())
                }),
            controller: if kind == Change::Damage {
                departed
                    .map(|(_, player)| *player)
                    .or(frame.last_controller)
                    .unwrap_or(frame.controller)
            } else {
                frame.controller
            },
            target,
            kind,
            amount,
            combat: false,
        }
    }

    fn distribute(&self, tx: &mut Tx, effect: &Effect) -> Result<()> {
        let frame = self.frame;
        let (kind, first, shares) = match effect {
            Effect::Distribute { kind } => {
                if frame.distribution.len() != frame.targets.len() {
                    return Err(unsupported("601.2d", "missingDivision"));
                }
                (*kind, 0, &frame.distribution)
            }
            Effect::GroupDistribution {
                kind,
                first,
                amount,
                shares,
            } => {
                frame.validate_division(*first, *amount, shares)?;
                (*kind, *first, shares)
            }
            _ => {
                return Err(Stop::InvalidState {
                    reason: "divisionInstruction",
                })
            }
        };
        let mut batch = Vec::new();
        for (offset, &amount) in shares.iter().enumerate() {
            tx.spend()?;
            // Preserve the slot even if a previous target changed zones.
            if let Some(target) = self.get(&tx.game, &Subject::Target(first + offset))? {
                batch.push(self.adjustment(tx, target, kind, amount));
            }
        }
        changes::simultaneous(tx, batch)
    }

    fn run(&self, tx: &mut Tx, effects: &[Effect]) -> Result<()> {
        use Effect::*;
        for effect in effects {
            if tx.game.outcome.is_some() {
                break;
            }
            tx.spend()?;
            let actor = self.frame.controller;
            match effect {
                AdvanceSpeed {} => traits23::advance_speed(tx, actor)?,
                SolveCase {} => traits23::solve(tx, self.frame.source)?,
                Price23 { instruction } => price23::resolve(tx, self.frame, instruction)?,
                Origin23 { instruction } => origin23::resolve(tx, self.frame, *instruction)?,
                Active23 { instruction } => active23::resolve(tx, self.frame, instruction)?,
                Teams26 { instruction } => instruction.apply(tx, self.frame)?,
                DrawGame {} => variants::draw_local(tx, actor)?,
                Deploy {} => {
                    if !seats26::emperor(&tx.game)
                        || self.frame.spell
                        || self.frame.target_kind != TargetKind::Teammate
                        || self.frame.targets.len() != 1
                    {
                        return Err(unsupported("804.2", "deployFrame"));
                    }
                    if let (Some(Target::Player(p)), Some(id)) = (
                        self.get(&tx.game, &Subject::Target(0))?,
                        self.object(&tx.game, &Subject::Source)?,
                    ) {
                        modify(tx, id, Modification::Control(p))?;
                        tx.emit(
                            &["804.2", "809.3b"],
                            "deployed",
                            json!({"object":id,"player":p}),
                        );
                    }
                }
                Lib22 { instruction } => lib22::apply(tx, self.frame, instruction)?,
                Links23 { instruction } => links23::resolve(tx, self.frame, instruction)?,
                Mill { subject, count } => {
                    if let Some(Target::Player(p)) = self.get(&tx.game, subject)? {
                        let change = self.adjustment(
                            tx,
                            Target::Player(p),
                            super::Change::Mill,
                            u64::from(*count),
                        );
                        changes::apply(tx, change)?;
                    }
                }
                Status22 { instruction } => status22::apply(tx, self.frame, instruction)?,
                Identity22 { instruction } => identity22::apply(tx, self.frame, instruction)?,
                Choices22 { instruction } => {
                    choices22::apply(tx, self.frame, instruction, |tx, branch| {
                        self.run(tx, branch)
                    })?
                }
                CounterAbility { index, source } => {
                    let ability = tx
                        .game
                        .stack
                        .get(*index)
                        .filter(|f| !f.spell)
                        .map(|f| f.source);
                    let removed = crate::judge_stage22::take_ability(
                        &mut tx.game.stack,
                        *index,
                        *source,
                        ability,
                    )
                    .ok_or_else(|| illegal("701.6a", "missingAbility"))?;
                    tx.emit(
                        &["701.6a", "701.6b"],
                        "counteredAbility",
                        json!({"index":index,"source":source,"controller":removed.controller}),
                    );
                }
                Retarget { instruction } => retarget::apply(tx, self.frame, instruction)?,
                PermitCast {
                    subject,
                    flash,
                    this_turn,
                } => {
                    if let Some(id) = self.object(&tx.game, subject)? {
                        modes::grant(tx, actor, id, *flash, *this_turn)?;
                    }
                }
                LinkedExile { slot, subject } => {
                    let id = self.object(&tx.game, subject)?;
                    triggers::linked_exile(tx, self.frame, *slot, id)?;
                }
                LinkedReturnToHand { slot } => triggers::linked_return(tx, self.frame, *slot)?,
                ReflexiveSacrifice {
                    subject,
                    target,
                    effects,
                } => {
                    let id = self.object(&tx.game, subject)?;
                    triggers::reflexive_sacrifice(tx, self.frame, id, *target, effects)?;
                }
                Change {
                    subject,
                    kind,
                    amount,
                } => {
                    if let Some(target) = self.get(&tx.game, subject)? {
                        changes::apply(tx, self.adjustment(tx, target, *kind, *amount))?;
                    }
                }
                Distribute { .. } | GroupDistribution { .. } => {
                    self.distribute(tx, effect)?;
                }
                Fight { first, second } => {
                    if let (Some(a), Some(b)) = (
                        self.object(&tx.game, first)?,
                        self.object(&tx.game, second)?,
                    ) {
                        permanents::fight(tx, self.frame.controller, (a, b))?;
                    }
                }
                Copy {
                    subject,
                    from,
                    exceptions,
                } => {
                    if let (Some(id), Some(original)) = (
                        self.object(&tx.game, subject)?,
                        self.object(&tx.game, from)?,
                    ) {
                        if (id != original || exceptions.is_some())
                            && tx.game.object(original)?.zone == Zone::Battlefield
                            && tx.game.object(id)?.zone == Zone::Battlefield
                        {
                            let mut face = layers::copiable(&tx.game, original)?;
                            if let Some(exceptions) = exceptions {
                                exceptions.apply(tx, id, &mut face)?;
                            }
                            permanents::modify(tx, id, Modification::Copy(Box::new(face)))?;
                        }
                    }
                }
                Blink { subject } => {
                    if let Some(id) = self.object(&tx.game, subject)? {
                        if tx.game.object(id)?.zone == Zone::Battlefield {
                            let ids = zones::relocate_many(
                                tx,
                                Movement {
                                    id,
                                    zone: Zone::Exile,
                                    player: actor,
                                    bottom: false,
                                },
                            )?;
                            zones::follow(tx, &ids, Zone::Battlefield, None)?;
                        }
                    }
                }
                Move {
                    subject: Subject::Related,
                    zone,
                } if !self.frame.related_components.is_empty() => {
                    let mut ids: Vec<_> = self.frame.related.into_iter().collect();
                    ids.extend_from_slice(&self.frame.related_components);
                    zones::follow(tx, &ids, *zone, Some(actor))?;
                }
                Move { subject, .. }
                | Destroy { subject }
                | Sacrifice { subject, .. }
                | Counter { subject }
                | Tap { subject }
                | Untap { subject }
                | Transform { subject }
                | Modify { subject, .. } => {
                    if let Some(id) = self.object(&tx.game, subject)? {
                        permanents::apply(tx, self.frame, id, effect)?;
                    }
                }
                Mana { subject, .. }
                | Token { subject, .. }
                | Discard { subject, .. }
                | Scry { subject, .. }
                | Surveil { subject, .. }
                | ExtraTurn { subject }
                | Win { subject }
                | Lose { subject } => {
                    if let Some(Target::Player(p)) = self.get(&tx.game, subject)? {
                        player_effect(tx, p, effect)?;
                    }
                }
                Skip { step } => {
                    tx.game.skip_steps.push(*step);
                    tx.emit(&["614.10"], "skipScheduled", json!({"step":step}));
                }
                Optional { effects } => {
                    if let [Mill { subject, count }] = effects.as_slice() {
                        let Some(Target::Player(p)) = self.get(&tx.game, subject)? else {
                            continue;
                        };
                        if !lib22::can_choose(&tx.game, p, *count) {
                            continue;
                        }
                    }
                    if tx.choose(actor, "608.2d", vec![json!(false), json!(true)])? == 1 {
                        self.run(tx, effects)?;
                    }
                }
                Schedule { instruction } => triggers::schedule(tx, self.frame, instruction)?,
                Shield { instruction } => shields::create(tx, self.frame, instruction)?,
                Action { instruction } => actions::apply(tx, self.frame, instruction)?,
                Attach { item, host } => {
                    if let (Some(attachment), Some(recipient)) =
                        (self.object(&tx.game, item)?, self.get(&tx.game, host)?)
                    {
                        attachments::attach(tx, attachment, (&recipient).into())?;
                    }
                }
                Equip { .. } => {
                    if self.frame.spell
                        || self.frame.source == 0
                        || !matches!(self.frame.effects.as_slice(), [Equip { .. }])
                    {
                        return Err(unsupported("702.6a", "notEquipActivation"));
                    }
                    if let Some(id) = self.object(&tx.game, &Subject::Target(0))? {
                        attachments::attach(tx, self.frame.source, attachments::Host::Object(id))?;
                    }
                }
                Detach { item } => {
                    if let Some(id) = self.object(&tx.game, item)? {
                        let before = layers::evaluate(&tx.game)?;
                        attachments::detach(tx, &before, id, "701.3d")?;
                    }
                }
                Special { instruction } => keywords::apply(tx, self.frame, instruction)?,
                Resource22 { instruction } => {
                    let mark = tx.disclosures.len();
                    if let Some(branch) = resource22::apply(tx, self.frame, instruction)? {
                        self.run(tx, branch)?;
                    }
                    tx.disclosures.truncate(mark);
                }
                Random { instruction } => random::apply(tx, self.frame, instruction)?,
                Variant22 { instruction } => variant22::apply(tx, self.frame, instruction)?,
                Formats26 { instruction } => formats26::apply(tx, self.frame, instruction)?,
                Hidden22 { instruction } => hidden22::apply(tx, self.frame, instruction)?,
                Perform { instruction } => {
                    if let Some(branch) = mechanics::perform(tx, self.frame, instruction)? {
                        self.run(tx, branch)?;
                    }
                }
                Unsupported { rule } => {
                    // In a private snapshot this can be opaque, unexecuted
                    // text. Only a known ID can become a ruling citation.
                    if !super::super::cr::known_rule(rule) {
                        return Err(Stop::InvalidRequest {
                            reason: "unknownRule",
                        });
                    }
                    return Err(unsupported(rule, "declaredUnsupportedEffect"));
                }
            }
        }
        Ok(())
    }
}

fn player_effect(tx: &mut Tx, p: Seat, effect: &Effect) -> Result<()> {
    use Effect::*;
    match effect {
        Mana { lane, amount, .. } => {
            let pool = tx
                .game
                .player_mut(p)?
                .mana
                .get_mut(usize::from(*lane))
                .ok_or_else(|| illegal("106.1b", "manaType"))?;
            *pool = pool.checked_add(*amount).ok_or_else(capacity)?;
            tx.emit(
                &["106.4"],
                "manaAdded",
                json!({"player":p,"lane":lane,"amount":amount}),
            );
        }
        Token { face, count, .. } => zones::create_batch(tx, p, face.as_ref().clone(), *count)?,
        Discard { count, .. } | Scry { count, .. } | Surveil { count, .. } => {
            cards::apply(tx, p, usize::from(*count), effect)?;
        }
        ExtraTurn { .. } => {
            tx.game.extra_turns.insert(0, p);
            tx.emit(&["500.7"], "extraTurn", json!({"player":p}));
        }
        Win { .. } => variants::win(tx, p)?,
        Lose { .. } => {
            if !tx.game.pool_has(p, |player| player.cant_lose)? {
                tx.emit(&["104.3e"], "lose", json!({"player":p}));
                variants::leave(tx, &[p])?;
            }
        }
        _ => return Err(unsupported("608.2c", "playerEffect")),
    }
    Ok(())
}

pub(super) fn continue_branch(tx: &mut Tx, frame: &Frame, effects: &[Effect]) -> Result<()> {
    Resolution { frame }.run(tx, effects)
}

pub(super) fn resolve(tx: &mut Tx, frame: &Frame) -> Result<()> {
    if let Some(trigger) = &frame.cast23 {
        return cast23::resolve(tx, frame, trigger);
    }
    if let Some(condition) = &frame.condition {
        if !triggers::matches(&tx.game, condition, frame.controller)? {
            tx.emit(
                &["603.4", "608.2a"],
                "conditionFailed",
                json!({"source":frame.source}),
            );
            return Ok(());
        }
    }
    let mut targets = Vec::with_capacity(frame.targets.len());
    for i in 0..frame.targets.len() {
        tx.spend()?;
        targets.push(subject(&tx.game, frame, &Subject::Target(i))?);
    }
    if !targets.is_empty() && targets.iter().all(Option::is_none) {
        return Ok(());
    }
    let mut resolving = frame.clone();
    resolving.resolved_targets = Some(ResolutionState {
        targets,
        ..ResolutionState::default()
    });
    if let Some(pending) = &resolving.counter23 {
        counter23::resolve(tx, &resolving, pending)?;
    }
    if let Some(pending) = &frame.battle23 {
        pending.resolve(tx, &resolving)?;
    }
    Resolution { frame: &resolving }.run(tx, &resolving.effects)
}
