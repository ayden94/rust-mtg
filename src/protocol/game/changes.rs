use super::*;
use crate::judge_changes::remaining;
use std::collections::{BTreeMap, BTreeSet};

mod prevention;

struct Pending {
    change: Adjustment,
    used: BTreeSet<Id>,
    count: u64,
}

fn queue(work: &mut Vec<Pending>, mut change: Adjustment, used: BTreeSet<Id>) {
    let count = if change.kind == Change::Draw {
        let n = change.amount;
        change.amount = 1;
        n
    } else {
        1
    };
    if count != 0 && change.amount != 0 {
        work.push(Pending {
            change,
            used,
            count,
        });
    }
}

fn recipient(field: &[Object], target: &Target) -> Option<Seat> {
    match target {
        Target::Player(seat) => Some(*seat),
        Target::Object(id) => field
            .iter()
            .find(|o| o.id == *id)
            .map(|o| o.controller.unwrap_or(o.owner)),
    }
}

fn damageable(game: &Game, field: &[Object], target: &Target) -> bool {
    match target {
        Target::Player(seat) => game.live(*seat),
        Target::Object(id) => field.iter().any(|o| {
            o.id == *id
                && o.front
                    .types
                    .iter()
                    .any(|k| matches!(k, Kind::Creature | Kind::Planeswalker | Kind::Battle))
        }),
    }
}

fn permitted(game: &Game, field: &[Object], change: &Adjustment) -> Result<bool> {
    match (&change.target, change.kind) {
        (target, Change::Damage) => Ok(damageable(game, field, target)),
        (
            Target::Player(seat),
            Change::GainLife | Change::LoseLife | Change::Poison | Change::Draw | Change::Mill,
        ) => {
            let p = game.player(*seat)?;
            Ok(!p.lost
                && !(change.kind == Change::GainLife && p.cant_gain_life)
                && !(change.kind == Change::LoseLife && p.cant_lose_life)
                && !(change.kind == Change::Draw
                    && (p.cant_draw || p.draw_limit.is_some_and(|limit| p.draws >= limit))))
        }
        (Target::Object(id), Change::Time) => Ok(game
            .objects
            .iter()
            .any(|o| o.id == *id && matches!(o.zone, Zone::Battlefield | Zone::Exile))),
        (Target::Object(id), Change::Plus | Change::Minus | Change::Loyalty | Change::Defense) => {
            if let Some(o) = field.iter().find(|o| o.id == *id) {
                Ok(change.kind != Change::Minus || !o.status.cant_receive_minus)
            } else if game.objects.iter().any(|o| o.id == *id) {
                Err(unsupported("122.1", "nonbattlefieldCounters"))
            } else {
                Ok(false)
            }
        }
        _ => Err(unsupported("614.6", "changeRecipientType")),
    }
}

pub(super) fn apply(tx: &mut Tx, change: Adjustment) -> Result<()> {
    let mut work = Vec::new();
    queue(&mut work, change, BTreeSet::new());
    process(tx, work, None)
}

#[derive(Default)]
struct Lifelink {
    packets: Vec<Pending>,
    hits: Vec<(Adjustment, BTreeSet<Id>)>,
    by_source: BTreeMap<(Seat, Id), usize>,
    riders: prevention::Riders,
}

impl Lifelink {
    fn add(&mut self, gain: Adjustment, controller: Seat, used: &BTreeSet<Id>) -> Result<()> {
        if let Some(id) = gain.source {
            let index = *self
                .by_source
                .entry((controller, id))
                .or_insert(self.packets.len());
            if let Some(p) = self.packets.get_mut(index) {
                p.change.amount = p
                    .change
                    .amount
                    .checked_add(gain.amount)
                    .ok_or_else(capacity)?;
                p.used.extend(used);
                return Ok(());
            }
        }
        queue(&mut self.packets, gain, used.clone());
        Ok(())
    }
}

