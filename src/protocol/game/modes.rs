use super::*;
use crate::judge_modes::{count_allowed, eligible, fresh_in_group, occurrence, target_key};
use serde::Serialize;

mod external;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Chooser {
    Controller,
    Opponent,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    #[serde(skip_serializing_if = "Option::is_none")]
    chooser: Option<Chooser>,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    divisions: Vec<Vec<u64>>,
}

pub(super) fn keyword_modes(a: &mut Ability, p: &Proposal, power: &price23::Power) -> Result<()> {
    use price23::Power;
    let s = a.selection.as_mut().ok_or(Stop::InvalidState {
        reason: "missingModes",
    })?;
    if matches!(s.chooser, Some(Chooser::Opponent)) || s.repeat {
        return Err(unsupported("700.2", "keywordModeChooser"));
    }
    let all = u8::try_from(s.modes.len()).map_err(|_| capacity())?;
    match power {
        Power::Entwine { cost } => {
            s.min_modes = all;
            s.max_modes = all;
            a.mandatory.push(cost.clone());
        }
        Power::Escalate { cost } => {
            let n = p.selection.as_ref().map_or(0, |c| c.modes.len());
            if n == 0 || n > s.modes.len() {
                return Err(illegal("702.120a", "modeCount"));
            }
            for _ in 1..n {
                a.mandatory.push(cost.clone());
            }
        }
        Power::Spree | Power::Tiered => {
            if s.modes.iter().any(|m| m.cost.is_none()) {
                return Err(Stop::InvalidState {
                    reason: "missingModeCost",
                });
            }
            s.min_modes = 1;
            s.max_modes = if matches!(power, Power::Tiered) {
                1
            } else {
                all
            };
        }
        _ => {
            return Err(Stop::InvalidState {
                reason: "modalProfile",
            })
        }
    }
    Ok(())
}

mod permissions;
pub use permissions::Permission;
pub(super) use permissions::{casting_window, grant, land_access};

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
    #[serde(skip_serializing_if = "Option::is_none")]
    divide: Option<Division>,
    #[serde(default)]
    condition: Condition,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Division {
    kind: Change,
    amount: u64,
}

#[derive(Default)]
pub(super) struct Announcement {
    divisions: usize,
    pub effects: Vec<Effect>,
    pub kinds: Vec<TargetKind>,
    pub group_ids: Vec<usize>,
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

// Non-battlefield activations require explicit zone permissions.

pub(super) fn activation_zone(tx: &mut Tx, object: &Object, ability: &Ability) -> Result<()> {
    if !allows_activation_zone(ability, object.zone, Zone::Battlefield) {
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

pub(super) fn allows_activation_zone(ability: &Ability, zone: Zone, default: Zone) -> bool {
    ability
        .selection
        .as_ref()
        .and_then(|s| s.activation_zones.as_ref())
        .map_or(zone == default, |zones| zones.contains(&zone))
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
            if let Some(split) = &group.divide {
                if count > 0 {
                    let parts = context
                        .proposal
                        .selection
                        .as_ref()
                        .and_then(|s| s.divisions.get(self.divisions))
                        .ok_or_else(|| illegal("601.2d", "missingGroupDivision"))?;
                    if parts.len() != usize::from(count)
                        || !crate::judge_casting::exact_division(split.amount, parts)
                    {
                        return Err(illegal("601.2d", "groupDivision"));
                    }
                    self.divisions += 1;
                    self.effects.push(Effect::GroupDistribution {
                        kind: split.kind,
                        amount: split.amount,
                        first: self.kinds.len(),
                        shares: parts.clone(),
                    });
                }
            }
            let mut prior = Vec::new();
            let group_id = self.group_ids.last().map_or(0, |id| id + 1);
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
                self.group_ids.push(group_id);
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
pub(super) fn bind(tx: &mut Tx, effect: &mut Effect, slots: &[Option<usize>]) -> Result<bool> {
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
        Status22 { instruction } => subject(&mut instruction.subject),
        Action { instruction } => instruction.bind(subject),
        Identity22 { instruction } => instruction.bind(subject),
        CounterAbility { .. } => Ok(true),
        Retarget { instruction } => match &mut instruction.subject {
            StackSubject::Spell(s) => subject(s),
            StackSubject::Ability { .. } => Ok(true),
        },
        Change { subject: s, .. }
        | PermitCast { subject: s, .. }
        | Move { subject: s, .. }
        | Blink { subject: s }
        | Destroy { subject: s }
        | Sacrifice { subject: s, .. }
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
            ..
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
    frame: &Frame,
    zone: Zone,
    tax: u64,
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
    let external = matches!(selection.chooser, Some(Chooser::Opponent));
    if external && (!choices.modes.is_empty() || proposal.mode.is_some()) {
        return Err(illegal("700.2e", "controllerMode"));
    }
    if proposal.mode.is_some()
        || !external
            && !count_allowed(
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
        your_turn: tx.game.active_player(frame.controller),
    };
    context.check_costs(tx, ability, selection)?;
    let mut ordered = if external {
        external::choose(tx, frame, tax, ability, selection, &context)?
    } else {
        choices.modes.clone()
    };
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
    if result.divisions != choices.divisions.len() {
        return Err(illegal("601.2d", "unusedGroupDivision"));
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
