use super::*;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::protocol::game) struct Supplement {
    pub(super) format: Format,
    #[serde(default)]
    scripts: Vec<Script>,
    #[serde(default)]
    pub(super) active: Vec<Exposure>,
    #[serde(default)]
    pub(super) retired: Vec<Id>,
    #[serde(default)]
    pub(super) until_walk: Vec<Id>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Script {
    card: Id,
    #[serde(default)]
    text: Text,
    // Chaos (plane), encounter (phenomenon), or set in motion (scheme).
    #[serde(default)]
    event: Option<Vec<Effect>>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Exposure {
    pub(super) card: Id,
    pub(super) source: Id,
    pub(super) timestamp: u64,
}

impl Supplement {
    pub(super) fn controller(&self, game: &Game) -> Result<Seat> {
        match &self.format {
            Format::Archenemy { archenemy, .. } => Ok(*archenemy),
            Format::Planechase { .. } if !game.live(game.active) => game.next(game.active),
            Format::Planechase { .. } => Ok(game.active),
        }
    }

    pub(super) fn exposed(&self) -> impl Iterator<Item = &formats::Card> {
        let mut cards = Vec::new();
        match &self.format {
            Format::Planechase {
                exposed,
                additional_exposed,
                ..
            } => cards.extend(exposed.iter().chain(additional_exposed).map(|e| &e.card)),
            Format::Archenemy {
                exposed,
                deck,
                face_up_in_deck,
                ..
            } => {
                cards.extend(exposed);
                cards.extend(deck.iter().filter(|c| face_up_in_deck.contains(&c.id)));
            }
        }
        cards.into_iter()
    }

    pub(super) fn validate(&self, game: &Game, ids: &mut HashSet<Id>) -> Result<()> {
        self.format.validate(game)?;
        let mut cards: HashSet<_> = self.exposed().map(|c| c.id).collect();
        let mut stamps = HashSet::new();
        for a in &self.active {
            if !cards.remove(&a.card) || a.timestamp == 0 || !stamps.insert(a.timestamp) {
                return Err(invalid("exposure"));
            }
        }
        if !cards.is_empty()
            || self
                .active
                .iter()
                .map(|a| a.source)
                .chain(self.retired.iter().copied())
                .any(|id| id == 0 || id >= game.next_id || !ids.insert(id))
        {
            return Err(invalid("commandIdentity"));
        }
        cards.extend(self.exposed().map(|c| c.id));
        match &self.format {
            Format::Planechase {
                communal,
                decks,
                exposed,
                additional_exposed,
                walk_trigger,
                ..
            } => {
                if exposed.is_none() || walk_trigger.is_some() || !self.retired.is_empty() {
                    return Err(invalid("planarCheckpoint"));
                }
                if !additional_exposed.is_empty() {
                    return Err(unsupported("901.11c", "multiplePlanarSources"));
                }
                if !communal && game.outcome.is_none() && game.players.iter().any(|p| p.lost) {
                    return Err(unsupported("901.10", "separateDeckDeparture"));
                }
                cards.extend(decks.iter().flatten().map(|c| c.id));
            }
            Format::Archenemy { deck, detached, .. } => {
                if !self.until_walk.is_empty() {
                    return Err(invalid("schemeDuration"));
                }
                cards.extend(deck.iter().chain(detached).map(|c| c.id));
            }
        }
        if cards.len() > 4096 || self.retired.len() > 1024 {
            return Err(capacity());
        }
        for script in &self.scripts {
            if !cards.remove(&script.card) {
                return Err(invalid("commandScript"));
            }
            script.text.validate(false)?;
        }
        let mut durations = HashSet::new();
        for id in &self.until_walk {
            if !durations.insert(id)
                || !game.layers.iter().any(|l| {
                    l.id == *id
                        && !l.until_end
                        && l.source.is_none()
                        && matches!(l.selector, Selector::Object(_))
                })
            {
                return Err(invalid("walkDuration"));
            }
        }
        Ok(())
    }

    pub(super) fn sources(&self, game: &Game) -> Result<Vec<Source<'_>>> {
        if game.outcome.is_some() && game.apnap().is_empty() {
            return Ok(Vec::new());
        }
        let controller = self.controller(game)?;
        let mut sources = Vec::new();
        for card in self.exposed() {
            if let Some(script) = self.scripts.iter().find(|s| s.card == card.id) {
                let a = self.exposure(card.id)?;
                sources.push(Source {
                    id: a.source,
                    timestamp: a.timestamp,
                    controller,
                    name: &card.name,
                    chosen: &[],
                    text: &script.text,
                });
            }
        }
        Ok(sources)
    }

    pub(super) fn exposure(&self, card: Id) -> Result<&Exposure> {
        self.active
            .iter()
            .find(|a| a.card == card)
            .ok_or_else(|| invalid("missingExposure"))
    }

    pub(super) fn refresh(&mut self, tx: &mut Tx) -> Result<()> {
        let cards: Vec<_> = self.exposed().map(|c| c.id).collect();
        for a in &self.active {
            if !cards.contains(&a.card) && matches!(self.format, Format::Archenemy { .. }) {
                self.retired.push(a.source);
            }
        }
        self.active.retain(|a| cards.contains(&a.card));
        self.retired.retain(|id| {
            tx.game
                .stack
                .iter()
                .chain(&tx.game.waiting)
                .any(|frame| frame.source == *id)
        });
        for card in cards {
            if !self.active.iter().any(|a| a.card == card) {
                let source = tx.game.allocate()?;
                let mut timestamp = zones::timestamp(&tx.game, source)?;
                for a in &self.active {
                    timestamp = timestamp.max(a.timestamp.checked_add(1).ok_or_else(capacity)?);
                }
                self.active.push(Exposure {
                    card,
                    source,
                    timestamp,
                });
                tx.emit(
                    &["613.7h"],
                    "commandFaceUp",
                    json!({"card":card,"source":source,"timestamp":timestamp}),
                );
            }
        }
        Ok(())
    }

    pub(super) fn trigger(&self, tx: &mut Tx, card: Id, kind: CardType) -> Result<()> {
        let effects = self
            .scripts
            .iter()
            .find(|s| s.card == card)
            .and_then(|s| s.event.as_ref());
        let rule = match kind {
            CardType::Phenomenon => "312.5",
            CardType::Plane => "311.7",
            CardType::OngoingScheme | CardType::Scheme if effects.is_none() => return Ok(()),
            CardType::OngoingScheme | CardType::Scheme => "904.9",
        };
        let effects = effects.ok_or_else(|| unsupported(rule, "missingCommandText"))?;
        variant22::queue(
            tx,
            self.controller(&tx.game)?,
            self.exposure(card)?.source,
            effects.clone(),
            rule,
        );
        Ok(())
    }
}
