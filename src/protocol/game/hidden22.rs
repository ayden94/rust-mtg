use super::*;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    Manifest,
    Cloak,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct ManaCost {
    pub required: Mana,
    pub generic: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Cards {
    Top(u16),
    Card(Subject),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Manifest {
        subject: Subject,
        cards: Cards,
    },
    Cloak {
        subject: Subject,
        cards: Cards,
    },
    ManifestDread {
        subject: Subject,
    },
    Discover {
        subject: Subject,
        limit: u64,
        #[serde(default)]
        permutation: Vec<usize>,
        #[serde(default)]
        proposal: Box<Proposal>,
    },
    TurnFaceUp {
        subject: Subject,
    },
    Ward {
        stack_key: Id,
    },
}

fn library(game: &Game, player: Seat) -> impl Iterator<Item = Id> + '_ {
    game.objects
        .iter()
        .filter(move |o| o.zone == Zone::Library && o.owner == player)
        .map(|o| o.id)
}

fn conceal(tx: &mut Tx, player: Seat, id: Id, origin: Origin) -> Result<bool> {
    let card = tx.game.object(id)?;
    if card.token || matches!(card.zone, Zone::Stack | Zone::Battlefield) {
        return Err(unsupported("708.3", "concealSource"));
    }
    if tx.game.player(player)?.cant_enter_face_down {
        tx.emit(
            &[if origin == Origin::Cloak {
                "701.58f"
            } else {
                "701.40f"
            }],
            "faceDownEntryPrevented",
            json!({"player":player}),
        );
        return Ok(false);
    }
    let fresh = zones::relocate_as(
        tx,
        Movement {
            id,
            zone: Zone::Battlefield,
            player,
            bottom: false,
        },
        Some(origin),
    )?;
    tx.emit(
        &[
            if origin == Origin::Cloak {
                "701.58a"
            } else {
                "701.40a"
            },
            "708.3",
        ],
        "enteredFaceDown",
        json!({"object":fresh,"origin":origin,"player":player}),
    );
    Ok(true)
}

pub(super) fn observe(tx: &mut Tx, event: Signal, actor: Seat, related: Option<Id>) -> Result<()> {
    let field = layers::evaluate(&tx.game)?;
    settle::observe(
        tx,
        &field,
        Occurrence {
            event,
            actor,
            related,
            object: if event == Signal::TurnedFaceUp {
                related
            } else {
                None
            },
        },
    )
}

fn move_to(tx: &mut Tx, player: Seat, id: Id, zone: Zone) -> Result<Id> {
    zones::relocate(
        tx,
        Movement {
            id,
            zone,
            player,
            bottom: zone == Zone::Library,
        },
    )
}

fn dread(tx: &mut Tx, player: Seat) -> Result<()> {
    let mut seen: Vec<_> = library(&tx.game, player).take(2).collect();
    tx.irreversible |= !seen.is_empty();
    if !seen.is_empty() {
        let mark = tx.disclosures.len();
        tx.disclosures
            .extend(seen.iter().map(|&id| (id, Some(player))));
        tx.emit(
            &["701.62a", "701.20e"],
            "lookTop",
            json!({"viewer":player,"objects":seen}),
        );
        let pick = tx.choose(
            player,
            "701.62a",
            seen.iter().map(|id| json!({"manifest":id})).collect(),
        )?;
        if conceal(tx, player, seen[pick], Origin::Manifest)? {
            seen.remove(pick);
        }
        while !seen.is_empty() {
            let pick = tx.choose(
                player,
                "404.3",
                seen.iter().map(|id| json!({"graveyard":id})).collect(),
            )?;
            move_to(tx, player, seen.remove(pick), Zone::Graveyard)?;
        }
        tx.disclosures.truncate(mark);
    }
    tx.emit(&["701.62b"], "manifestedDread", json!({"player":player}));
    observe(tx, Signal::ManifestedDread, player, None)
}

