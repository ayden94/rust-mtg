use super::*;

fn band(a: &Attack) -> Option<u16> {
    a.battle23.as_ref()?.band
}

fn banding(o: &Object) -> bool {
    o.front.battle23.iter().any(|k| matches!(k, Trait::Banding))
}

fn shared(group: &[&Object], forming: bool) -> bool {
    group.iter().any(|o| {
        o.front.battle23.iter().any(|k| {
            let Trait::BandsWithOther(subtype) = k else {
                return false;
            };
            let matches = |other: &&Object| other.front.subtypes.contains(subtype);
            if forming {
                group.iter().all(matches)
            } else {
                matches(o) && group.iter().any(|other| other.id != o.id && matches(other))
            }
        })
    })
}

pub(in crate::protocol::game) fn chooser(group: &[&Object]) -> Option<Seat> {
    if group.iter().any(|o| banding(o)) || shared(group, false) {
        group.first()?.controller
    } else {
        None
    }
}

pub(in crate::protocol::game) fn form_bands(
    tx: &mut Tx,
    attacks: &[Attack],
    field: &[Object],
) -> Result<()> {
    let mut bands = BTreeMap::new();
    for a in attacks {
        let Some(key) = band(a) else { continue };
        let source = field
            .iter()
            .find(|o| o.id == a.attacker)
            .ok_or_else(|| illegal("508.1a", "missingAttacker"))?;
        let (target, group) = bands.entry(key).or_insert((&a.defender, Vec::new()));
        if *target != &a.defender {
            return Err(illegal("702.22d", "differentDefenders"));
        }
        group.push(source);
    }
    for (key, (_, group)) in bands {
        let n = group.iter().filter(|o| banding(o)).count();
        if !kernel::band(group.len(), n) && !shared(&group, true) {
            return Err(illegal("702.22c", "bandComposition"));
        }
        tx.emit(
            &["702.22c", "702.22d"],
            "band",
            json!({"band":key,"members":group.len()}),
        );
    }
    Ok(())
}

pub(in crate::protocol::game) fn enlist(
    tx: &mut Tx,
    attacks: &[Attack],
    field: &[Object],
) -> Result<()> {
    let mut enlisted = BTreeSet::new();
    for a in attacks {
        let Some(options) = &a.battle23 else { continue };
        let source = field
            .iter()
            .find(|o| o.id == a.attacker)
            .ok_or_else(|| illegal("508.1a", "missingAttacker"))?;
        if options.enlist.len()
            > source
                .front
                .battle23
                .iter()
                .filter(|k| matches!(k, Trait::Enlist))
                .count()
        {
            return Err(illegal("702.154d", "enlistCount"));
        }
        for &id in &options.enlist {
            tx.spend()?;
            let recruit = field
                .iter()
                .find(|o| {
                    o.id == id
                        && o.controller == source.controller
                        && o.front.types.contains(&Kind::Creature)
                        && casting::check_tap(o).is_ok()
                        && !attacks.iter().any(|other| other.attacker == id)
                        && enlisted.insert(id)
                })
                .ok_or_else(|| illegal("702.154a", "ineligibleRecruit"))?;
            effects::set_tapped(tx, recruit, true)?;
            queue(tx, source, Pending::Enlist(id, recruit.front.power))?;
        }
    }
    Ok(())
}

pub(in crate::protocol::game) fn expand(tx: &mut Tx, mut blocks: Vec<Block>) -> Result<Vec<Block>> {
    let groups: BTreeMap<_, _> = tx
        .game
        .combat
        .attacks
        .iter()
        .filter_map(|a| Some((a.attacker, band(a)?)))
        .collect();
    let mut edges: BTreeSet<_> = blocks.iter().map(|b| (b.blocker, b.attacker)).collect();
    for index in 0..blocks.len() {
        let Block { attacker, blocker } = blocks[index];
        let Some(key) = groups.get(&attacker) else {
            continue;
        };
        for (&member, other) in &groups {
            tx.spend()?;
            if other == key && edges.insert((blocker, member)) {
                blocks.push(Block {
                    attacker: member,
                    blocker,
                });
                tx.emit(
                    &["702.22h"],
                    "bandBlocked",
                    json!({"attacker":member,"blocker":blocker}),
                );
            }
        }
    }
    Ok(blocks)
}

