use super::super::json_input::typed_request;
use super::*;
use crate::judge_setup::opening_counts;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Setup {
    version: u8,
    operation: String,
    format: Option<String>,
    starting_player: Option<Seat>,
    players: Option<Vec<Deck>>,
    fuel: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Deck {
    cards: Option<Vec<Card>>,
    commander: Option<usize>,
    shuffle: Option<Vec<usize>>,
    mulligans: Option<Vec<Redraw>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Card {
    #[serde(skip)]
    drafted: Option<Id>,
    #[serde(default)]
    front: Face,
    split: Option<Box<Face>>,
    back: Option<Face>,
    #[serde(default)]
    basic: bool,
    identity: Option<Vec<u8>>,
    produces: Option<Vec<u8>>,
    has_pt_box: Option<bool>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Redraw {
    shuffle: Option<Vec<usize>>,
    bottom: Option<Vec<usize>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Constructed,
    Limited,
    Commander,
}

fn prepare(request: &Setup, decks: &[Deck]) -> Result<Tx> {
    let format = match request.format.as_deref() {
        Some("constructed") => Format::Constructed,
        Some("limited") => Format::Limited,
        Some("commander") => Format::Commander,
        _ => return Err(unsupported("100.2", "missingOrUnsupportedFormat")),
    };
    if decks.len() < 2 {
        return Err(illegal("100.1", "players"));
    }
    if decks.len() > 8 {
        return Err(capacity());
    }
    let active = request
        .starting_player
        .ok_or_else(|| unsupported("103.1", "missingStartingPlayer"))?;
    if usize::from(active) >= decks.len() {
        return Err(illegal("103.1", "startingPlayer"));
    }
    let commander = format == Format::Commander;
    let game = Game {
        traits23: None,
        cast23: Default::default(),
        teams26: None,
        seats26: None,
        formats26: None,
        outside_cards: None,
        pending_commanders: vec![],
        batch_choices: false,
        airbend_replacements: vec![],
        permissions: vec![],
        delayed: vec![],
        shields: vec![],
        range: None,
        range_seats: vec![],
        combat_rules: vec![],
        entry: vec![],
        players: vec![Player::default(); decks.len()],
        active,
        priority: active,
        turn: 1,
        next_id: 1,
        objects: vec![],
        step: Step::Untap,
        cleanup_priority: false,
        variant: if commander {
            Variant::Commander
        } else {
            Variant::Ordinary
        },
        passed: vec![],
        stack: vec![],
        waiting: vec![],
        layers: vec![],
        replacements: vec![],
        combat: Combat::default(),
        extra_turns: vec![],
        resume_after: None,
        skip_steps: vec![],
        outcome: None,
    };
    let mut tx = Tx::stage(&game, vec![], request.fuel.unwrap_or(65536));
    let mut total = 0usize;
    for deck in decks {
        total = total
            .checked_add(deck.cards.as_ref().map_or(0, Vec::len))
            .ok_or_else(capacity)?;
        if total > 4096 {
            return Err(capacity());
        }
        check_deck(&mut tx, deck, format)?;
    }
    tx.emit(
        &["100.1", "102.1", "103.1"],
        "startingPlayer",
        json!({"player":active,"order":tx.game.apnap(),"format":request.format}),
    );
    if commander {
        for seat in tx.game.apnap() {
            tx.emit(
                &["103.2c", "903.6"],
                "commanderDesignated",
                json!({"player":seat,"index":decks[usize::from(seat)].commander}),
            );
        }
    }
    Ok(tx)
}

fn check_colors(colors: &[u8]) -> Result<()> {
    if colors.iter().any(|&c| c >= 5) || colors.iter().collect::<HashSet<_>>().len() != colors.len()
    {
        return Err(Stop::InvalidState { reason: "colors" });
    }
    Ok(())
}

fn commander_identity(card: &Card) -> Result<&[u8]> {
    let face = &card.front;
    let subtype = |name: &str| face.subtypes.iter().any(|s| s == name);
    if !face.legendary
        || !(face.types.contains(&Kind::Creature)
            || subtype("Vehicle")
            || (subtype("Spacecraft")
                && card
                    .has_pt_box
                    .ok_or_else(|| unsupported("903.3", "missingPtBox"))?))
    {
        return Err(illegal("903.3", "commanderType"));
    }
    card.identity
        .as_deref()
        .ok_or_else(|| unsupported("903.4", "missingIdentity"))
}

fn check_identity(card: &Card, commander: &[u8]) -> Result<()> {
    let identity = card
        .identity
        .as_deref()
        .ok_or_else(|| unsupported("903.4", "missingIdentity"))?;
    check_colors(identity)?;
    if !identity.iter().all(|c| commander.contains(c)) {
        return Err(illegal("903.5c", "colorIdentity"));
    }
    for face in std::iter::once(&card.front)
        .chain(&card.back)
        .chain(card.split.as_deref())
    {
        if !face.colors.iter().all(|c| identity.contains(c)) {
            return Err(illegal("903.4", "faceIdentity"));
        }
    }
    let mut intrinsic = Vec::new();
    for (color, name) in ["Plains", "Island", "Swamp", "Mountain", "Forest"]
        .into_iter()
        .enumerate()
    {
        if card.front.subtypes.iter().any(|s| s == name) {
            intrinsic.push(u8::try_from(color).map_err(|_| capacity())?);
        }
    }
    if !intrinsic.is_empty() {
        let produces = card
            .produces
            .as_deref()
            .ok_or_else(|| unsupported("903.5d", "missingProduction"))?;
        check_colors(produces)?;
        if !intrinsic.iter().all(|c| produces.contains(c))
            || !produces.iter().all(|c| commander.contains(c))
            || card
                .front
                .mana_lane
                .is_some_and(|c| c < 5 && !produces.contains(&c))
        {
            return Err(illegal("903.5d", "landProduction"));
        }
    }
    Ok(())
}

fn check_deck(tx: &mut Tx, deck: &Deck, format: Format) -> Result<()> {
    let cards = deck
        .cards
        .as_deref()
        .ok_or_else(|| unsupported("100.2", "missingDeck"))?;
    let commander = match format {
        Format::Constructed if cards.len() < 60 => return Err(illegal("100.2a", "deckSize")),
        Format::Limited if cards.len() < 40 => return Err(illegal("100.2b", "deckSize")),
        Format::Commander if cards.len() != 100 => return Err(illegal("903.5a", "deckSize")),
        Format::Commander => {
            let index = deck
                .commander
                .ok_or_else(|| unsupported("903.3", "missingCommander"))?;
            let card = cards
                .get(index)
                .ok_or_else(|| illegal("903.3", "commanderIndex"))?;
            Some(commander_identity(card)?)
        }
        _ if deck.commander.is_some() => return Err(illegal("903.1", "unexpectedCommander")),
        _ => None,
    };
    let mut names = HashMap::new();
    for card in cards {
        tx.spend()?;
        let face = &card.front;
        if face.name.trim().is_empty() || face.types.is_empty() {
            return Err(unsupported("100.2", "missingCardCharacteristics"));
        }
        if card.basic && !face.types.contains(&Kind::Land) {
            return Err(illegal("205.4c", "notBasicLand"));
        }
        if let Some(colors) = commander {
            check_identity(card, colors)?;
        }
        let right = card
            .split
            .as_ref()
            .map(|f| &f.name)
            .filter(|n| *n != &face.name);
        for name in std::iter::once(&face.name).chain(right) {
            if name.trim().is_empty() {
                return Err(unsupported("100.2", "missingCardCharacteristics"));
            }
            let (basic, copies) = names.entry(name).or_insert((card.basic, 0usize));
            if *basic != card.basic {
                return Err(Stop::InvalidState {
                    reason: "inconsistentBasic",
                });
            }
            *copies = copies.checked_add(1).ok_or_else(capacity)?;
            if !card.basic {
                match format {
                    Format::Constructed if *copies > 4 => return Err(illegal("100.2a", "copies")),
                    Format::Commander if *copies > 1 => return Err(illegal("903.5b", "copies")),
                    _ => {}
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Default)]
struct Deal {
    hand: Vec<usize>,
    library: Vec<usize>,
}

// Each shuffle names physical cards in the original deck, never positions in
// an already shuffled library. Every redraw includes the previous hand.
fn deal(tx: &mut Tx, deck: &Deck, round: usize) -> Result<Deal> {
    let (keep, count) = opening_counts(
        u64::try_from(round).map_err(|_| capacity())?,
        tx.game.players.len() > 2,
    )
    .ok_or_else(|| illegal("103.5", "mulliganLimit"))?;
    let (shuffle, bottom, rule) = match round.checked_sub(1) {
        None => (deck.shuffle.as_deref(), Some(&[][..]), "103.3"),
        Some(i) => {
            let redraw = deck
                .mulligans
                .as_ref()
                .and_then(|v| v.get(i))
                .ok_or_else(|| unsupported("103.5", "missingRedraw"))?;
            (redraw.shuffle.as_deref(), redraw.bottom.as_deref(), "103.5")
        }
    };
    let order = shuffle.ok_or_else(|| unsupported(rule, "missingShuffle"))?;
    let bottom = bottom.ok_or_else(|| unsupported("103.5", "missingBottom"))?;
    let size = deck.cards.as_ref().map_or(0, Vec::len);
    let mut seen = HashSet::new();
    if let Some(index) = deck.commander {
        seen.insert(index);
    }
    for &index in order {
        tx.spend()?;
        if index >= size || !seen.insert(index) {
            return Err(illegal(rule, "shufflePermutation"));
        }
    }
    if seen.len() != size || order.len() < 7 {
        return Err(illegal(rule, "shuffleLength"));
    }
    if bottom.len() != usize::try_from(count).map_err(|_| capacity())? {
        return Err(illegal("103.5", "bottomCount"));
    }
    let (drawn, rest) = order.split_at(7);
    let hand: Vec<_> = drawn
        .iter()
        .copied()
        .filter(|i| !bottom.contains(i))
        .collect();
    // Exactly `count` removals from a distinct seven proves membership and
    // uniqueness of all `count` bottom entries.
    if hand.len() != usize::try_from(keep).map_err(|_| capacity())? {
        return Err(illegal("103.5", "bottomSelection"));
    }
    let mut library = rest.to_vec();
    library.extend_from_slice(bottom);
    Ok(Deal { hand, library })
}

fn opening_hands(tx: &mut Tx, decks: &[Deck]) -> Result<Vec<Deal>> {
    let order = tx.game.apnap();
    let mut deals = vec![Deal::default(); decks.len()];
    for &seat in &order {
        let i = usize::from(seat);
        deals[i] = deal(tx, &decks[i], 0)?;
        tx.emit(&["103.3"], "shuffled", json!({"player":seat}));
    }
    let (life, rule) = if tx.game.variant == Variant::Commander {
        (40, "103.4c")
    } else {
        (20, "103.4")
    };
    for player in &mut tx.game.players {
        player.life = life;
    }
    tx.emit(&[rule], "startingLife", json!({"life":life}));
    tx.emit(&["103.5"], "initialHands", json!({"count":7}));
    let mut round = 0usize;
    loop {
        tx.spend()?;
        let mut redraw = Vec::new();
        for &seat in &order {
            let decisions = decks[usize::from(seat)]
                .mulligans
                .as_ref()
                .ok_or_else(|| unsupported("103.5", "missingDecisions"))?;
            if decisions.len() < round {
                continue;
            }
            let mulligan = decisions.len() > round;
            tx.emit(
                &["101.4e", "103.5"],
                "mulliganDeclared",
                json!({"player":seat,"mulligan":mulligan,"round":round}),
            );
            if mulligan {
                redraw.push(seat);
            }
        }
        if redraw.is_empty() {
            return Ok(deals);
        }
        round = round.checked_add(1).ok_or_else(capacity)?;
        for &seat in &redraw {
            let i = usize::from(seat);
            deals[i] = deal(tx, &decks[i], round)?;
        }
        let rule = if decks.len() > 2 { "103.5c" } else { "103.5" };
        tx.emit(
            &[rule],
            "mulligansTaken",
            json!({"players":redraw,"round":round}),
        );
    }
}

fn place_cards(tx: &mut Tx, owner: Seat, deck: Deck, deal: Deal) -> Result<()> {
    // Only the final snapshot has object identities. Assign physical IDs in
    // submitted order, independently of the shuffle and any mulligans.
    let mut cards = Vec::new();
    for card in deck.cards.into_iter().flatten() {
        tx.spend()?;
        cards.push(Some((tx.game.allocate()?, card)));
    }
    let command = deck.commander.into_iter().map(|i| (i, Zone::Command));
    let hand = deal.hand.into_iter().map(|i| (i, Zone::Hand));
    let library = deal.library.into_iter().map(|i| (i, Zone::Library));
    for (index, zone) in command.chain(hand).chain(library) {
        tx.spend()?;
        let (id, card) = cards
            .get_mut(index)
            .and_then(Option::take)
            .ok_or(Stop::InvalidState { reason: "deal" })?;
        tx.game.objects.push(Object {
            meld: None,
            modal: false,
            id,
            card: card.drafted.unwrap_or(id),
            owner,
            zone,
            controller: None,
            front: card.front,
            split: card.split,
            back: card.back,
            token: false,
            commander: zone == Zone::Command,
            status: Permanent::default(),
        });
    }
    Ok(())
}

pub(super) struct LimitedDeck {
    pub cards: Vec<(Option<Id>, Face)>,
    pub shuffle: Vec<usize>,
    pub mulligans: Vec<Redraw>,
}

pub(super) fn limited(tx: &mut Tx, submitted: Vec<LimitedDeck>) -> Result<()> {
    let mut decks = Vec::new();
    for deck in submitted {
        let mut cards = Vec::new();
        for (id, front) in deck.cards {
            cards.push(Card {
                drafted: id,
                front,
                split: None,
                back: None,
                basic: false,
                identity: None,
                produces: None,
                has_pt_box: None,
            });
        }
        let d = Deck {
            cards: Some(cards),
            shuffle: Some(deck.shuffle),
            mulligans: Some(deck.mulligans),
            commander: None,
        };
        check_deck(tx, &d, Format::Limited)?;
        decks.push(d);
    }
    let deals = opening_hands(tx, &decks)?;
    for (i, (deck, deal)) in decks.into_iter().zip(deals).enumerate() {
        place_cards(tx, Seat::try_from(i).map_err(|_| capacity())?, deck, deal)?;
    }
    tx.game.step = Step::Untap;
    turns::resume_untap(tx)
}

fn setup(mut request: Setup) -> Result<Value> {
    let decks = request
        .players
        .take()
        .ok_or_else(|| unsupported("100.1", "missingPlayers"))?;
    let mut tx = prepare(&request, &decks)?;
    let deals = opening_hands(&mut tx, &decks)?;
    for (i, (deck, deal)) in decks.into_iter().zip(deals).enumerate() {
        place_cards(
            &mut tx,
            Seat::try_from(i).map_err(|_| capacity())?,
            deck,
            deal,
        )?;
    }
    tx.game.validate()?;
    tx.emit(
        &["103.8", "500.1"],
        "turnBegan",
        json!({"active":tx.game.active,"turn":1}),
    );
    // No pregame battlefield actions are supported, so untap has no objects.
    tx.emit(&["502.3", "502.4"], "untapped", json!({"objects":[]}));
    turns::advance(&mut tx)?;
    tx.game.validate()?;
    Ok(json!({
        "status":"applied","state":tx.game,"events":tx.events,"remainingFuel":tx.fuel
    }))
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    let request: Setup = typed_request(&input)
        .map_err(|e| json!({"version":8,"status":"invalidRequest","reason":e.to_string()}))?;
    if request.version != 8 || request.operation != "setup" {
        return Err(json!({"version":8,"status":"invalidRequest","reason":"operation"}));
    }
    let mut response = setup(request).unwrap_or_else(|stop| json!(stop));
    response["version"] = json!(8);
    response["edition"] = json!("2026-11-06");
    if matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidState")
    ) {
        Err(response)
    } else {
        Ok(response)
    }
}
