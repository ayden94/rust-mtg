use super::*;
use crate::judge_actions::wins_clash;

pub(super) fn fateseal(tx: &mut Tx, viewer: Seat, owner: Seat, count: usize) -> Result<()> {
    let slots: Vec<_> = tx
        .game
        .objects
        .iter()
        .enumerate()
        .filter_map(|(i, o)| (o.owner == owner && o.zone == Zone::Library).then_some(i))
        .collect();
    let n = count.min(slots.len());
    if n == 0 {
        return Ok(());
    }
    let seen: Vec<_> = slots[..n].iter().map(|&i| tx.game.objects[i].id).collect();
    tx.irreversible = true;
    tx.emit(
        &["701.29a", "701.20e"],
        "lookTop",
        json!({"viewer":viewer,"objects":seen}),
    );
    let (mut top, mut bottom) = (Vec::new(), Vec::new());
    for id in seen {
        tx.spend()?;
        if tx.choose(
            viewer,
            "701.29a",
            vec![json!({"top":id}), json!({"bottom":id})],
        )? == 0
        {
            top.push(id);
        } else {
            bottom.push(id);
        }
    }
    let mut final_order = Vec::with_capacity(slots.len());
    for (group, is_bottom) in [(&mut top, false), (&mut bottom, true)] {
        if is_bottom {
            final_order.extend(slots[n..].iter().map(|&i| tx.game.objects[i].id));
        }
        while !group.is_empty() {
            tx.spend()?;
            let pick = tx.choose(viewer, "401.4", group.iter().map(|id| json!(id)).collect())?;
            final_order.push(group.remove(pick));
        }
    }
    for (slot, id) in slots.into_iter().zip(final_order) {
        tx.spend()?;
        let source = tx
            .game
            .objects
            .iter()
            .position(|o| o.id == id)
            .ok_or(Stop::InvalidState { reason: "library" })?;
        tx.game.objects.swap(slot, source);
    }
    tx.emit(
        &["701.29a"],
        "fateseal",
        json!({"viewer":viewer,"player":owner,"count":n}),
    );
    Ok(())
}

pub(super) fn clash(tx: &mut Tx, player: Seat) -> Result<()> {
    let order = tx.game.apnap();
    let opponents: Vec<_> = order
        .iter()
        .copied()
        .filter(|&seat| tx.game.opponents(player, seat))
        .collect();
    if opponents.is_empty() {
        return Ok(());
    }
    let opponent = opponents[tx.choose(
        player,
        "701.30b",
        opponents.iter().map(|seat| json!(seat)).collect(),
    )?];
    let mut revealed = Vec::new();
    for seat in order.into_iter().filter(|&p| p == player || p == opponent) {
        tx.spend()?;
        if let Some(top) = tx
            .game
            .objects
            .iter()
            .find(|o| o.owner == seat && o.zone == Zone::Library)
        {
            if top.token {
                return Err(unsupported("111.8", "tokenInLibrary"));
            }
            revealed.push((seat, top.id, objects21::printed(top)?.mana_value));
        }
    }
    tx.irreversible |= !revealed.is_empty();
    tx.emit(
        &["701.30a", "701.30c"],
        "clashReveal",
        json!({"objects":revealed.iter().map(|(_,id,_)|id).collect::<Vec<_>>()}),
    );
    let mut bottom = Vec::new();
    for &(seat, id, _) in &revealed {
        if tx.choose(
            seat,
            "701.30c",
            vec![json!({"top":id}), json!({"bottom":id})],
        )? == 1
        {
            bottom.push(id);
        }
    }
    for &id in &bottom {
        tx.spend()?;
        // Reposition without a zone change or commander replacement.
        let index = tx
            .game
            .objects
            .iter()
            .position(|o| o.id == id)
            .ok_or(Stop::InvalidState {
                reason: "clashCard",
            })?;
        let card = tx.game.objects.remove(index);
        tx.game.objects.push(card);
    }
    let value = |seat| revealed.iter().find(|(p, _, _)| *p == seat).map(|x| x.2);
    let (a, b) = (value(player), value(opponent));
    let winner = if wins_clash(a, b) {
        Some(player)
    } else {
        wins_clash(b, a).then_some(opponent)
    };
    tx.emit(
        &["701.30b", "701.30c", "701.30d"],
        "clash",
        json!({"player":player,"opponent":opponent,"bottom":bottom,"winner":winner}),
    );
    Ok(())
}

fn hand(game: &Game, player: Seat) -> Vec<Id> {
    game.objects
        .iter()
        .filter(|o| o.owner == player && o.zone == Zone::Hand && !o.token)
        .map(|o| o.id)
        .collect()
}

fn discard(tx: &mut Tx, player: Seat, id: Id) -> Result<()> {
    let fresh = zones::relocate(
        tx,
        Movement {
            id,
            zone: Zone::Graveyard,
            player,
            bottom: false,
        },
    )?;
    tx.emit(
        &["701.9a", "701.9b"],
        "discard",
        json!({"player":player,"oldId":id,"newId":fresh,"count":1}),
    );
    Ok(())
}

pub(super) fn recruit(tx: &mut Tx, frame: &Frame, player: Seat) -> Result<()> {
    changes::apply(tx, adjustment(tx, frame, player, Change::Draw, 1))?;
    let hand = hand(&tx.game, player);
    let mut token = None;
    if !hand.is_empty() {
        let id = hand[tx.choose(player, "701.9b", hand.iter().map(|id| json!(id)).collect())?];
        let nonland = !tx.game.object(id)?.front.types.contains(&Kind::Land);
        discard(tx, player, id)?;
        if nonland {
            token = Some(zones::create(
                tx,
                player,
                Face {
                    name: "Human Soldier Token".to_owned(),
                    types: vec![Kind::Creature],
                    subtypes: vec!["Human".to_owned(), "Soldier".to_owned()],
                    colors: vec![0],
                    power: 1,
                    toughness: 1,
                    ..Face::default()
                },
            )?);
        }
    }
    tx.emit(
        &["701.70a"],
        "recruit",
        json!({"player":player,"token":token}),
    );
    Ok(())
}

pub(super) fn learn(tx: &mut Tx, frame: &Frame, player: Seat) -> Result<()> {
    let hand = hand(&tx.game, player);
    let mut options = vec![json!("decline"), json!("outsideLesson")];
    options.extend(hand.iter().map(|id| json!({"discard":id})));
    match tx.choose(player, "701.48a", options)? {
        0 => (),
        1 => return Err(unsupported("701.48a", "outsideGameLesson")),
        index => {
            discard(tx, player, hand[index - 2])?;
            changes::apply(tx, adjustment(tx, frame, player, Change::Draw, 1))?;
        }
    }
    tx.emit(&["701.48a"], "learn", json!({"player":player}));
    Ok(())
}