pub(super) fn simultaneous(tx: &mut Tx, mut events: Vec<Adjustment>) -> Result<()> {
    let mut lifelink = Lifelink::default();
    let mut histories = vec![BTreeSet::new(); events.len()];
    if events.len() > 1 {
        if tx.game.batch_choices && events.iter().all(|e| e.kind == Change::Damage) {
            prevention::resolve_batch(tx, &mut events, &mut histories, &mut lifelink.riders)?;
        } else if !tx.game.shields.is_empty() {
            prevention::allocate_batch(tx, &mut events, &mut lifelink.riders)?;
        }
    }
    // APNAP orders decisions, not the two results of an exchange. No
    // gain-life condition may observe the half-committed pair (701.12c).
    let outermost = tx.simultaneous_gains.is_none();
    if outermost {
        tx.simultaneous_gains = Some(Vec::new());
    }
    for (change, used) in events.into_iter().zip(histories) {
        tx.spend()?;
        let mut work = Vec::new();
        queue(&mut work, change, used);
        process(tx, work, Some(&mut lifelink))?;
    }
    // 120.4b precedes 120.4c for the whole event. Each hit was observed
    // with its final amount, before any of the hits changed life or counters.
    if !lifelink.hits.is_empty() {
        let field = layers::evaluate(&tx.game)?;
        for (hit, used) in std::mem::take(&mut lifelink.hits) {
            let mut work = Vec::new();
            damage_results(tx, &field, &hit, &used, &mut work, Some(&mut lifelink))?;
            process(tx, work, None)?;
        }
    }
    // CR 119.9–10: only now do we have one actual gain per damage source.
    lifelink.packets.reverse();
    process(tx, lifelink.packets, None)?;
    if outermost {
        let gains = tx.simultaneous_gains.take().unwrap_or_default();
        if !gains.is_empty() {
            let field = layers::evaluate(&tx.game)?;
            for gain in gains {
                settle::observe(tx, &field, gain)?;
            }
        }
    }
    lifelink.riders.finish(tx)
}

fn replacements(
    tx: &mut Tx,
    field: &[Object],
    change: &Adjustment,
    used: &BTreeSet<Id>,
) -> Result<Vec<usize>> {
    let mut eligible = Vec::new();
    for index in 0..tx.game.replacements.len() {
        tx.spend()?;
        let r = &tx.game.replacements[index];
        if r.kind == change.kind
            && !matches!(r.rewrite, Rewrite::DoubleDamageFrom(id) if change.source != Some(id))
            && !used.contains(&r.id)
            && r.target.as_ref().is_none_or(|t| t == &change.target)
            && r.source.is_none_or(|id| field.iter().any(|o| o.id == id))
            && !matches!(&r.rewrite, Rewrite::Redirect(t) if r.kind == Change::Damage && !damageable(&tx.game, field, t))
            && prevention::replacement_in_range(&tx.game, field, r, change)?
        {
            eligible.push(index);
        }
    }
    Ok(eligible)
}

fn rewrite(
    tx: &mut Tx,
    actor: Seat,
    index: usize,
    change: &mut Adjustment,
    used: &mut BTreeSet<Id>,
) -> Result<()> {
    let r = tx.game.replacements[index].clone();
    used.insert(r.id);
    if r.optional && tx.choose(actor, "616.1e", vec![json!(false), json!(true)])? == 0 {
        return Ok(());
    }
    if r.once {
        tx.game.replacements.remove(index);
    }
    let rule = match r.rewrite {
        Rewrite::DoubleDamageFrom(_) => "701.10g",
        Rewrite::Prevent | Rewrite::Reduce(_) if change.kind == Change::Damage => "615.6",
        _ => "614.6",
    };
    match r.rewrite {
        Rewrite::DoubleDamageFrom(_) => {
            change.amount = change.amount.checked_mul(2).ok_or_else(capacity)?
        }
        Rewrite::Prevent => change.amount = 0,
        Rewrite::Reduce(n) => change.amount = remaining(change.amount, n),
        Rewrite::Add(n) => change.amount = change.amount.checked_add(n).ok_or_else(capacity)?,
        Rewrite::Multiply(n) => {
            change.amount = change.amount.checked_mul(n).ok_or_else(capacity)?
        }
        Rewrite::Redirect(t) => change.target = t,
        Rewrite::Replace(kind) => change.kind = kind,
    }
    tx.emit(
        &[rule, "614.5", "616.1f"],
        "replacement",
        json!({
            "replacement":r.id,"kind":change.kind,"target":change.target,"amount":change.amount
        }),
    );
    Ok(())
}

fn process(tx: &mut Tx, work: Vec<Pending>, batch: Option<&mut Lifelink>) -> Result<()> {
    process_with_mill(tx, work, batch, None)
}

pub(super) fn mill(tx: &mut Tx, change: Adjustment, context: lib22::Mill<'_>) -> Result<()> {
    let mut work = Vec::new();
    queue(&mut work, change, BTreeSet::new());
    process_with_mill(tx, work, None, Some(context))
}

