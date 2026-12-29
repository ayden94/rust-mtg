use super::*;
use crate::judge_modes::{count_allowed, eligible, fresh_in_group, occurrence, target_key};
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    min_modes: u8,
    max_modes: u8,
    repeat: bool,
    budget: Option<u16>,
    modes: Vec<Mode>,
    groups: Vec<Group>,
    alternative_conditions: Vec<Condition>,
    additional_conditions: Vec<Condition>,
    activation_zones: Option<Vec<Zone>>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Choices {
    modes: Vec<usize>,
    counts: Vec<u8>,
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
    turn: Option<u64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Condition {
    alternative: Option<usize>,
    additional: Vec<usize>,
    min_x: u64,
    your_turn: Option<bool>,
    zone: Option<Zone>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Mode {
    condition: Condition,
    weight: Option<u16>,
    cost: Option<Cost>,
    groups: Vec<Group>,
    effects: Vec<Effect>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Group {
    kind: TargetKind,
    min: u8,
    max: u8,
    #[serde(default)]
    condition: Condition,
}

#[derive(Default)]
pub(super) struct Announcement {
    pub effects: Vec<Effect>,
    pub kinds: Vec<TargetKind>,
    pub costs: Vec<Cost>,
}

struct Context<'a> {
    proposal: &'a Proposal,
    zone: Zone,
    your_turn: bool,
}

impl Context<'_> {
    fn meets(&self, condition: &Condition) -> bool {
        let p = self.proposal;
        eligible(
            condition.alternative,
            p.alternative,
            condition
                .additional
                .iter()
                .all(|i| p.additional.contains(i)),
            condition.min_x,
            p.x,
            condition
                .your_turn
                .is_none_or(|turn| turn == self.your_turn)
                && condition.zone.is_none_or(|zone| zone == self.zone),
        )
    }

    fn check_costs(&self, tx: &mut Tx, ability: &Ability, selection: &Selection) -> Result<()> {
        for (conditions, costs, choices) in [
            (
                &selection.alternative_conditions,
                &ability.alternatives,
                self.proposal.alternative.as_slice(),
            ),
            (
                &selection.additional_conditions,
                &ability.additional,
                self.proposal.additional.as_slice(),
            ),
        ] {
            if conditions.is_empty() {
                continue;
            }
            if conditions.len() != costs.len() {
                return Err(Stop::InvalidState {
                    reason: "costConditionCount",
                });
            }
            for &i in choices {
                tx.spend()?;
                if !conditions.get(i).is_some_and(|c| self.meets(c)) {
                    return Err(illegal("601.4", "ineligibleCost"));
                }
            }
        }
        Ok(())
    }
}

pub(super) fn casting_window(
    tx: &mut Tx,
    actor: Seat,
    card: &Object,
    proposal: &Proposal,
    command: bool,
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
    let mut allowed = card.owner == actor && (command || card.zone == Zone::Hand);
    let mut flash = false;
    let context = Context {
        proposal,
        zone: card.zone,
        your_turn: tx.game.active == actor,
    };
    for i in 0..tx.game.permissions.len() {
        tx.spend()?;
        let grant = &tx.game.permissions[i];
        if grant.actor != actor
            || grant.object != card.id
            || grant.zone != card.zone
            || grant.turn.is_some_and(|turn| turn != tx.game.turn)
            || !context.meets(&grant.condition)
        {
            continue;
        }
        if card.status.face_down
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
    if !allowed {
        return Err(illegal("601.3", "cannotCast"));
    }
    Ok(flash)
}

pub(super) fn activation_zone(tx: &mut Tx, object: &Object, ability: &Ability) -> Result<()> {
    let zones = ability
        .selection
        .as_ref()
        .and_then(|s| s.activation_zones.as_ref());
    if !zones.map_or(object.zone == Zone::Battlefield, |z| {
        z.contains(&object.zone)
    }) {
        return Err(illegal("113.6b", "activationZone"));
    }
    if object.zone != Zone::Battlefield {
        if object.status.face_down
            || object.token
            || matches!(object.zone, Zone::Library | Zone::Stack)
        {
            return Err(unsupported("602.2a", "unsupportedActivationSource"));
        }
        if object.zone == Zone::Hand {
            tx.emit(
                &["602.2a"],
                "revealedAbilitySource",
                json!({"object":object.id,"face":object.front}),
            );
        }
    }
    Ok(())
}

impl Announcement {
    fn append(
        &mut self,
        tx: &mut Tx,
        context: &Context<'_>,
        counts: &mut std::slice::Iter<'_, u8>,
        groups: &[Group],
        effects: &[Effect],
    ) -> Result<()> {
        let mut slots = Vec::new();
        for group in groups {
            tx.spend()?;
            if group.min > group.max || group.max == 0 {
                return Err(Stop::InvalidState {
                    reason: "targetGroupBounds",
                });
            }
            let count = if !context.meets(&group.condition) {
                0
            } else if group.min == group.max {
                group.max
            } else {
                let &n = counts
                    .next()
                    .ok_or_else(|| illegal("601.2c", "groupSize"))?;
                if !count_allowed(group.min, group.max, usize::from(n)) {
                    return Err(illegal("601.2c", "groupSize"));
                }
                n
            };
            let mut prior = Vec::new();
            for position in 0..group.max {
                tx.spend()?;
                if position >= count {
                    slots.push(None);
                    continue;
                }
                let index = self.kinds.len();
                let key = match context.proposal.targets.get(index) {
                    Some(Target::Player(seat)) => target_key(true, u64::from(*seat)),
                    Some(Target::Object(id)) => target_key(false, *id),
                    None => return Err(illegal("601.2c", "targetCount")),
                };
                if !fresh_in_group(&prior, key) {
                    return Err(illegal("115.3", "duplicateGroupTarget"));
                }
                prior.push(key);
                slots.push(Some(index));
                self.kinds.push(group.kind);
            }
        }
        for effect in effects {
            tx.spend()?;
            let mut bound = effect.clone();
            if bind(tx, &mut bound, &slots)? {
                self.effects.push(bound);
            }
        }
        Ok(())
    }
}

// Slots are local to the printed clause, not the concatenated frame.
// An omitted slot must never accidentally address the next clause.
fn bind(tx: &mut Tx, effect: &mut Effect, slots: &[Option<usize>]) -> Result<bool> {
    let subject = |s: &mut Subject| -> Result<bool> {
        let Subject::Target(index) = s else {
            return Ok(true);
        };
        match slots.get(*index) {
            Some(Some(actual)) => {
                *index = *actual;
                Ok(true)
            }
            Some(None) => Ok(false),
            None => Err(Stop::InvalidState {
                reason: "modeTargetIndex",
            }),
        }
    };
    use Effect::*;
    match effect {
        Change { subject: s, .. }
        | Move { subject: s, .. }
        | Destroy { subject: s }
        | Sacrifice { subject: s }
        | Tap { subject: s }
        | Untap { subject: s }
        | Transform { subject: s }
        | Counter { subject: s }
        | Mana { subject: s, .. }
        | Token { subject: s, .. }
        | Modify { subject: s, .. }
        | Mill { subject: s, .. }
        | Discard { subject: s, .. }
        | Scry { subject: s, .. }
        | Surveil { subject: s, .. }
        | ExtraTurn { subject: s }
        | Win { subject: s }
        | Lose { subject: s }
        | Detach { item: s } => subject(s),
        Fight { first, second }
        | Attach {
            item: first,
            host: second,
        }
        | Copy {
            subject: first,
            from: second,
        } => Ok(subject(first)? & subject(second)?),
        Optional { effects } => {
            for mut nested in std::mem::take(effects) {
                tx.spend()?;
                if bind(tx, &mut nested, slots)? {
                    effects.push(nested);
                }
            }
            Ok(!effects.is_empty())
        }
        Skip { .. } | Unsupported { .. } => Ok(true),
        _ => Err(unsupported("601.2c", "unboundModeInstruction")),
    }
}

pub(super) fn announce(
    tx: &mut Tx,
    actor: Seat,
    zone: Zone,
    ability: &Ability,
    proposal: &Proposal,
) -> Result<Announcement> {
    let Some(selection) = &ability.selection else {
        if proposal.selection.is_some() {
            return Err(illegal("601.2b", "unexpectedSelection"));
        }
        let mut effects = ability.effects.clone();
        match (ability.modes.is_empty(), proposal.mode) {
            (true, None) => {}
            (false, Some(i)) if i < ability.modes.len() => {
                effects.extend_from_slice(&ability.modes[i])
            }
            _ => return Err(illegal("601.2b", "mode")),
        }
        if !count_allowed(
            ability.min_targets,
            ability.max_targets,
            proposal.targets.len(),
        ) {
            return Err(illegal("601.2c", "targetCount"));
        }
        return Ok(Announcement {
            effects,
            ..Announcement::default()
        });
    };
    if !ability.modes.is_empty()
        || ability.min_targets != 0
        || ability.max_targets != 0
        || ability.target_kind != TargetKind::Any
        || ability.divide.is_some()
    {
        return Err(unsupported("601.2c", "mixedSelectionSchemas"));
    }
    let defaults = Choices::default();
    let choices = proposal.selection.as_ref().unwrap_or(&defaults);
    if proposal.mode.is_some()
        || !count_allowed(
            selection.min_modes,
            selection.max_modes,
            choices.modes.len(),
        )
    {
        return Err(illegal("601.2b", "modeCount"));
    }
    let context = Context {
        proposal,
        zone,
        your_turn: tx.game.active == actor,
    };
    context.check_costs(tx, ability, selection)?;
    let mut ordered = choices.modes.clone();
    ordered.sort_unstable();
    let mut remaining = selection.budget.unwrap_or(u16::MAX);
    let mut previous = None;
    let mut result = Announcement::default();
    for &index in &ordered {
        tx.spend()?;
        let mode = selection
            .modes
            .get(index)
            .ok_or_else(|| illegal("700.2a", "mode"))?;
        if mode.weight.is_some() && selection.budget.is_none() {
            return Err(Stop::InvalidState {
                reason: "missingModeBudget",
            });
        }
        remaining = occurrence(
            index,
            previous,
            selection.repeat,
            context.meets(&mode.condition),
            mode.weight.unwrap_or(1),
            remaining,
        )
        .ok_or_else(|| illegal("700.2a", "ineligibleMode"))?;
        previous = Some(index);
        if let Some(cost) = &mode.cost {
            result.costs.push(cost.clone());
        }
    }
    let mut counts = choices.counts.iter();
    result.append(
        tx,
        &context,
        &mut counts,
        &selection.groups,
        &ability.effects,
    )?;
    for &index in &ordered {
        let mode = &selection.modes[index];
        result.append(tx, &context, &mut counts, &mode.groups, &mode.effects)?;
    }
    if counts.next().is_some() || result.kinds.len() != proposal.targets.len() {
        return Err(illegal("601.2c", "targetCount"));
    }
    tx.emit(
        &["601.2b", "601.2c", "700.2a", "700.2d", "700.2h", "700.2i"],
        "selectionAnnounced",
        json!({"modes":ordered,"counts":choices.counts,"alternative":proposal.alternative,
            "additional":proposal.additional,"targets":proposal.targets}),
    );
    Ok(result)
}
