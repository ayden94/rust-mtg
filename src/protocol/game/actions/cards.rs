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
    let reordered = seen.clone();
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
    for id in reordered {
        choices22::reordered(tx, id)?;
    }
    tx.emit(
        &["701.29a"],
        "fateseal",
        json!({"viewer":viewer,"player":owner,"count":n}),
    );
    Ok(())
}

pub(super) fn clash(tx: &mut Tx, frame: &Frame, player: Seat) -> Result<()> {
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
    clash_players(tx, frame, &[player, opponent], Some(opponent))
}

pub(super) fn clash_players(
    tx: &mut Tx,
    frame: &Frame,
    players: &[Seat],
    opponent: Option<Seat>,
) -> Result<()> {
    if players.is_empty()
        || players.len() > tx.game.players.len()
        || players
            .iter()
            .enumerate()
            .any(|(i, &p)| !tx.game.live(p) || players[..i].contains(&p))
    {
        return Err(Stop::InvalidRequest {
            reason: "clashPlayers",
        });
    }
    let order: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|p| players.contains(p))
        .collect();
    let mut revealed = Vec::new();
    for &seat in &order {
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
    let mark = tx.disclosures.len();
    tx.disclosures
        .extend(revealed.iter().map(|&(_, id, _)| (id, None)));
    for &(seat, id, _) in &revealed {
        choices22::observe_reveal(tx, seat, id)?;
    }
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
    tx.disclosures.truncate(mark);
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
        choices22::reordered(tx, id)?;
    }
    let winner = revealed.iter().find_map(|&(seat, _, value)| {
        let other = revealed.iter().filter(|r| r.0 != seat).map(|r| r.2).max();
        wins_clash(Some(value), other).then_some(seat)
    });
    if let Some(state) = &frame.resolved_targets {
        state.clash_winner.set(winner);
    }
    let mut rules = vec!["701.30a", "701.30c", "701.30d"];
    if opponent.is_some() {
        rules.push("701.30b");
    }
    tx.emit(
        &rules,
        "clash",
        json!({"player":players[0],"opponent":opponent,"players":order,"bottom":bottom,"winner":winner}),
    );
    for seat in order {
        mechanics::completed(tx, Signal::Clashed, seat, None)?;
    }
    if let Some(seat) = winner {
        mechanics::completed(tx, Signal::WonClash, seat, None)?;
    }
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

fn lessons(tx: &mut Tx, player: Seat) -> Result<Vec<usize>> {
    let mut eligible = Vec::new();
    if tx.game.variant == Variant::Commander {
        return Ok(eligible);
    }
    for i in 0..tx.game.outside_cards.as_ref().map_or(0, Vec::len) {
        tx.spend()?;
        let card = &tx.game.outside_cards.as_deref().unwrap_or_default()[i];
        let face = &card.front;
        let lesson = |name: &String| name.eq_ignore_ascii_case("Lesson");
        let has_lesson = face.subtypes.iter().any(lesson)
            || face.definitions.iter().any(|d| {
                matches!(d, definitions::Definition::Subtypes { subtypes } if subtypes.iter().any(lesson))
            });
        if crate::judge_mechanics::owned_lesson(
            player,
            card.owner,
            face.types.contains(&Kind::Instant),
            face.types.contains(&Kind::Sorcery),
            has_lesson,
        ) {
            eligible.push(i);
        }
    }
    Ok(eligible)
}

fn take_lesson(tx: &mut Tx, player: Seat, eligible: &[usize]) -> Result<()> {
    let missing = || unsupported("701.48a", "outsideGameLesson");
    let cards = tx.game.outside_cards.as_ref().ok_or_else(missing)?;
    let options = eligible.iter().map(|&i| json!(cards[i].card)).collect();
    let pick = tx.choose(player, "701.48a", options)?;
    let card = tx
        .game
        .outside_cards
        .as_mut()
        .ok_or_else(missing)?
        .remove(eligible[pick]);
    let id = tx.game.allocate()?;
    tx.irreversible = true;
    tx.emit(
        &["701.48a", "701.20a", "108.3b"],
        "reveal",
        json!({"player":player,"object":id,"front":view::face(&card.front)}),
    );
    choices22::observe_reveal(tx, player, id)?;
    tx.game.objects.insert(
        0,
        Object {
            id,
            card: card.card,
            owner: player,
            front: card.front,
            zone: Zone::Hand,
            controller: None,
            token: false,
            commander: false,
            modal: false,
            back: None,
            split: None,
            meld: None,
            status: Permanent::default(),
        },
    );
    tx.emit(
        &["701.48a", "400.11b", "108.3"],
        "lessonToHand",
        json!({"player":player,"object":id}),
    );
    Ok(())
}

pub(super) fn learn(tx: &mut Tx, frame: &Frame, player: Seat) -> Result<()> {
    let hand = hand(&tx.game, player);
    let eligible = lessons(tx, player)?;
    let mut options = vec![json!("decline")];
    if tx.game.outside_cards.is_none() || !eligible.is_empty() {
        options.push(json!("outsideLesson"));
    }
    let first_discard = options.len();
    options.extend(hand.iter().map(|id| json!({"discard":id})));
    match tx.choose(player, "701.48a", options)? {
        0 => (),
        1 if first_discard == 2 => take_lesson(tx, player, &eligible)?,
        index => {
            discard(tx, player, hand[index - first_discard])?;
            changes::apply(tx, adjustment(tx, frame, player, Change::Draw, 1))?;
        }
    }
    tx.emit(&["701.48a"], "learn", json!({"player":player}));
    Ok(())
}
