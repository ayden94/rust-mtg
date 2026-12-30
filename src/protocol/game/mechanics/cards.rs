use super::*;

pub(super) fn perform(
    tx: &mut Tx,
    frame: &Frame,
    subjects: &[Subject],
    connive_count: Option<u16>,
) -> Result<()> {
    if connive_count == Some(0) {
        return Ok(());
    }
    let rule = if connive_count.is_some() {
        "701.50c"
    } else {
        "701.44d"
    };
    let mut pending = Vec::new();
    for subject in subjects {
        tx.spend()?;
        // A slot illegal at the start of resolution never participates.
        // A legal slot that moved later still denotes the retired permanent.
        let id = match effects::subject(&tx.game, frame, subject)? {
            Some(Target::Object(id)) => id,
            None => match subject {
                Subject::Source if !frame.spell && frame.source != 0 => frame.source,
                Subject::Object(id) => *id,
                Subject::Related => match frame.related {
                    Some(id) => id,
                    None => continue,
                },
                Subject::AmassedArmy => match frame
                    .resolved_targets
                    .as_ref()
                    .and_then(|r| r.amassed_army.get())
                {
                    Some(id) => id,
                    None => continue,
                },
                Subject::Target(i) => match frame
                    .resolved_targets
                    .as_ref()
                    .and_then(|r| r.targets.get(*i))
                {
                    Some(Some(Target::Object(id))) => *id,
                    _ => continue,
                },
                _ => continue,
            },
            _ => continue,
        };
        pending.push(id);
    }
    while !pending.is_empty() {
        let field = layers::evaluate(&tx.game)?;
        let order = tx.game.apnap();
        let mut groups = vec![Vec::new(); order.len()];
        for (index, &id) in pending.iter().enumerate() {
            tx.spend()?;
            let actor = if let Some(o) = field.iter().find(|o| o.id == id) {
                o.controller
            } else if let Some((_, seat)) = tx.departed.get(&id) {
                Some(*seat)
            } else if id == frame.source && !frame.spell {
                Some(
                    frame
                        .last_controller
                        .ok_or_else(|| unsupported("608.2h", "missingLastController"))?,
                )
            } else {
                None
            };
            if let Some(i) = order.iter().position(|&seat| Some(seat) == actor) {
                groups[i].push(index);
            }
        }
        let represented: Vec<_> = groups.iter().map(|g| !g.is_empty()).collect();
        let Some(actor) = crate::judge_exceptions22::first_controller(&order, &represented) else {
            break;
        };
        let i = order
            .iter()
            .position(|&seat| seat == actor)
            .ok_or(Stop::InvalidState {
                reason: "controllerOrder",
            })?;
        let options = groups[i]
            .iter()
            .map(|&index| json!(pending[index]))
            .collect();
        let pick = tx.choose(actor, rule, options)?;
        let id = pending.remove(groups[i][pick]);
        match connive_count {
            Some(count) => connive(tx, frame, id, actor, count)?,
            None => explore(tx, frame, id, actor)?,
        }
    }
    Ok(())
}

fn move_card(tx: &mut Tx, player: Seat, id: Id, zone: Zone) -> Result<Id> {
    zones::relocate(
        tx,
        Movement {
            id,
            zone,
            player,
            bottom: false,
        },
    )
}

fn explore(tx: &mut Tx, frame: &Frame, id: Id, player: Seat) -> Result<()> {
    let card = tx
        .game
        .objects
        .iter()
        .find(|o| o.owner == player && o.zone == Zone::Library && !o.token)
        .map(|o| o.id);
    let card = match card {
        Some(top) => Some((
            top,
            definitions::inspect(&tx.game, top)?
                .types
                .contains(&Kind::Land),
        )),
        None => None,
    };
    let mark = tx.disclosures.len();
    if let Some((top, _)) = card {
        tx.disclosures.push((top, None));
        tx.irreversible = true;
        tx.emit(
            &["701.20a", "701.44a"],
            "reveal",
            json!({"player":player,"objects":[top]}),
        );
        choices22::observe_reveal(tx, player, top)?;
    }
    if let Some((top, true)) = card {
        move_card(tx, player, top, Zone::Hand)?;
    } else {
        // Empty libraries take this branch too. A replacement of the
        // counter may move the revealed card; never move a new top instead.
        change(tx, frame, Target::Object(id), Change::Plus, 1)?;
        if let Some((top, false)) = card {
            if tx.game.objects.iter().any(|o| o.id == top) {
                let options = vec![json!({"top":top}), json!({"graveyard":top})];
                if tx.choose(player, "701.44a", options)? == 1 {
                    move_card(tx, player, top, Zone::Graveyard)?;
                }
            }
        }
    }
    tx.disclosures.truncate(mark);
    tx.emit(
        &["701.44a", "701.44b", "701.44c"],
        "explore",
        json!({"player":player,"object":id}),
    );
    completed(tx, Signal::Explores, player, Some(id))
}

fn connive(tx: &mut Tx, frame: &Frame, id: Id, player: Seat, count: u16) -> Result<()> {
    change(
        tx,
        frame,
        Target::Player(player),
        Change::Draw,
        u64::from(count),
    )?;
    // Use post-draw identities. The ordered picks simultaneously encode
    // the chosen subset and its top-first graveyard order (404.3).
    let mut hand: Vec<_> = tx
        .game
        .objects
        .iter()
        .filter(|o| o.owner == player && o.zone == Zone::Hand && !o.token)
        .map(|o| o.id)
        .collect();
    let mut discarded = Vec::new();
    let mut nonlands = 0u64;
    while !hand.is_empty() && discarded.len() < usize::from(count) {
        tx.spend()?;
        let options = hand.iter().map(|card| json!(card)).collect();
        let pick = tx.choose(player, "701.9b", options)?;
        let card = hand.remove(pick);
        let nonland = !definitions::inspect(&tx.game, card)?
            .types
            .contains(&Kind::Land);
        discarded.push((card, nonland));
    }
    for &(old, nonland) in discarded.iter().rev() {
        let (new, defined) = zones::discard(tx, player, old, None)?;
        if defined && nonland {
            nonlands = nonlands.checked_add(1).ok_or_else(capacity)?;
        }
        tx.emit(
            &["701.9a", "701.9b", "404.3"],
            "discard",
            json!({"player":player,"oldId":old,"newId":new,"count":1}),
        );
    }
    change(tx, frame, Target::Object(id), Change::Plus, nonlands)?;
    tx.emit(
        &["701.50a", "701.50b", "701.50d", "701.50f"],
        "connive",
        json!({"player":player,"object":id,"count":count,"nonlands":nonlands}),
    );
    completed(tx, Signal::Connives, player, Some(id))
}
