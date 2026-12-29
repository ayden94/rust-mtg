use super::*;

pub(super) fn perform(
    tx: &mut Tx,
    frame: &Frame,
    subject: &Subject,
    connive_count: Option<u16>,
) -> Result<()> {
    if connive_count == Some(0) {
        return Ok(());
    }
    let (id, actor) = match effects::subject(&tx.game, frame, subject)? {
        Some(Target::Object(id)) => {
            let Some(o) = layers::evaluate(&tx.game)?.into_iter().find(|o| o.id == id) else {
                return Ok(());
            };
            (id, o.controller)
        }
        None if matches!(subject, Subject::Source) && frame.source != 0 && !frame.spell => {
            (frame.source, frame.last_controller)
        }
        _ => return Ok(()),
    };
    let actor = actor.ok_or_else(|| unsupported("608.2h", "missingLastController"))?;
    if !tx.game.live(actor) {
        return Ok(());
    }
    match connive_count {
        Some(count) => connive(tx, frame, id, actor, count),
        None => explore(tx, frame, id, actor),
    }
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
        .map(|o| (o.id, o.front.types.contains(&Kind::Land)));
    if let Some((top, _)) = card {
        tx.irreversible = true;
        tx.emit(
            &["701.20a", "701.44a"],
            "reveal",
            json!({"player":player,"objects":[top]}),
        );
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
    tx.emit(
        &["701.44a", "701.44b", "701.44c"],
        "explore",
        json!({"player":player,"object":id}),
    );
    Ok(())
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
        .map(|o| (o.id, o.front.types.contains(&Kind::Land)))
        .collect();
    let mut discarded = Vec::new();
    let mut nonlands = 0u64;
    while !hand.is_empty() && discarded.len() < usize::from(count) {
        tx.spend()?;
        let options = hand.iter().map(|(card, _)| json!(card)).collect();
        let pick = tx.choose(player, "701.9b", options)?;
        let (card, land) = hand.remove(pick);
        discarded.push(card);
        if !land {
            nonlands = nonlands.checked_add(1).ok_or_else(capacity)?;
        }
    }
    for &old in discarded.iter().rev() {
        let new = move_card(tx, player, old, Zone::Graveyard)?;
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
    Ok(())
}