pub(in crate::protocol::game) fn attack(tx: &mut Tx, field: &[Object]) -> Result<()> {
    let attacks = tx.game.combat.attacks.clone();
    let controllers: BTreeMap<_, _> = field.iter().map(|o| (o.id, o.controller)).collect();
    let mut opponents = BTreeMap::<Seat, BTreeSet<Seat>>::new();
    for a in &attacks {
        if let (Some(&Some(actor)), Target::Player(p)) = (controllers.get(&a.attacker), &a.defender)
        {
            opponents.entry(actor).or_default().insert(*p);
        }
    }
    let powers: BTreeMap<_, _> = field.iter().map(|o| (o.id, o.front.power)).collect();
    let strongest = attacks.iter().filter_map(|a| powers.get(&a.attacker)).max();
    for source in field {
        let Some(actor) = source.controller.filter(|&p| tx.game.active_player(p)) else {
            continue;
        };
        let attack = attacks.iter().find(|a| a.attacker == source.id);
        if attack.is_some()
            && source
                .front
                .abilities
                .iter()
                .any(|a| matches!(a.battle23, Some(Activation::Boast)))
        {
            tx.game.object_mut(source.id)?.status.battle23.attacked = Some(tx.game.turn);
        }
        for k in &source.front.battle23 {
            tx.spend()?;
            if let ([solo], Trait::Exalted) = (attacks.as_slice(), k) {
                if controllers.get(&solo.attacker) == Some(&Some(actor)) {
                    queue(tx, source, Pending::Exalted(solo.attacker))?;
                }
            }
            let Some(a) = attack else { continue };
            let defender = match a.defender {
                Target::Player(p) => p,
                Target::Object(_) => *tx
                    .game
                    .combat
                    .defenders
                    .get(&source.id)
                    .ok_or(Stop::InvalidState { reason: "defender" })?,
            };
            let pending = match *k {
                Trait::Provoke => Pending::Provoke(defender),
                Trait::BattleCry => Pending::BattleCry,
                Trait::Annihilator(n) => Pending::Annihilator(defender, n),
                Trait::Decayed => Pending::Decayed,
                Trait::Dethrone
                    if matches!(a.defender, Target::Player(_))
                        && tx.game.apnap().into_iter().all(|seat| {
                            !range::in_range(&tx.game, actor, seat)
                                || tx.game.players[usize::from(seat)].life
                                    <= tx.game.players[usize::from(defender)].life
                        }) =>
                {
                    Pending::Dethrone
                }
                Trait::Melee => Pending::Melee(
                    u8::try_from(opponents.get(&actor).map_or(0, BTreeSet::len))
                        .map_err(|_| capacity())?,
                ),
                Trait::Mentor => Pending::Mentor,
                Trait::Myriad => {
                    Pending::Myriad(defender, Box::new(layers::copiable(&tx.game, source.id)?))
                }
                Trait::Training if strongest.is_some_and(|&p| p > source.front.power) => {
                    Pending::Training
                }
                Trait::Mobilize(n) => Pending::Mobilize(n),
                Trait::Firebending(n) => Pending::Firebending(n),
                _ => continue,
            };
            queue(tx, source, pending)?;
        }
    }
    Ok(())
}

pub(in crate::protocol::game) fn blocks(tx: &mut Tx, field: &[Object]) -> Result<()> {
    let combat = tx.game.combat.clone();
    for o in field {
        let attack = combat.attacks.iter().find(|a| a.attacker == o.id);
        let blocked = combat.blocked.contains(&o.id);
        let blocking = combat.blocks.iter().any(|b| b.blocker == o.id);
        for k in &o.front.battle23 {
            tx.spend()?;
            if let Trait::Bushido(n) = k {
                if blocked || blocking {
                    queue(tx, o, Pending::Bushido(*n))?;
                }
            }
            let Some(a) = attack else { continue };
            match *k {
                Trait::Frenzy(n) if !blocked => queue(tx, o, Pending::Frenzy(n))?,
                Trait::Afflict(n) if blocked => {
                    let seat = match a.defender {
                        Target::Player(p) => p,
                        Target::Object(_) => *combat
                            .defenders
                            .get(&o.id)
                            .ok_or_else(|| unsupported("506.4c", "formerDefendingPlayer"))?,
                    };
                    queue(tx, o, Pending::Afflict(seat, n))?;
                }
                Trait::Rampage(n) if blocked => queue(tx, o, Pending::Rampage(n))?,
                Trait::Flanking => {
                    for b in combat.blocks.iter().filter(|b| b.attacker == o.id) {
                        if field.iter().any(|other| {
                            other.id == b.blocker
                                && !other
                                    .front
                                    .battle23
                                    .iter()
                                    .any(|k| matches!(k, Trait::Flanking))
                        }) {
                            queue(tx, o, Pending::Flanking(b.blocker))?;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}
