use super::*;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct History {
    pub cast: bool,
    pub lost_life: bool,
    types: BTreeSet<String>,
    commander_hit: bool,
}

// A transient loss must not change exact-loop closure in a game with no
// consumer of that history. Scan all card faces, including hidden zones:
// the opponent can draw or otherwise acquire the spell later this turn.
pub(in crate::protocol::game) fn records_loss(game: &Game) -> bool {
    let spectacle = |face: &Face| {
        face.spell.as_ref().is_some_and(|a| {
            a.price23
                .iter()
                .any(|p| matches!(p, Power::Spectacle { .. }))
        })
    };
    game.objects.iter().any(|o| {
        spectacle(&o.front)
            || o.back.as_ref().is_some_and(spectacle)
            || o.split.as_deref().is_some_and(spectacle)
            || o.status.copy.as_deref().is_some_and(spectacle)
            || o.status
                .merged
                .as_ref()
                .is_some_and(|m| m.under.iter().any(|p| spectacle(&p.front)))
    }) || game
        .outside_cards
        .iter()
        .flatten()
        .any(|o| spectacle(&o.front))
}

pub(in crate::protocol::game) fn combat_hit(player: &mut Player, source: &Object) {
    let history = player.price23.get_or_insert_default();
    for name in &source.front.subtypes {
        if let Some(ty) = layers::creature_subtype(name) {
            history.types.insert(ty.to_owned());
        }
    }
    history.commander_hit |= source.commander && source.front.types.contains(&Kind::Creature);
}

impl Power {
    pub(super) fn check_history(&self, game: &Game, spell: &Object) -> Result<()> {
        let actor = spell.controller.ok_or(Stop::InvalidState {
            reason: "spellController",
        })?;
        let own = game.player(actor)?.price23.as_ref();
        let met = match self {
            Self::Prowl { .. } => own.is_some_and(|h| {
                spell
                    .front
                    .subtypes
                    .iter()
                    .any(|s| layers::creature_subtype(s).is_some_and(|t| h.types.contains(t)))
            }),
            Self::Freerunning { .. } => {
                own.is_some_and(|h| h.commander_hit || h.types.contains("Assassin"))
            }
            Self::Surge { .. } | Self::Spectacle { .. } => game.apnap().into_iter().any(|seat| {
                let opponent = game.opponents(actor, seat);
                game.players[usize::from(seat)]
                    .price23
                    .as_ref()
                    .is_some_and(|h| {
                        if matches!(self, Self::Surge { .. }) {
                            !opponent && h.cast
                        } else {
                            opponent && h.lost_life
                        }
                    })
            }),
            _ => true,
        };
        if met {
            Ok(())
        } else {
            Err(illegal(self.rule(), "missingTurnHistory"))
        }
    }
}