fn process_with_mill(
    tx: &mut Tx,
    mut work: Vec<Pending>,
    mut batch: Option<&mut Lifelink>,
    mut mill: Option<lib22::Mill<'_>>,
) -> Result<()> {
    let mut riders = prevention::Riders::default();
    while let Some(Pending {
        mut change,
        mut used,
        count,
    }) = work.pop().or_else(|| riders.next(tx))
    {
        // Include only the original packet, not damage generated by a later rewrite of its results.
        let mut lifelink = batch.take();
        // A replacement producing another event cannot lend its mill
        // reference to a later damage consequence or prevention rider.
        let reference = mill.take();
        tx.spend()?;
        if count > 1 {
            work.push(Pending {
                change: change.clone(),
                used: used.clone(),
                count: count - 1,
            });
        }
        let field = layers::evaluate(&tx.game)?;
        loop {
            if change.amount == 0 || !permitted(&tx.game, &field, &change)? {
                break;
            }
            let actor = recipient(&field, &change.target)
                .or_else(|| match change.target {
                    Target::Object(id) if change.kind == Change::Time => {
                        tx.game.object(id).ok().map(|o| o.owner)
                    }
                    _ => None,
                })
                .ok_or_else(|| unsupported("616.1", "missingAffectedPlayer"))?;
            let eligible = replacements(tx, &field, &change, &used)?;
            let shields = prevention::eligible(tx, &field, &change)?;
            let protected = prevention::protected(&tx.game, &field, &change)?;
            if eligible.is_empty() && shields.is_empty() && !protected {
                if let (Change::Mill, Target::Player(player)) = (change.kind, &change.target) {
                    lib22::commit_mill(tx, *player, change.amount, reference)?;
                    break;
                }
                commit(tx, &field, change, &used, &mut work, lifelink)?;
                break;
            }
            let options = eligible
                .iter()
                .map(|&i| json!(tx.game.replacements[i].id))
                .chain(shields.iter().map(|&i| json!(tx.game.shields[i].id)))
                .chain(protected.then(|| json!("protection")))
                .collect();
            let choice = tx.choose(actor, "616.1", options)?;
            if choice == eligible.len() + shields.len() {
                prevention::protect(tx, &mut change);
                break;
            }
            if choice >= eligible.len() {
                let index = shields[choice - eligible.len()];
                let pending = lifelink.as_mut().map_or(&mut riders, |b| &mut b.riders);
                prevention::apply(tx, actor, index, &mut change, 0, pending)?;
                continue;
            }
            rewrite(tx, actor, eligible[choice], &mut change, &mut used)?;
            if change.kind == Change::Draw && change.amount > 1 {
                queue(&mut work, change, used);
                break;
            }
        }
    }
    Ok(())
}

fn observe(
    tx: &mut Tx,
    field: &[Object],
    event: Signal,
    actor: Seat,
    object: Option<Id>,
    related: Option<Id>,
) -> Result<()> {
    settle::observe(
        tx,
        field,
        Occurrence {
            event,
            actor,
            object,
            related,
        },
    )
}

fn commit(
    tx: &mut Tx,
    field: &[Object],
    c: Adjustment,
    used: &BTreeSet<Id>,
    work: &mut Vec<Pending>,
    lifelink: Option<&mut Lifelink>,
) -> Result<()> {
    let n = c.amount;
    let rule = match (&c.target, c.kind) {
        (_, Change::Damage) => return damage(tx, field, &c, used, work, lifelink),
        (Target::Player(seat), Change::GainLife | Change::LoseLife) => {
            let p = tx.game.player_mut(*seat)?;
            let delta = if c.kind == Change::GainLife {
                i128::from(n)
            } else {
                -i128::from(n)
            };
            p.life = i64::try_from(i128::from(p.life) + delta).map_err(|_| capacity())?;
            if c.kind == Change::GainLife {
                if let Some(gains) = &mut tx.simultaneous_gains {
                    gains.push(Occurrence {
                        event: Signal::GainLife,
                        actor: *seat,
                        object: c.source,
                        related: None,
                    });
                } else {
                    observe(tx, field, Signal::GainLife, *seat, c.source, None)?;
                }
            }
            "119.3"
        }
        (Target::Player(seat), Change::Poison) => {
            let p = tx.game.player_mut(*seat)?;
            p.poison = p.poison.checked_add(n).ok_or_else(capacity)?;
            "122.1f"
        }
        (Target::Player(seat), Change::Draw) => {
            let top = tx
                .game
                .objects
                .iter()
                .find(|o| o.zone == Zone::Library && o.owner == *seat);
            if let Some(card) = top {
                let movement = Movement {
                    id: card.id,
                    zone: Zone::Hand,
                    player: *seat,
                    bottom: false,
                };
                let id = zones::relocate(tx, movement)?;
                let p = tx.game.player_mut(*seat)?;
                p.draws = p.draws.checked_add(1).ok_or_else(capacity)?;
                observe(tx, field, Signal::Draws, *seat, Some(id), Some(id))?;
                tx.emit(
                    &["121.1", "121.2"],
                    "draw",
                    json!({"player":seat,"object":id}),
                );
            } else {
                tx.game.player_mut(*seat)?.failed_draw = true;
                tx.emit(&["121.4"], "failedDraw", json!({"player":seat}));
            }
            return Ok(());
        }
        (Target::Object(id), kind) => {
            let s = &mut tx.game.object_mut(*id)?.status;
            let counter = match kind {
                Change::Plus => &mut s.plus,
                Change::Minus => &mut s.minus,
                Change::Loyalty => &mut s.loyalty,
                Change::Defense => &mut s.defense,
                Change::Time => &mut s.time,
                _ => return Err(unsupported("122.1", "counterType")),
            };
            *counter = counter.checked_add(n).ok_or_else(capacity)?;
            "122.1"
        }
        _ => return Err(unsupported("614.6", "changeRecipientType")),
    };
    tx.emit(
        &[rule],
        "change",
        json!({"kind":c.kind,"target":c.target,"amount":n}),
    );
    Ok(())
}

