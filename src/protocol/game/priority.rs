use super::*;
use crate::judge::{self, LandWindow, Pass};
use serde::Serialize;

fn pass(tx: &mut Tx, actor: Seat) -> Result<()> {
    let leader = tx.game.representative(actor);
    let mask = |seats: &[Seat]| seats.iter().fold(0u32, |bits, &s| bits | (1u32 << s));
    let decision = judge::pass(
        mask(&seats26::priority_seats(&tx.game)),
        mask(&tx.game.passed),
        1u32 << leader,
        tx.game.stack.is_empty(),
    );
    if tx.game.teams26.is_some() {
        let pools: Vec<_> = tx
            .game
            .apnap()
            .into_iter()
            .filter(|&s| tx.game.same_side(actor, s))
            .map(|s| json!({"player":s,"mana":tx.game.players[usize::from(s)].mana}))
            .collect();
        tx.emit(
            &["117.6", "805.5b", "106.4b"],
            "teamPassed",
            json!({"actor":actor,"primary":leader,"members":pools}),
        );
    } else {
        tx.emit(
            &["117.3d", "106.4b"],
            "passed",
            json!({"player":actor,"mana":tx.game.player(actor)?.mana}),
        );
    }
    match decision {
        Pass::Invalid => Err(Stop::InvalidState { reason: "passMask" }),
        Pass::HandOff => {
            tx.game.passed.push(leader);
            tx.game.priority = tx.game.next_priority(leader)?;
            Ok(())
        }
        Pass::Resolve => {
            tx.game.passed.clear();
            tx.stack_cause = true;
            casting::resolve_top(tx)?;
            if tx.game.outcome.is_none() {
                tx.game.priority = if tx.game.live(tx.game.active) {
                    tx.game.active
                } else {
                    tx.game.next_priority(tx.game.active)?
                };
            }
            Ok(())
        }
        Pass::EndStep => {
            tx.game.passed.clear();
            turns::advance(tx)
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayMode {
    Play,
    Cast,
}

#[derive(Clone, Copy)]
pub(super) struct Instruction {
    pub mode: PlayMode,
    pub optional: bool,
    pub free: bool,
}

fn land(
    tx: &mut Tx,
    actor: Seat,
    card: &Object,
    back: bool,
    instruction: Option<Instruction>,
) -> Result<()> {
    let resolving = instruction.is_some();
    let player = tx.game.player(actor)?;
    let played = player.lands_played;
    let available = crate::judge_exchange22::land_window(
        LandWindow {
            active: tx.game.active_player(actor),
            main: matches!(tx.game.step, Step::PrecombatMain | Step::PostcombatMain),
            empty: tx.game.stack.is_empty(),
            played,
            additional: player.extra_lands,
        },
        resolving,
    );
    if !card.front.types.contains(&Kind::Land)
        || card.token
        || matches!(card.zone, Zone::Stack | Zone::Battlefield)
        || !available
        || !modes::land_access(tx, actor, card, resolving)?
    {
        if resolving {
            return Ok(());
        }
        return Err(illegal("305.1", "landWindow"));
    }
    if instruction.is_some_and(|i| i.optional)
        && tx.choose(
            actor,
            "608.2d",
            vec![json!("decline"), json!({"land":card.id})],
        )? == 0
    {
        return Ok(());
    }
    if resolving {
        tx.emit(&["701.18b"], "play", json!({"card":card.id,"land":true}));
    }
    if back {
        tx.emit(
            &["712.9"],
            "landFace",
            json!({"object":card.id,"back":true}),
        );
    }
    let count = played.checked_add(1).ok_or_else(capacity)?;
    let new_id = zones::play_land(tx, card.id, actor, back)?;
    tx.game.player_mut(actor)?.lands_played = count;
    if tx.game.teams26.is_some() {
        tx.emit(
            &["805.4c"],
            "teamLand",
            json!({"player":actor,"count":count}),
        );
    }
    tx.emit(
        &["305.1", "305.2", "701.18a"],
        "landPlayed",
        json!({"object":new_id}),
    );
    Ok(())
}

pub(super) fn play(
    tx: &mut Tx,
    actor: Seat,
    id: Id,
    proposal: Option<Proposal>,
    instruction: Option<Instruction>,
) -> Result<()> {
    let mut card = tx.game.object(id)?.clone();
    let back = proposal.as_ref().is_some_and(|p| p.back_face);
    if back {
        card.front = card
            .back
            .as_ref()
            .filter(|_| card.modal)
            .ok_or_else(|| illegal("712.8b", "notModalBack"))?
            .clone();
    }
    let is_land = card.front.types.contains(&Kind::Land);
    if is_land {
        if instruction.is_some_and(|i| matches!(i.mode, PlayMode::Cast)) {
            return Ok(());
        }
        if let Some(p) = proposal {
            if !back || !p.only_back_face() {
                return Err(illegal("701.18a", "landCastProposal"));
            }
        }
        if instruction.is_none() {
            tx.emit(&["701.18b"], "play", json!({"card":id,"land":true}));
        }
        return land(tx, actor, &card, back, instruction);
    }
    let proposal = proposal.unwrap_or_default();
    if let Some(order) = instruction {
        casting::cast_in_window(tx, actor, id, proposal, casting::Window::Instruction(order))
    } else {
        tx.emit(&["701.18b"], "play", json!({"card":id,"land":false}));
        casting::cast(tx, actor, id, proposal)
    }
}

pub(super) fn apply(tx: &mut Tx, actor: Seat, action: Action) -> Result<()> {
    tx.spend()?;
    if !tx.game.live(actor) || tx.game.outcome.is_some() {
        return Err(illegal("104.1", "inactivePlayerOrGame"));
    }
    if formats26::drafting(&tx.game) {
        return formats26::draft_action(tx, actor, action);
    }
    if matches!(action, Action::Concede {}) {
        if tx.game.giant() {
            tx.emit(&["810.8b"], "teamConcession", json!({"actor":actor}));
        }
        return variants::leave(tx, &[actor]);
    }
    if matches!(action, Action::Check {}) {
        if tx.game.step == Step::Untap {
            return turns::resume_untap(tx);
        }
        return Ok(());
    }
    if matches!(
        action,
        Action::Pass {}
            | Action::PassWithCast { .. }
            | Action::Origin23 { .. }
            | Action::PlanarRoll { .. }
            | Action::RevealAgenda { .. }
            | Action::Face { .. }
            | Action::Cast { .. }
            | Action::Play { .. }
            | Action::Activate { .. }
            | Action::Mana { .. }
            | Action::PlayLand { .. }
    ) {
        if !tx.game.same_side(tx.game.priority, actor) || tx.game.waiting_for_turn_action() {
            return Err(illegal("117.1", "priority"));
        }
        if tx.game.teams26.is_some() && !matches!(action, Action::Pass {}) {
            tx.emit(
                &["805.5a"],
                "teamPriority",
                json!({"actor":actor,"primary":tx.game.priority}),
            );
        }
    }
    if matches!(action, Action::Pass {}) {
        return pass(tx, actor);
    }
    if let Action::PassWithCast { proposal } = action {
        tx.origin23 = Some(proposal);
        pass(tx, actor)?;
        if tx.origin23.is_some() {
            return Err(illegal("608.2g", "unusedCastProposal"));
        }
        return Ok(());
    }
    if let Action::Loop25 { instruction } = action {
        return loop25::perform(tx, actor, *instruction);
    }
    tx.game.passed.clear();
    tx.stack_cause = matches!(
        action,
        Action::Cast { .. } | Action::Activate { .. } | Action::Play { .. }
    );
    match action {
        Action::Traits23 { instruction } => traits23::perform(tx, actor, instruction),
        Action::Origin23 { card, proposal } => origin23::prepare(tx, actor, (card, *proposal)),
        Action::PassWithCast { .. } => Err(Stop::InvalidState { reason: "dispatch" }),
        Action::DraftPick {} | Action::Construct { .. } => Err(illegal("905.1", "notDrafting")),
        Action::RevealAgenda { source } => formats26::reveal(tx, actor, source),
        Action::PlanarRoll { result, payment } => formats26::roll(tx, actor, result, payment),
        Action::Face { instruction } => faces::perform(tx, actor, *instruction),
        Action::PlayLand { object } => {
            land(tx, actor, &tx.game.object(object)?.clone(), false, None)
        }
        Action::Play { card, proposal } => play(tx, actor, card, proposal.map(|p| *p), None),
        Action::Mana { source } => casting::mana(tx, actor, source),
        Action::Cast { card, proposal } => casting::cast(tx, actor, card, *proposal),
        Action::Activate {
            source,
            ability,
            proposal,
        } => casting::activate(tx, actor, source, ability, *proposal),
        Action::Cleanup { discard } => turns::cleanup(tx, actor, discard),
        Action::Attack { attacks, combat24 } => {
            combat::attack(tx, actor, attacks, combat24)?;
            tx.game.priority = tx.game.active;
            Ok(())
        }
        Action::Block { blocks, combat24 } => {
            combat::block(tx, actor, blocks, combat24)?;
            tx.game.priority = tx.game.active;
            Ok(())
        }
        Action::Assign { hits } => {
            combat::assign(tx, actor, hits)?;
            tx.game.priority = tx.game.active;
            Ok(())
        }
        Action::Move {
            object,
            zone,
            player,
            bottom,
        } => {
            if zone == Zone::Stack || tx.game.object(object)?.zone == Zone::Stack {
                return Err(unsupported("405", "useStackActions"));
            }
            tx.game.player(player)?;
            zones::relocate(
                tx,
                Movement {
                    id: object,
                    zone,
                    player,
                    bottom,
                },
            )?;
            Ok(())
        }
        Action::Apply {
            effects: instructions,
        } => effects::resolve(
            tx,
            &Frame {
                counter23: None,
                battle23: None,
                pending_target: None,
                cast23: None,
                battle_trigger: false,
                resources: Vec::new(),
                announced_x: None,
                ward_key: None,
                revealed: Vec::new(),
                transform_epoch: None,
                target_groups: Vec::new(),
                target_group_ids: Vec::new(),
                condition: None,
                resolved_targets: None,
                controller: actor,
                source: 0,
                spell: false,
                targets: Vec::new(),
                target_kind: TargetKind::Any,
                effects: instructions,
                distribution: Vec::new(),
                last_known: None,
                last_controller: None,
                last_monstrous_x: None,
                related: None,
                related_components: Vec::new(),
            },
        ),
        Action::Pass {} | Action::Check {} | Action::Concede {} | Action::Loop25 { .. } => {
            Err(Stop::InvalidState { reason: "dispatch" })
        }
    }
}
