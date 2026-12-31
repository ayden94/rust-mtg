use super::*;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    main: Vec<Id>,
    #[serde(default)]
    basics: [u16; 5],
    #[serde(default)]
    command: Vec<Designation>,
    shuffle: Vec<usize>,
    mulligans: Vec<setup::Redraw>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Designation {
    card: Id,
    #[serde(default)]
    names: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::protocol::game) struct Conspiracy {
    pub(super) command: Vec<Agenda>,
    notes: Vec<draft::Note>,
    sideboard: Vec<(Seat, draft::Card)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Agenda {
    card: Id,
    pub(super) source: Id,
    pub(super) name: String,
    pub(super) owner: Seat,
    pub(super) timestamp: u64,
    pub(super) text: Text,
    pub(super) names: Vec<String>,
    pub(super) hidden: bool,
    #[serde(default)]
    disclosed: bool,
}

fn valid_names(names: &[String]) -> bool {
    names.len() <= 2
        && names.iter().all(|name| !name.trim().is_empty())
        && names.iter().collect::<HashSet<_>>().len() == names.len()
}

impl Conspiracy {
    pub(super) fn validate(
        &self,
        game: &Game,
        ids: &mut HashSet<Id>,
        cards: &mut HashSet<Id>,
    ) -> Result<()> {
        if game.players.len() < 3 || game.variant != Variant::Ordinary {
            return Err(invalid("conspiracyGame"));
        }
        let mut stamps = HashSet::new();
        for a in &self.command {
            game.player(a.owner)?;
            if a.card == 0
                || !cards.insert(a.card)
                || !ids.insert(a.source)
                || a.source == 0
                || a.source >= game.next_id
                || a.timestamp == 0
                || !stamps.insert(a.timestamp)
                || a.name.trim().is_empty()
                || !valid_names(&a.names)
                || a.hidden && a.names.is_empty()
                || a.disclosed && (!a.hidden || game.live(a.owner) && game.outcome.is_none())
            {
                return Err(invalid("conspiracy"));
            }
            a.text.validate(!a.names.is_empty())?;
        }
        for (owner, card) in &self.sideboard {
            game.player(*owner)?;
            if card.id == 0 || !cards.insert(card.id) {
                return Err(invalid("sideboardCard"));
            }
        }
        if cards.len() > 4096 {
            return Err(capacity());
        }
        Ok(())
    }

    pub(super) fn view(&self, viewer: Seat, game: &Game) -> Value {
        let command = self
            .command
            .iter()
            .map(|a| {
                let mut result =
                    json!({"owner":a.owner,"faceDown":a.hidden,"inGame":game.live(a.owner)});
                if !a.hidden || viewer == a.owner || game.outcome.is_some() || !game.live(a.owner) {
                    result["name"] = json!(a.name);
                    result["names"] = json!(a.names);
                }
                if viewer == a.owner {
                    result["source"] = json!(a.source);
                }
                result
            })
            .collect::<Vec<_>>();
        let sideboard = self
            .sideboard
            .iter()
            .filter(|(p, _)| *p == viewer)
            .map(|(_, c)| view::face(&c.front))
            .collect::<Vec<_>>();
        json!({"command":command,"notes":self.notes,"sideboard":sideboard})
    }
}

pub(super) fn start(tx: &mut Tx, d: &mut draft::Draft, decks: Vec<Build>) -> Result<()> {
    if decks.len() != d.piles.len() {
        return Err(illegal("905.1d", "deckCount"));
    }
    let max_card = d.piles.iter().flatten().map(|c| c.id).max().unwrap_or(0);
    tx.game.next_id = tx
        .game
        .next_id
        .max(max_card.checked_add(1).ok_or_else(capacity)?);
    let mut c = Conspiracy {
        command: Vec::new(),
        notes: std::mem::take(&mut d.notes),
        sideboard: Vec::new(),
    };
    let mut prepared = Vec::new();
    let mut total = d.piles.iter().map(Vec::len).sum::<usize>();
    let mut ordered = Vec::new();
    for (seat, (pile, deck)) in d.piles.iter_mut().zip(decks).enumerate() {
        let owner = Seat::try_from(seat).map_err(|_| capacity())?;
        tx.game.players[seat] = Player::default();
        let mut pool: BTreeMap<_, _> = pile.drain(..).map(|card| (card.id, card)).collect();
        let mut cards = Vec::new();
        for id in deck.main {
            let card = pool
                .remove(&id)
                .ok_or_else(|| illegal("905.1d", "notInPool"))?;
            if card.conspiracy.is_some() {
                return Err(illegal("315.3", "conspiracyInDeck"));
            }
            cards.push((Some(id), card.front));
        }
        for (lane, (count, name)) in deck
            .basics
            .into_iter()
            .zip(["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .enumerate()
        {
            total = total.checked_add(usize::from(count)).ok_or_else(capacity)?;
            if total > 4096 {
                return Err(capacity());
            }
            let front = Face {
                name: name.to_owned(),
                types: vec![Kind::Land],
                subtypes: vec![name.to_owned()],
                mana_lane: Some(u8::try_from(lane).map_err(|_| capacity())?),
                ..Face::default()
            };
            cards.extend((0..count).map(|_| (None, front.clone())));
        }
        let mut commands = Vec::new();
        for choice in deck.command {
            let card = pool
                .remove(&choice.card)
                .ok_or_else(|| illegal("905.4", "notInSideboard"))?;
            let text = card
                .conspiracy
                .ok_or_else(|| illegal("905.4", "notConspiracy"))?;
            if choice.names.len() != usize::from(card.agenda) || !valid_names(&choice.names) {
                return Err(illegal("702.106a", "agendaNames"));
            }
            commands.push((card.id, card.front.name, text, choice.names));
        }
        ordered.push(commands);
        c.sideboard
            .extend(pool.into_values().map(|card| (owner, card)));
        prepared.push(setup::LimitedDeck {
            cards,
            shuffle: deck.shuffle,
            mulligans: deck.mulligans,
        });
    }
    tx.game.priority = tx.game.active;
    for owner in tx.game.apnap() {
        for (card, name, text, names) in ordered[usize::from(owner)].drain(..) {
            tx.spend()?;
            let source = tx.game.allocate()?;
            let hidden = !names.is_empty();
            c.command.push(Agenda {
                card,
                source,
                name,
                owner,
                timestamp: source,
                text,
                names,
                hidden,
                disclosed: false,
            });
            tx.emit(
                &["905.4", "905.5", "613.7m"],
                "conspiracyPlaced",
                json!({"owner":owner,"faceDown":hidden}),
            );
        }
    }
    tx.game.formats26 = Some(Box::new(State::Conspiracy(c)));
    tx.emit(
        &["905.1d", "100.4b", "905.6"],
        "draftDecksBuilt",
        json!({"active":tx.game.active}),
    );
    setup::limited(tx, prepared)
}

pub(in crate::protocol::game) fn reveal(tx: &mut Tx, actor: Seat, source: Id) -> Result<()> {
    let timestamp = zones::timestamp(&tx.game, 0)?;
    let Some(State::Conspiracy(c)) = tx.game.formats26.as_deref_mut() else {
        return Err(illegal("905.4a", "notConspiracy"));
    };
    let a = c
        .command
        .iter_mut()
        .find(|a| a.source == source && a.owner == actor && a.hidden)
        .ok_or_else(|| illegal("702.106c", "notHiddenAgenda"))?;
    a.timestamp = timestamp;
    a.hidden = false;
    let details = json!({"source":source,"owner":actor,"name":a.name,"names":a.names});
    tx.emit(&["116.2j", "702.106c", "613.7j"], "agendaRevealed", details);
    Ok(())
}

pub(in crate::protocol::game) fn disclose(tx: &mut Tx) {
    let Some(State::Conspiracy(c)) = tx.game.formats26.as_deref_mut() else {
        return;
    };
    for a in &mut c.command {
        if a.hidden
            && !a.disclosed
            && (tx.game.outcome.is_some() || tx.game.players[usize::from(a.owner)].lost)
        {
            a.disclosed = true;
            tx.events.push(Event {
                rules: vec!["702.106e"],
                event: "agendaDisclosed",
                details: json!({"owner":a.owner,"name":a.name,"names":a.names}),
            });
        }
    }
}