fn damage(
    tx: &mut Tx,
    field: &[Object],
    c: &Adjustment,
    used: &BTreeSet<Id>,
    work: &mut Vec<Pending>,
    lifelink: Option<&mut Lifelink>,
) -> Result<()> {
    let source = field.iter().find(|o| Some(o.id) == c.source);
    let controller = source.and_then(|o| o.controller).unwrap_or(c.controller);
    let related = match c.target {
        Target::Object(id) => Some(id),
        Target::Player(_) => None,
    };
    observe(tx, field, Signal::Damage, controller, c.source, related)?;
    if c.combat && matches!(c.target, Target::Player(_)) {
        if let Some(o) = source {
            variant22::hit(tx, controller, o);
        }
    }
    tx.emit(
        &["120.4b"],
        "damage",
        json!({"source":c.source,"target":c.target,"amount":c.amount,"combat":c.combat}),
    );
    if let Some(batch) = lifelink {
        batch.hits.push((c.clone(), used.clone()));
        return Ok(());
    }
    damage_results(tx, field, c, used, work, None)
}

fn damage_results(
    tx: &mut Tx,
    field: &[Object],
    c: &Adjustment,
    used: &BTreeSet<Id>,
    work: &mut Vec<Pending>,
    lifelink: Option<&mut Lifelink>,
) -> Result<()> {
    let source = field.iter().find(|o| Some(o.id) == c.source);
    let controller = source.and_then(|o| o.controller).unwrap_or(c.controller);
    let face = source.map(|o| &o.front).or(c.face.as_ref());
    let has = |keyword| face.is_some_and(|f| f.keywords.contains(&keyword));
    let mut consequence = |target, kind| {
        queue(
            work,
            Adjustment {
                target,
                kind,
                ..c.clone()
            },
            used.clone(),
        );
    };
    if has(Keyword::Lifelink) && tx.game.live(controller) {
        if let Some(batch) = lifelink {
            batch.add(
                Adjustment {
                    target: Target::Player(controller),
                    kind: Change::GainLife,
                    ..c.clone()
                },
                controller,
                used,
            )?;
        } else {
            consequence(Target::Player(controller), Change::GainLife);
        }
    }
    match c.target {
        Target::Player(seat) => {
            if c.combat && tx.game.variant == Variant::Commander {
                if let Some(o) = source.filter(|o| o.commander) {
                    let card = o
                        .status
                        .melded
                        .as_ref()
                        .filter(|m| m.commander)
                        .map_or(o.card, |m| m.card);
                    let tally = tx
                        .game
                        .player_mut(seat)?
                        .commander_damage
                        .entry(card)
                        .or_default();
                    *tally = tally.checked_add(c.amount).ok_or_else(capacity)?;
                    tx.emit(
                        &["903.10a"],
                        "commanderDamage",
                        json!({"card":card,"player":seat,"amount":c.amount}),
                    );
                }
            }
            consequence(
                c.target.clone(),
                if has(Keyword::Infect) {
                    Change::Poison
                } else {
                    Change::LoseLife
                },
            );
        }
        Target::Object(id) => {
            let o = field
                .iter()
                .find(|o| o.id == id)
                .ok_or_else(|| unsupported("120.1a", "damageRecipient"))?;
            let s = &mut tx.game.object_mut(id)?.status;
            if o.front.types.contains(&Kind::Planeswalker) {
                s.loyalty = remaining(s.loyalty, c.amount);
            }
            if o.front.types.contains(&Kind::Battle) {
                if s.defense > 0 && c.amount >= s.defense && defenders::siege(o) {
                    return Err(unsupported("310.12b", "siegeTransformedCast"));
                }
                s.defense = remaining(s.defense, c.amount);
            }
            s.deathtouch |= has(Keyword::Deathtouch);
            if o.front.types.contains(&Kind::Creature) {
                if has(Keyword::Infect) || has(Keyword::Wither) {
                    consequence(c.target.clone(), Change::Minus);
                } else {
                    s.damage = s.damage.checked_add(c.amount).ok_or_else(capacity)?;
                }
            }
        }
    }
    Ok(())
}