fn discover(
    tx: &mut Tx,
    player: Seat,
    limit: u64,
    permutation: &[usize],
    proposal: &Proposal,
) -> Result<()> {
    let mut remainder = Vec::new();
    let mut discovered = None;
    while let Some(id) = {
        let top = library(&tx.game, player).next();
        top
    } {
        if tx.game.object(id)?.token {
            return Err(unsupported("111.8", "tokenInLibrary"));
        }
        let exile = move_to(tx, player, id, Zone::Exile)?;
        let face = definitions::inspect(&tx.game, exile)?;
        discovered = (face.mana_value <= limit).then_some(exile);
        if crate::judge_hidden22::discover_hit(
            face.types.contains(&Kind::Land),
            face.mana_value,
            limit,
        ) {
            let mut options = vec![json!({"hand":exile})];
            if !tx.game.player(player)?.cant_cast {
                options.push(json!({"cast":exile}));
            }
            let pick = tx.choose(player, "701.57a", options)?;
            discovered = Some(if pick == 0 {
                move_to(tx, player, exile, Zone::Hand)?
            } else {
                casting::cast_in_window(
                    tx,
                    player,
                    exile,
                    proposal.clone(),
                    casting::Window::Discover(limit),
                )?;
                tx.game.stack[0].source
            });
            break;
        }
        remainder.push(exile);
    }
    let order = if remainder.len() == 1 && permutation.is_empty() {
        &[0][..]
    } else {
        permutation
    };
    if order.len() != remainder.len() {
        return Err(illegal("701.57a", "remainderPermutation"));
    }
    let mut inverse = vec![0; remainder.len()];
    for (to, &from) in order.iter().enumerate() {
        tx.spend()?;
        *inverse
            .get_mut(from)
            .ok_or_else(|| illegal("701.57a", "remainderPermutation"))? = to;
    }
    if !crate::judge_keywords::inverse_of(order, &inverse)
        || !crate::judge_keywords::inverse_of(&inverse, order)
    {
        return Err(illegal("701.57a", "remainderPermutation"));
    }
    for &i in order {
        let fresh = move_to(tx, player, remainder[i], Zone::Library)?;
        if discovered == Some(remainder[i]) {
            discovered = Some(fresh);
        }
    }
    tx.emit(
        &["701.57b", "701.57c"],
        "discovered",
        json!({"player":player,"object":discovered}),
    );
    observe(tx, Signal::Discovered, player, discovered)
}

pub(super) fn apply(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    use Instruction::*;
    let subject = match instruction {
        Ward { stack_key } => return ward_resolution(tx, *stack_key),
        TurnFaceUp { subject } => {
            if let Some(Target::Object(id)) = effects::subject(&tx.game, frame, subject)? {
                effects::uncover(tx, id)?;
            }
            return Ok(());
        }
        Manifest { subject, .. }
        | Cloak { subject, .. }
        | ManifestDread { subject }
        | Discover { subject, .. } => subject,
    };
    let Some(Target::Player(player)) = effects::subject(&tx.game, frame, subject)? else {
        return Ok(());
    };
    match instruction {
        Manifest { cards, .. } | Cloak { cards, .. } => {
            let origin = if matches!(instruction, Cloak { .. }) {
                Origin::Cloak
            } else {
                Origin::Manifest
            };
            match cards {
                Cards::Top(n) => {
                    for _ in 0..*n {
                        tx.spend()?;
                        let Some(id) = library(&tx.game, player).next() else {
                            break;
                        };
                        if !conceal(tx, player, id, origin)? {
                            break;
                        }
                    }
                }
                Cards::Card(s) => {
                    if let Some(Target::Object(id)) = effects::subject(&tx.game, frame, s)? {
                        conceal(tx, player, id, origin)?;
                    }
                }
            }
            Ok(())
        }
        ManifestDread { .. } => dread(tx, player),
        Discover {
            limit,
            permutation,
            proposal,
            ..
        } => discover(tx, player, *limit, permutation, proposal),
        _ => unreachable!(),
    }
}

