use super::*;
use crate::judge_combat::{lethal_needed, strike_eligible};

struct Assignment<'a> {
    object: &'a Object,
    opponents: BTreeSet<Id>,
    defender: Option<Target>,
    over: Option<Seat>,
    loyalty: Option<(Id, u64)>,
    spills_over: bool,
    assigned: u64,
    spills: bool,
}

impl<'a> Assignment<'a> {
    fn new(object: &'a Object) -> Self {
        Self {
            object,
            opponents: BTreeSet::new(),
            defender: None,
            over: None,
            loyalty: None,
            spills_over: false,
            assigned: 0,
            spills: false,
        }
    }
}

pub(in crate::protocol::game) fn assign(tx: &mut Tx, actor: Seat, hits: Vec<Hit>) -> Result<()> {
    let first = tx.game.step == Step::FirstDamage;
    if (!first && tx.game.step != Step::CombatDamage)
        || tx.game.combat.assigned
        || actor != tx.game.active
    {
        return Err(illegal("510.1", "damageWindow"));
    }
    let field = layers::evaluate(&tx.game)?;
    let board: BTreeMap<_, _> = field
        .iter()
        .filter(|o| creature(o))
        .map(|o| (o.id, o))
        .collect();
    let mut sources = BTreeMap::new();
    let combat = tx.game.combat.clone();
    for a in &combat.attacks {
        tx.spend()?;
        let Some(&o) = board
            .get(&a.attacker)
            .filter(|o| o.controller.is_some_and(|p| tx.game.active_player(p)))
        else {
            continue;
        };
        let mut source = Assignment::new(o);
        let over = has(o, Keyword::TrampleOverPlaneswalkers);
        let seat = defender(&field, &a.defender)?;
        // A departed protector isn't a damage recipient. The attacked battle
        // itself remains in combat until removed under 506.4.
        let defender_valid = match seat {
            Some(s) => {
                tx.game.opponents(actor, s)
                    && combat.defenders.get(&o.id).is_none_or(|&old| old == s)
            }
            None => field.iter().any(|battle| {
                a.defender == Target::Object(battle.id)
                    && battle.front.types.contains(&Kind::Battle)
            }),
        };
        if !combat.attacking_nothing.contains(&o.id)
            && defender_valid
            && (!combat.blocked.contains(&o.id) || has(o, Keyword::Trample) || over)
        {
            source.defender = Some(a.defender.clone());
        }
        if let Target::Object(id) = a.defender {
            if over {
                if let Some(walker) = field.iter().find(|p| {
                    p.id == id
                        && p.front.types.contains(&Kind::Planeswalker)
                        && source.defender.is_some()
                }) {
                    source.over = walker.controller;
                    source.loyalty = Some((id, walker.status.loyalty));
                } else if combat.combat24_former_walkers.contains(&id) {
                    source.over = combat
                        .defenders
                        .get(&o.id)
                        .copied()
                        .filter(|&s| tx.game.live(s));
                } else if !field.iter().any(|p| p.id == id)
                    && !combat.attacking_nothing.contains(&o.id)
                {
                    return Err(unsupported("702.19e", "formerDefenderType"));
                }
            }
        }
        sources.insert(o.id, source);
    }
    for b in &combat.blocks {
        tx.spend()?;
        let Some(&blocker) = board.get(&b.blocker) else {
            continue;
        };
        let Some(attacker) = sources.get_mut(&b.attacker) else {
            continue;
        };
        if !blocker
            .controller
            .is_some_and(|s| tx.game.opponents(actor, s))
        {
            continue;
        }
        attacker.opponents.insert(blocker.id);
        if !has(attacker.object, Keyword::Trample)
            && !has(attacker.object, Keyword::TrampleOverPlaneswalkers)
        {
            attacker.defender = None;
        }
        sources
            .entry(blocker.id)
            .or_insert_with(|| Assignment::new(blocker))
            .opponents
            .insert(b.attacker);
    }
    // Normally populated on entry by turns::advance. Also support an input
    // snapshot starting at the first damage step before its turn action.
    if first && combat.first_strikers.is_empty() {
        tx.game.combat.first_strikers = sources
            .values()
            .filter(|s| has(s.object, Keyword::FirstStrike) || has(s.object, Keyword::DoubleStrike))
            .map(|s| s.object.id)
            .collect();
    }
    let first_group: BTreeSet<_> = tx.game.combat.first_strikers.iter().copied().collect();
    let mut received = BTreeMap::<Id, (u64, bool)>::new();
    let mut pairs = BTreeSet::new();
    let mut defending = false;
    for hit in &hits {
        tx.spend()?;
        let source = sources
            .get_mut(&hit.source)
            .ok_or_else(|| illegal("510.1", "notInCombat"))?;
        if tx.game.teams26.is_some() {
            let attacking = source
                .object
                .controller
                .is_some_and(|p| tx.game.active_player(p));
            if defending && attacking {
                return Err(illegal("805.10f", "assignmentOrder"));
            }
            defending |= !attacking;
        }
        let group: Vec<_> = source.opponents.iter().map(|id| board[id]).collect();
        if let Some(chooser) = battle23::chooser(&group) {
            if hit.chooser != Some(chooser) {
                return Err(illegal("702.22j", "bandDamageChooser"));
            }
            tx.emit(
                &["702.22j", "702.22k"],
                "bandAssignment",
                json!({"chooser":chooser,"source":hit.source}),
            );
        } else if hit.chooser.is_some() && hit.chooser != source.object.controller {
            return Err(illegal("510.1", "damageChooser"));
        }
        let victim_key = match hit.victim {
            Target::Player(s) => (false, u64::from(s)),
            Target::Object(id) => (true, id),
        };
        if hit.amount == 0 || !pairs.insert((hit.source, victim_key)) {
            return Err(illegal("510.1e", "duplicateOrZero"));
        }
        if matches!(hit.victim, Target::Object(id) if source.opponents.contains(&id)) {
            // A planeswalker creature may itself be blocking its attacker;
            // damage assigned to it as a blocker is not trample spillover.
        } else if matches!(hit.victim, Target::Player(s) if source.over == Some(s)) {
            source.spills = true;
            source.spills_over = true;
        } else if source.defender.as_ref() == Some(&hit.victim) {
            source.spills = true;
        } else {
            return Err(illegal("510.1", "illegalCombatVictim"));
        }
        source.assigned = source
            .assigned
            .checked_add(hit.amount)
            .ok_or_else(capacity)?;
        if let Target::Object(id) = hit.victim {
            let (amount, touch) = received.entry(id).or_default();
            *amount = crate::judge_combat24::credit(*amount, hit.amount);
            *touch |= has(source.object, Keyword::Deathtouch);
        }
    }
    for source in sources.values() {
        tx.spend()?;
        let eligible = strike_eligible(
            first,
            first_group.contains(&source.object.id),
            has(source.object, Keyword::DoubleStrike),
        );
        let has_victim =
            source.over.is_some() || source.defender.is_some() || !source.opponents.is_empty();
        let power = u64::try_from(source.object.front.power).unwrap_or(0);
        let power = if eligible && has_victim { power } else { 0 };
        if source.assigned != power {
            return Err(illegal("510.1a", "assignedPower"));
        }
        if source.spills {
            if source.spills_over
                && source
                    .loyalty
                    .is_some_and(|(id, loyalty)| received.get(&id).map_or(0, |r| r.0) < loyalty)
            {
                return Err(illegal("702.19c", "insufficientLoyaltyAssignment"));
            }
            for id in &source.opponents {
                tx.spend()?;
                let blocker = board[id];
                let (amount, touch) = received.get(id).copied().unwrap_or_default();
                if amount < lethal_needed(blocker.front.toughness, blocker.status.damage, touch) {
                    return Err(illegal("702.19b", "nonlethalTrample"));
                }
            }
        }
    }
    // A shared one-shot replacement across simultaneous packets needs an
    // affected-player choice; caller list order is not that choice.
    if hits.len() > 1
        && tx
            .game
            .replacements
            .iter()
            .any(|r| r.once && (!tx.game.batch_choices || r.kind != Change::Damage))
    {
        return Err(unsupported("616.1", "simultaneousOneShotReplacement"));
    }
    if tx.game.teams26.is_some() {
        tx.emit(
            &["805.10f"],
            "jointAssignment",
            json!({"primary":actor,"hits":hits.len()}),
        );
    }
    tx.emit(
        if sources
            .values()
            .any(|s| s.spills_over && s.loyalty.is_some())
        {
            &["510.1e", "510.2", "702.19c"]
        } else if sources.values().any(|s| s.spills_over) {
            &["510.1e", "510.2", "702.19e"]
        } else {
            &["510.1e", "510.2"]
        },
        "combatDamageAssigned",
        json!({"hits":hits.len(),"first":first}),
    );
    let mut events = Vec::with_capacity(hits.len());
    for hit in hits {
        tx.spend()?;
        let source = sources[&hit.source].object;
        events.push(Adjustment {
            kind: Change::Damage,
            combat: true,
            source: Some(source.id),
            face: Some(source.front.clone()),
            controller: source.controller.ok_or(Stop::InvalidState {
                reason: "combatController",
            })?,
            target: hit.victim,
            amount: hit.amount,
        });
    }
    changes::simultaneous(tx, events)?;
    tx.game.combat.assigned = true;
    Ok(())
}
