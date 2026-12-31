use super::*;
use crate::judge_casting::{cast_access, matches_parity};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Parity {
    Odd,
    Even,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Permission {
    actor: Seat,
    object: Id,
    zone: Zone,
    #[serde(default)]
    condition: Condition,
    #[serde(default)]
    flash: bool,
    #[serde(default)]
    timing_only: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    play: bool,
    turn: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    prohibit: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    may_look: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    spell_type: Option<Kind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mana_value_parity: Option<Parity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source: Option<Id>,
}

impl Permission {
    fn matches(&self, card: &Object, proposal: &Proposal) -> bool {
        self.spell_type
            .is_none_or(|kind| card.front.types.contains(&kind))
            && self.mana_value_parity.is_none_or(|parity| {
                let x = if card.front.spell.as_ref().is_some_and(|s| s.variable) {
                    proposal.x
                } else {
                    0
                };
                matches_parity(card.front.mana_value, x, matches!(parity, Parity::Even))
            })
    }
}

pub(in crate::protocol::game) fn grant(
    tx: &mut Tx,
    actor: Seat,
    card: Id,
    flash: bool,
    this_turn: bool,
) -> Result<()> {
    let object = tx.game.object(card)?;
    if object.token
        || object.status.face_down
        || !matches!(object.zone, Zone::Exile | Zone::Graveyard | Zone::Hand)
    {
        return Err(unsupported("601.3", "permissionZone"));
    }
    if tx.game.permissions.len() >= 1024 {
        return Err(capacity());
    }
    let zone = object.zone;
    let turn = this_turn.then_some(tx.game.turn);
    tx.game.permissions.push(Permission {
        actor,
        object: card,
        zone,
        turn,
        flash,
        condition: Condition::default(),
        timing_only: false,
        play: false,
        prohibit: false,
        may_look: false,
        spell_type: None,
        mana_value_parity: None,
        source: None,
    });
    tx.emit(
        &["601.3", "611.2a"],
        "castPermission",
        json!({"actor":actor,"object":card,"zone":zone,"turn":turn,"flash":flash}),
    );
    Ok(())
}

pub(in crate::protocol::game) fn casting_window(
    tx: &mut Tx,
    actor: Seat,
    card: &Object,
    proposal: &Proposal,
    command: bool,
    window: casting::Window,
) -> Result<bool> {
    if tx.game.player(actor)?.cant_cast {
        return Err(illegal("601.3", "cannotCast"));
    }
    if card
        .front
        .spell
        .as_ref()
        .and_then(|a| a.selection.as_ref())
        .is_some_and(|s| s.activation_zones.is_some())
    {
        return Err(Stop::InvalidState {
            reason: "activationZonesOnSpell",
        });
    }
    let mut allowed = matches!(
        window,
        casting::Window::Instruction(_) | casting::Window::Origin23(_)
    ) || card.owner == actor
        && (command
            || card.zone == Zone::Hand
            || matches!(window, casting::Window::Discover(_)) && card.zone == Zone::Exile);
    if matches!(proposal.active23, Some(active23::Choice::Beam(_))) {
        if !matches!(window, casting::Window::Priority)
            || card.zone != Zone::Graveyard
            || card.owner != actor
            || card.token
            || !card
                .front
                .types
                .iter()
                .any(|k| matches!(k, Kind::Instant | Kind::Sorcery))
        {
            return Err(illegal("702.196a", "beamWindow"));
        }
        allowed = true;
    }
    if proposal.airbend {
        if !crate::judge_identity22::may_cast(
            card.status.airbent,
            card.zone == Zone::Exile,
            card.token,
            actor,
            card.owner,
        ) || proposal.alternative.is_some()
            || proposal.x != 0
        {
            return Err(illegal("701.65a", "airbendCost"));
        }
        allowed = true;
    }
    let (access, flash) = access(tx, actor, card, proposal, allowed, false)?;
    if !access {
        return Err(illegal("601.3", "cannotCast"));
    }
    Ok(flash)
}

pub(in crate::protocol::game) fn land_access(
    tx: &mut Tx,
    actor: Seat,
    card: &Object,
    instructed: bool,
) -> Result<bool> {
    let allowed = instructed
        || card.owner == actor
            && (card.zone == Zone::Hand
                || origin23::mayhem(card, tx.game.turn)
                    && matches!(
                        card.front.origin23.as_deref(),
                        Some(origin23::Profile::Mayhem { cost: None })
                    ));
    Ok(access(tx, actor, card, &Proposal::default(), allowed, true)?.0)
}

fn access(
    tx: &mut Tx,
    actor: Seat,
    card: &Object,
    proposal: &Proposal,
    mut allowed: bool,
    land: bool,
) -> Result<(bool, bool)> {
    let mut flash = false;
    let mut prohibited = false;
    let mut visible = !card.status.face_down;
    let context = Context {
        proposal,
        zone: card.zone,
        your_turn: tx.game.active_player(actor),
    };
    for i in 0..tx.game.permissions.len() {
        tx.spend()?;
        let grant = &tx.game.permissions[i];
        if grant.actor != actor
            || grant.object != card.id
            || grant.zone != card.zone
            || grant.turn.is_some_and(|turn| turn != tx.game.turn)
            || !context.meets(&grant.condition)
            || grant.source.is_some_and(|source| {
                !tx.game
                    .objects
                    .iter()
                    .any(|o| o.id == source && o.zone == Zone::Battlefield)
            })
        {
            continue;
        }
        if grant.may_look && card.zone == Zone::Exile && !grant.prohibit {
            visible = true;
        }
        if (land && !grant.play) || !grant.matches(card, proposal) {
            continue;
        }
        if grant.prohibit {
            prohibited = true;
            continue;
        }
        if (card.status.face_down && card.zone != Zone::Exile)
            || card.token
            || matches!(card.zone, Zone::Stack | Zone::Battlefield)
        {
            return Err(unsupported("601.3", "unsupportedPermissionSource"));
        }
        if grant.timing_only && !grant.flash {
            return Err(Stop::InvalidState {
                reason: "emptyTimingPermission",
            });
        }
        allowed |= !grant.timing_only;
        flash |= grant.flash;
    }
    Ok((cast_access(allowed, prohibited, visible), flash))
}
