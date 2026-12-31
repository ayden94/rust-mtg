use super::*;
use observe::Triggered;

pub(in crate::protocol::game) fn cast(
    tx: &mut Tx,
    f: &Frame,
    (payment, choice): (&Mana, Option<usize>),
) -> Result<()> {
    let spell = tx.game.object_mut(f.source)?;
    let mut history = History::default();
    for profile in &spell.stack_face().counter23 {
        match profile {
            Profile::Sunburst => history.colors = kernel::colors(payment),
            Profile::Ravenous => history.x = f.announced_x.unwrap_or(0),
            Profile::Impending { alternative, .. } if choice == Some(*alternative) => {
                history.impending = Some(*alternative);
            }
            _ => {}
        }
    }
    spell.status.counter23 = history;
    let spent = payment
        .iter()
        .try_fold(0u64, |sum, n| sum.checked_add(*n))
        .ok_or_else(capacity)?;
    for o in layers::evaluate(&tx.game)? {
        if o.controller != Some(f.controller)
            || !observe::stats(&o).is_some_and(|(a, b)| kernel::increment(spent, a, b))
        {
            continue;
        }
        for profile in &o.front.counter23 {
            if matches!(profile, Profile::Increment) {
                tx.spend()?;
                Triggered {
                    pending: Pending::Increment(spent),
                    related: Some(f.source),
                    effects: Vec::new(),
                    rule: profile.rule(),
                }
                .enqueue(tx, &o)?;
            }
        }
    }
    Ok(())
}

fn damage(game: &Game, actor: Seat) -> Result<u64> {
    game.apnap()
        .into_iter()
        .filter(|&p| game.opponents(actor, p))
        .try_fold(0u64, |total, p| {
            total
                .checked_add(game.player(p)?.counter23)
                .ok_or_else(capacity)
        })
}

fn tribute(tx: &mut Tx, actor: Seat) -> Result<bool> {
    let opponents: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|&p| tx.game.opponents(actor, p))
        .collect();
    if opponents.is_empty() {
        return Ok(false);
    }
    let i = tx.choose(
        actor,
        "702.104a",
        opponents.iter().map(|p| json!(p)).collect(),
    )?;
    yes(tx, opponents[i], "702.104a")
}

pub(in crate::protocol::game) fn enter(tx: &mut Tx, id: Id) -> Result<()> {
    use Profile::*;
    let o = layers::evaluate(&tx.game)?
        .into_iter()
        .find(|o| o.id == id)
        .ok_or(Stop::InvalidState {
            reason: "counterEntrant",
        })?;
    let actor = o.controller.unwrap_or(o.owner);
    let h = &o.status.counter23;
    let mut read = false;
    for profile in &o.front.counter23 {
        tx.spend()?;
        let rule = profile.rule();
        let (kind, amount) = match profile {
            Echo { .. } => {
                tx.game.object_mut(id)?.status.counter23.echo_due = true;
                continue;
            }
            Fading { n } => (Change::Fade, *n),
            Vanishing { n } => (Change::Time, n.unwrap_or(0)),
            Impending { n, alternative } => {
                if h.impending != Some(*alternative) {
                    continue;
                }
                (Change::Time, *n)
            }
            Amplify { n } | Devour { n, .. } => {
                let count = super::selection::select(tx, &o, profile)?;
                if matches!(profile, Devour { .. }) {
                    let total = &mut tx.game.object_mut(id)?.status.counter23.devoured;
                    *total = total.checked_add(count).ok_or_else(capacity)?;
                }
                (Change::Plus, kernel::scale(*n, count).ok_or_else(capacity)?)
            }
            Modular { n } | Graft { n } => (Change::Plus, *n),
            Sunburst => {
                let creature = layers::copiable(&tx.game, id)?
                    .types
                    .contains(&Kind::Creature);
                (
                    if creature {
                        Change::Plus
                    } else {
                        Change::Charge
                    },
                    h.colors,
                )
            }
            Bloodthirst { n } => {
                let damage = damage(&tx.game, actor)?;
                (
                    Change::Plus,
                    if damage == 0 { 0 } else { n.unwrap_or(damage) },
                )
            }
            Unleash | Riot => {
                let accept = yes(tx, actor, rule)?;
                if !accept && matches!(profile, Riot) {
                    effects::modify(tx, id, Modification::Grant(Keyword::Haste))?;
                }
                (Change::Plus, u64::from(accept))
            }
            Tribute { n, .. } => {
                let paid = tribute(tx, actor)?;
                tx.game.object_mut(id)?.status.counter23.tribute.push(paid);
                (Change::Plus, if paid { *n } else { 0 })
            }
            ReadAhead { chapters } => {
                if read {
                    continue;
                }
                read = true;
                if chapters.is_empty() || !o.front.subtypes.iter().any(|s| s == "Saga") {
                    return Err(Stop::InvalidState {
                        reason: "readAheadChapters",
                    });
                }
                let choice = tx.choose(
                    actor,
                    rule,
                    (1..=chapters.len()).map(|i| json!(i)).collect(),
                )?;
                tx.game.object_mut(id)?.status.counter23.entered = Some(tx.game.turn);
                (
                    Change::Lore,
                    u64::try_from(choice + 1).map_err(|_| capacity())?,
                )
            }
            Ravenous => (Change::Plus, h.x),
            CumulativeUpkeep { .. }
            | Persist
            | Undying
            | Evolve
            | Fabricate { .. }
            | Backup { .. }
            | Increment => continue,
        };
        tx.emit(
            &[rule, "614.12"],
            "keywordEntry",
            json!({"object":id,"kind":kind,"amount":amount}),
        );
        place(tx, &o, (kind, amount))?;
    }
    Ok(())
}
