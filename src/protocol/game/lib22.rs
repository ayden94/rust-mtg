//! Library decisions belong to the resolving frame, not persistent card IDs.
use super::*;
use serde::Serialize;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Instruction {
    Shuffle {
        subject: Subject,
        permutations: Vec<Vec<usize>>,
    },
    Search {
        players: Vec<Seat>,
        filter: keywords::Filter,
        count: u16,
        portion: Option<u16>,
        #[serde(default)]
        reveal: bool,
    },
    SearchOutside {
        subject: Subject,
        filter: keywords::Filter,
        #[serde(default)]
        reveal: bool,
    },
    Scry {
        players: Vec<Seat>,
        count: u16,
    },
    Mill {
        subject: Subject,
        count: u16,
        #[serde(default)]
        optional: bool,
        #[serde(default)]
        destination: Destination,
        follow: Option<Follow>,
    },
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Destination {
    #[default]
    Graveyard,
    Exile,
    Hand,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Follow {
    GainManaValue,
    PermitCast,
    ReturnEach,
    ReturnOne,
}

pub(super) struct Mill<'a> {
    frame: &'a Frame,
    destination: Destination,
    follow: Option<Follow>,
}

pub(super) fn can_choose(game: &Game, player: Seat, count: u16) -> bool {
    keywords::library(game, player, usize::from(count)).len() == usize::from(count)
}

pub(super) fn apply(tx: &mut Tx, frame: &Frame, instruction: &Instruction) -> Result<()> {
    if tx.game.range.is_some() {
        return Err(unsupported("801.2", "libraryGroupRange"));
    }
    match instruction {
        Instruction::Shuffle {
            subject,
            permutations,
        } => {
            let Some(Target::Player(player)) = effects::subject(&tx.game, frame, subject)? else {
                return Ok(());
            };
            if permutations.is_empty() {
                return Err(Stop::InvalidRequest {
                    reason: "missingShufflePermutation",
                });
            }
            let slots = keywords::library(&tx.game, player, usize::MAX);
            tx.irreversible = true;
            // Compose the supplied outcomes privately. Only the final order
            // is observable, but every effect contributes a completion.
            for permutation in permutations {
                tx.spend()?;
                let order = keywords::shuffled_order(tx, &slots, permutation)?;
                for (&slot, id) in slots.iter().zip(order) {
                    tx.spend()?;
                    keywords::place(tx, slot, id)?;
                }
            }
            for &slot in &slots {
                let id = tx.game.objects[slot].id;
                choices22::reordered(tx, id)?;
            }
            for _ in permutations {
                tx.emit(
                    &["701.24a", "701.24e", "701.24f"],
                    "shuffle",
                    json!({"player":player,"count":slots.len()}),
                );
                hidden22::observe(tx, Signal::Shuffled, player, None)?;
            }
            Ok(())
        }
        Instruction::Search {
            players,
            filter,
            count,
            portion,
            reveal,
        } => {
            let mark = tx.disclosures.len();
            let portions = look(
                tx,
                players,
                portion.map_or(usize::MAX, usize::from),
                "701.23i",
            )?;
            let mut picks = Vec::new();
            for (player, slots) in portions {
                let (found, rule) = keywords::select(tx, player, &slots, filter, *count)?;
                picks.push((player, found, rule));
            }
            tx.disclosures.truncate(mark);
            tx.irreversible = true;
            tx.emit(
                &["701.23i", "101.4a"],
                "searchGroup",
                json!({"players":players}),
            );
            for (player, found, rule) in &picks {
                keywords::complete_search(tx, *player, found, rule, *reveal)?;
            }
            for (player, found, _) in picks {
                for id in found {
                    move_card(tx, player, id, Zone::Hand)?;
                }
            }
            Ok(())
        }
        Instruction::SearchOutside {
            subject,
            filter,
            reveal,
        } => {
            let Some(Target::Player(player)) = effects::subject(&tx.game, frame, subject)? else {
                return Ok(());
            };
            outside(tx, player, filter, *reveal)
        }
        Instruction::Scry { players, count } => scry(tx, players, usize::from(*count)),
        Instruction::Mill {
            subject,
            count,
            optional,
            destination,
            follow,
        } => {
            let Some(Target::Player(p)) = effects::subject(&tx.game, frame, subject)? else {
                return Ok(());
            };
            if *optional
                && (!can_choose(&tx.game, p, *count)
                    || tx.choose(p, "701.17b", vec![json!(false), json!(true)])? == 0)
            {
                return Ok(());
            }
            changes::mill(
                tx,
                Adjustment {
                    source: (frame.source != 0).then_some(frame.source),
                    controller: frame.controller,
                    face: frame.last_known.as_deref().cloned(),
                    target: Target::Player(p),
                    kind: Change::Mill,
                    amount: u64::from(*count),
                    combat: false,
                },
                Mill {
                    frame,
                    destination: *destination,
                    follow: *follow,
                },
            )
        }
    }
}

impl OutsideCard {
    pub(super) fn into_hand(self, id: Id) -> Object {
        Object {
            id,
            card: self.card,
            owner: self.owner,
            front: self.front,
            zone: Zone::Hand,
            controller: None,
            token: false,
            commander: false,
            modal: false,
            back: None,
            split: None,
            meld: None,
            status: Permanent::default(),
        }
    }
}

fn outside(tx: &mut Tx, player: Seat, filter: &keywords::Filter, reveal: bool) -> Result<()> {
    let missing = || unsupported("701.23j", "outsidePool");
    let mut eligible = Vec::new();
    let mut options = vec![Value::Null];
    if tx.game.variant != Variant::Commander {
        let count = tx.game.outside_cards.as_ref().ok_or_else(missing)?.len();
        for i in 0..count {
            tx.spend()?;
            let card = &tx.game.outside_cards.as_ref().ok_or_else(missing)?[i];
            if card.owner != player {
                continue;
            }
            if matches!(filter, keywords::Filter::Subtype(_)) && !card.front.definitions.is_empty()
            {
                return Err(unsupported("400.11c", "outsideSubtypeDefinition"));
            }
            if filter.accepts(&card.front) {
                eligible.push(i);
                options.push(json!({"card":card.card,"front":view::face(&card.front)}));
            }
        }
    }
    // The search itself discloses private options, even if declined or
    // interrupted before a card is selected.
    tx.irreversible = true;
    let pick = tx.choose(player, "701.23j", options)?;
    tx.emit(
        &["701.23j", "903.11"],
        "searchOutside",
        json!({"player":player,"found":pick != 0}),
    );
    if pick != 0 {
        let card = tx
            .game
            .outside_cards
            .as_mut()
            .ok_or_else(missing)?
            .remove(eligible[pick - 1]);
        let id = tx.game.allocate()?;
        tx.game.objects.insert(0, card.into_hand(id));
        if reveal {
            keywords::reveal(tx, player, &[id])?;
        }
        tx.emit(
            &["400.11b", "108.3"],
            "outsideToHand",
            json!({"player":player,"object":id}),
        );
    }
    Ok(())
}

// Snapshot every portion before the first answer. A disclosure is private
// to its owner and ends before repositioning checks ongoing reveals.
fn look(
    tx: &mut Tx,
    players: &[Seat],
    count: usize,
    rule: &'static str,
) -> Result<Vec<(Seat, Vec<usize>)>> {
    let order: Vec<_> = tx
        .game
        .apnap()
        .into_iter()
        .filter(|p| players.contains(p))
        .collect();
    if order.is_empty() || order.len() != players.len() {
        return Err(illegal(rule, "libraryParticipants"));
    }
    let mut portions = Vec::new();
    for player in order {
        tx.spend()?;
        let slots = keywords::library(&tx.game, player, count);
        for &slot in &slots {
            tx.spend()?;
            tx.disclosures
                .push((tx.game.objects[slot].id, Some(player)));
        }
        tx.irreversible |= !slots.is_empty();
        portions.push((player, slots));
    }
    Ok(portions)
}

pub(super) fn scry(tx: &mut Tx, players: &[Seat], count: usize) -> Result<()> {
    if count == 0 {
        return Ok(());
    }
    let mark = tx.disclosures.len();
    let portions = look(tx, players, count, "701.22c")?;
    let mut placements = Vec::new();
    for (player, slots) in &portions {
        let mut top = Vec::new();
        let mut bottom = Vec::new();
        for &slot in slots {
            let id = tx.game.objects[slot].id;
            let options = vec![json!({"top":id}), json!({"bottom":id})];
            if tx.choose(*player, "701.22a", options)? == 0 {
                top.push(id);
            } else {
                bottom.push(id);
            }
        }
        placements.push((
            effects::order(tx, *player, "401.4", top, count)?,
            effects::order(tx, *player, "401.4", bottom, count)?,
        ));
    }
    tx.disclosures.truncate(mark);
    for (top, bottom) in placements {
        for id in top.into_iter().rev() {
            effects::position(tx, id, false)?;
        }
        for id in bottom {
            effects::position(tx, id, true)?;
        }
    }
    for (player, _) in portions {
        tx.emit(
            &["701.22a", "701.22c", "701.22d"],
            "scry",
            json!({"player":player,"count":count}),
        );
        hidden22::observe(tx, Signal::Scried, player, None)?;
    }
    Ok(())
}

fn move_card(tx: &mut Tx, player: Seat, id: Id, zone: Zone) -> Result<Id> {
    zones::relocate(
        tx,
        Movement {
            id,
            player,
            zone,
            bottom: false,
        },
    )
}

pub(super) fn commit_mill(
    tx: &mut Tx,
    player: Seat,
    amount: u64,
    context: Option<Mill<'_>>,
) -> Result<()> {
    let limit = usize::try_from(amount).map_err(|_| capacity())?;
    let mut cards: Vec<_> = keywords::library(&tx.game, player, limit)
        .into_iter()
        .map(|i| tx.game.objects[i].id)
        .collect();
    let zone = match context.as_ref().map(|m| m.destination).unwrap_or_default() {
        Destination::Graveyard => Zone::Graveyard,
        Destination::Exile => Zone::Exile,
        Destination::Hand => Zone::Hand,
    };
    if zone == Zone::Graveyard {
        let mark = tx.disclosures.len();
        tx.disclosures
            .extend(cards.iter().map(|&id| (id, Some(player))));
        cards = effects::order(tx, player, "404.3", cards, limit)?;
        tx.disclosures.truncate(mark);
    }
    let mut public = Vec::new();
    for &old in cards.iter().rev() {
        let fresh = move_card(tx, player, old, zone)?;
        let actual = tx.game.object(fresh)?.zone;
        if !matches!(actual, Zone::Library | Zone::Hand) {
            public.push(fresh);
        }
    }
    public.reverse();
    tx.emit(
        &["701.17a", "701.17b", "701.17c"],
        "mill",
        json!({"player":player,"count":amount,"milled":cards.len(),"public":public}),
    );
    let Some(Mill {
        frame,
        follow: Some(follow),
        ..
    }) = context
    else {
        return Ok(());
    };
    if public.is_empty() {
        return Ok(());
    }
    let actor = frame.controller;
    match follow {
        Follow::GainManaValue => {
            let mut answers = Vec::new();
            let mut total = 0;
            for id in public {
                tx.spend()?;
                let value = objects21::printed(tx.game.object(id)?)?.mana_value;
                answers.push(value);
                total = crate::judge_lib22::add_answer(total, value).ok_or_else(capacity)?;
            }
            tx.emit(
                &["701.17d"],
                "millAnswers",
                json!({"answers":answers,"sum":total}),
            );
            mechanics::change(tx, frame, Target::Player(actor), Change::GainLife, total)?;
        }
        Follow::PermitCast => {
            for id in public {
                tx.spend()?;
                modes::grant(tx, actor, id, false, true)?;
            }
        }
        Follow::ReturnEach | Follow::ReturnOne => {
            if matches!(follow, Follow::ReturnOne) {
                let pick = tx.choose(
                    actor,
                    "701.17d",
                    public.iter().map(|id| json!(id)).collect(),
                )?;
                public = vec![public[pick]];
            }
            for id in public {
                move_card(tx, player, id, Zone::Hand)?;
            }
        }
    }
    Ok(())
}
