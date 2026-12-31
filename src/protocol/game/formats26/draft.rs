use super::*;
use std::collections::VecDeque;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum DraftText {
    FaceUp,
    NoteColor,
    NotePick,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Card {
    pub(super) id: Id,
    pub(super) front: Face,
    pub(super) conspiracy: Option<Text>,
    #[serde(default)]
    pub(super) agenda: u8,
    draft: Option<DraftText>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::protocol::game) struct Draft {
    round: u8,
    rounds: VecDeque<Vec<Vec<Card>>>,
    pub(super) piles: Vec<Vec<Card>>,
    #[serde(default)]
    picked: Vec<Seat>,
    #[serde(default)]
    pub(super) notes: Vec<Note>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Note {
    owner: Seat,
    name: String,
    color: Option<usize>,
    pick: Option<usize>,
}

impl Draft {
    pub(super) fn validate(&self, game: &Game) -> Result<()> {
        let n = game.players.len();
        if n < 3
            || game.variant != Variant::Ordinary
            || game.turn != 1
            || game.outcome.is_some()
            || game.players.iter().any(|p| p.lost)
            || !game.stack.is_empty()
            || !game.waiting.is_empty()
            || !game.objects.is_empty()
            || !game.layers.is_empty()
            || !game.passed.is_empty()
            || game.outside_cards.is_some()
            || !game.replacements.is_empty()
            || !game.delayed.is_empty()
            || !game.shields.is_empty()
            || !game.entry.is_empty()
            || !game.permissions.is_empty()
            || !game.skip_steps.is_empty()
            || !game.extra_turns.is_empty()
        {
            return Err(invalid("draftTable"));
        }
        if self.piles.len() != n
            || !(1..=4).contains(&self.round)
            || self.rounds.len() != 4 - usize::from(self.round)
            || self.picked.len() >= n
            || self.picked.iter().collect::<HashSet<_>>().len() != self.picked.len()
            || self.picked.iter().any(|&p| !game.live(p))
            || self.rounds.is_empty() && !self.picked.is_empty()
        {
            return Err(invalid("draftRound"));
        }
        let picked = |i: usize| self.picked.iter().any(|&s| usize::from(s) == i);
        let completed = self.piles.iter().map(Vec::len).min().ok_or_else(capacity)?;
        if self
            .piles
            .iter()
            .enumerate()
            .any(|(i, p)| p.len() != completed + usize::from(picked(i)))
        {
            return Err(invalid("draftPile"));
        }
        for (r, packs) in self.rounds.iter().enumerate() {
            let size = packs
                .iter()
                .map(Vec::len)
                .max()
                .ok_or_else(|| invalid("draftPacks"))?;
            if packs.len() != n
                || size == 0
                || packs
                    .iter()
                    .enumerate()
                    .any(|(i, p)| p.len() + usize::from(r == 0 && picked(i)) != size)
            {
                return Err(invalid("draftPacks"));
            }
        }
        let mut ids = HashSet::new();
        for card in self
            .piles
            .iter()
            .flatten()
            .chain(self.rounds.iter().flatten().flatten())
        {
            if card.id == 0
                || !ids.insert(card.id)
                || card.front.name.trim().is_empty()
                || card.front.types.is_empty() != card.conspiracy.is_some()
                || card.agenda > 2
                || card.agenda != 0 && card.conspiracy.is_none()
            {
                return Err(invalid("draftCard"));
            }
            if ids.len() > 4096 {
                return Err(capacity());
            }
            admission::validate_face(&card.front)?;
            if let Some(text) = &card.conspiracy {
                text.validate(card.agenda != 0)?;
            }
        }
        if self.notes.len() > ids.len()
            || self.notes.iter().any(|n| {
                !game.live(n.owner)
                    || n.color.is_some_and(|c| c >= 5)
                    || n.color.is_some() == n.pick.is_some()
                    || n.pick == Some(0)
            })
        {
            return Err(invalid("draftNote"));
        }
        Ok(())
    }

    pub(super) fn view(&self, viewer: Seat) -> Value {
        let i = usize::from(viewer);
        let visible = |c: &Card| {
            json!({"id":c.id,"front":view::face(&c.front),"draft":c.draft,
            "conspiracy":c.conspiracy.is_some(),"agenda":c.agenda})
        };
        let pack = self
            .rounds
            .front()
            .filter(|_| !self.picked.contains(&viewer))
            .map(|packs| packs[i].iter().map(visible).collect::<Vec<_>>());
        let piles = self
            .piles
            .iter()
            .enumerate()
            .map(|(owner, pile)| {
                let cards = pile
                    .iter()
                    .filter(|c| {
                        owner == i
                            || !self.rounds.is_empty() && matches!(c.draft, Some(DraftText::FaceUp))
                    })
                    .map(visible)
                    .collect::<Vec<_>>();
                json!({"owner":owner,"count":pile.len(),"cards":cards})
            })
            .collect::<Vec<_>>();
        json!({"round":self.round,"pack":pack,"piles":piles,"notes":self.notes})
    }

    fn pick(&mut self, tx: &mut Tx, actor: Seat) -> Result<()> {
        let packs = self
            .rounds
            .front_mut()
            .ok_or_else(|| illegal("905.1a", "draftComplete"))?;
        if self.picked.contains(&actor) {
            return Err(illegal("905.1a", "alreadyPicked"));
        }
        let i = usize::from(actor);
        let pack = &mut packs[i];
        let index = tx.choose(
            actor,
            "905.1a",
            pack.iter()
                .map(|c| json!({"card":c.id,"name":c.front.name}))
                .collect(),
        )?;
        let card = kernel::pick(pack, index).ok_or_else(|| invalid("pickIndex"))?;
        let pile = &mut self.piles[i];
        match card.draft {
            Some(DraftText::FaceUp) => tx.emit(
                &["905.2c"],
                "draftedFaceUp",
                json!({"owner":actor,"name":card.front.name}),
            ),
            Some(DraftText::NoteColor | DraftText::NotePick) => {
                let mut note = Note {
                    owner: actor,
                    name: card.front.name.clone(),
                    color: None,
                    pick: None,
                };
                if matches!(card.draft, Some(DraftText::NoteColor)) {
                    note.color =
                        Some(tx.choose(actor, "905.2b", (0..5).map(|c| json!(c)).collect())?);
                } else {
                    note.pick = Some(pile.len() + 1);
                }
                tx.emit(&["905.2b"], "revealedAndNoted", json!(note));
                self.notes.push(note);
            }
            None => (),
        }
        pile.push(card);
        self.picked.push(actor);
        tx.emit(
            &["905.1a", "905.1c", "905.2a"],
            "drafted",
            json!({"owner":actor,"round":self.round}),
        );
        if self.picked.len() == packs.len() {
            self.picked.clear();
            if packs.iter().all(Vec::is_empty) {
                self.rounds.pop_front();
                self.round = self.round.checked_add(1).ok_or_else(capacity)?;
                tx.emit(
                    &["905.1a", "905.1d"],
                    "roundFinished",
                    json!({"complete":self.rounds.is_empty()}),
                );
            } else {
                if !kernel::pass_packs(packs, self.round) {
                    return Err(invalid("draftRotation"));
                }
                tx.emit(&["905.1b"], "packsPassed", json!({"left":self.round!=2}));
            }
        }
        Ok(())
    }
}

pub(in crate::protocol::game) fn draft_action(
    tx: &mut Tx,
    actor: Seat,
    action: Action,
) -> Result<()> {
    let Some(mut state) = tx.game.formats26.take() else {
        return Err(invalid("draft"));
    };
    let State::Draft(d) = state.as_mut() else {
        return Err(invalid("draft"));
    };
    match action {
        Action::DraftPick {} => {
            d.pick(tx, actor)?;
            tx.game.formats26 = Some(state);
            Ok(())
        }
        Action::Construct { decks } if d.rounds.is_empty() && actor == tx.game.active => {
            opening::start(tx, d, decks)
        }
        Action::Construct { .. } => Err(illegal("905.1d", "constructionWindow")),
        _ => Err(illegal("905.2a", "noPriorityInDraft")),
    }
}