pub(super) fn ward_targets(tx: &mut Tx, frame: &mut Frame, old: &[Target]) -> Result<()> {
    if !frame
        .targets
        .iter()
        .any(|t| matches!(t, Target::Object(_)) && !old.contains(t))
    {
        return Ok(());
    }
    let field = layers::evaluate(&tx.game)?;
    for o in field {
        let t = Target::Object(o.id);
        if !frame.targets.contains(&t)
            || old.contains(&t)
            || !o.front.keywords.contains(&Keyword::WardTwo)
        {
            continue;
        }
        let controller = o.controller.ok_or(Stop::InvalidState {
            reason: "wardController",
        })?;
        if !tx.game.opponents(controller, frame.controller) {
            continue;
        }
        let key = if frame.spell {
            frame.source
        } else if let Some(key) = frame.ward_key {
            key
        } else {
            let key = tx.game.allocate()?;
            frame.ward_key = Some(key);
            key
        };
        let mut trigger = frame.clone();
        trigger.battle23 = None;
        trigger.revealed.clear();
        trigger.resources.clear();
        trigger.related_components.clear();
        trigger.announced_x = None;
        trigger.battle_trigger = o.front.types.contains(&Kind::Battle);
        trigger.pending_target = None;
        trigger.resolved_targets = None;
        trigger.target_kind = TargetKind::Any;
        trigger.ward_key = None;
        trigger.transform_epoch = None;
        trigger.condition = None;
        trigger.related = None;
        trigger.source = o.id;
        trigger.spell = false;
        trigger.controller = controller;
        trigger.targets.clear();
        trigger.distribution.clear();
        trigger.target_groups.clear();
        trigger.target_group_ids.clear();
        trigger.last_known = Some(Box::new(o.front));
        trigger.last_controller = Some(controller);
        trigger.last_monstrous_x = o.status.monstrous_count;
        trigger.effects = vec![Effect::Hidden22 {
            instruction: Box::new(Instruction::Ward { stack_key: key }),
        }];
        tx.game.waiting.push(trigger);
        tx.emit(
            &["702.21a"],
            "wardTriggered",
            json!({"source":o.id,"stackKey":key}),
        );
    }
    Ok(())
}

fn ward_resolution(tx: &mut Tx, key: Id) -> Result<()> {
    let Some(index) = tx
        .game
        .stack
        .iter()
        .position(|f| (f.spell && f.source == key) || f.ward_key == Some(key))
    else {
        return Ok(());
    };
    let player = tx.game.stack[index].controller;
    loop {
        tx.spend()?;
        let mana = tx.game.player(player)?.mana;
        let mut payments = vec![];
        for a in 0..6 {
            for b in a..6 {
                let mut payment = [0; 6];
                payment[a] += 1;
                payment[b] += 1;
                if let Some(left) = crate::progression::pay_exact(&[0; 6], &mana, &payment, 2) {
                    payments.push((payment, left));
                }
            }
        }
        let sources: Vec<_> = layers::evaluate(&tx.game)?
            .into_iter()
            .filter(|o| {
                o.controller == Some(player)
                    && (o.front.mana_lane.is_some()
                        || o.front.keywords.contains(&Keyword::SacrificeForColor))
                    && status22::can_activate(o).is_ok()
                    && casting::check_tap(o).is_ok()
            })
            .map(|o| o.id)
            .collect();
        let mut options = vec![json!({"counter":key})];
        options.extend(payments.iter().map(|(pay, _)| json!({"pay":pay})));
        options.extend(sources.iter().map(|id| json!({"mana":id})));
        let pick = tx.choose(player, "702.21a", options)?;
        if pick == 0 {
            if tx.game.stack.remove(index).spell {
                move_to(tx, player, key, Zone::Graveyard)?;
            }
            tx.emit(&["701.6a", "702.21a"], "countered", json!({"stackKey":key}));
        } else if pick <= payments.len() {
            tx.game.player_mut(player)?.mana = payments[pick - 1].1;
            tx.spent_red(player)?;
            tx.emit(
                &["702.21a"],
                "wardPaid",
                json!({"player":player,"payment":payments[pick-1].0}),
            );
        } else {
            casting::payment_mana(tx, player, sources[pick - 1 - payments.len()])?;
            continue;
        }
        return Ok(());
    }
}
