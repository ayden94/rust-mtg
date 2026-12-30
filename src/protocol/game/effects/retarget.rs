use super::*;
use crate::judge_retarget19::{accepts_changes, change_count, sufficient_candidates};
use std::collections::HashSet;

fn locate(game: &Game, resolving: &Frame, selector: &StackSubject) -> Result<Option<usize>> {
    match selector {
        StackSubject::Spell(s) => {
            let Some(Target::Object(id)) = subject(game, resolving, s)? else {
                // A targeted spell may have disappeared during resolution.
                if matches!(s, Subject::Target(_)) {
                    return Ok(None);
                }
                return Err(illegal("115.7", "missingSpell"));
            };
            game.stack
                .iter()
                .position(|f| f.spell && f.source == id)
                .map(Some)
                .ok_or_else(|| illegal("115.7", "missingSpell"))
        }
        StackSubject::Ability { index, source } => game
            .stack
            .get(*index)
            .filter(|f| !f.spell && f.source == *source)
            .map(|_| Some(*index))
            .ok_or_else(|| illegal("115.7", "missingAbility")),
    }
}

fn eligible(game: &Game, frame: &Frame, index: usize, target: &Target) -> Result<bool> {
    let kind = frame
        .target_groups
        .get(index)
        .copied()
        .unwrap_or(frame.target_kind);
    if !legal(game, frame, target, kind)? {
        return Ok(false);
    }
    // `legal` already checks the enchant restriction for every host kind.
    // A mutating spell additionally restricts the creature by owner and type.
    if frame.spell && game.object(frame.source)?.status.mutating {
        return Ok(objects21::mutation_host(game, frame.source, target)?.is_some());
    }
    if !frame.spell && *target == Target::Object(frame.source) {
        for effect in &frame.effects {
            if let Effect::Perform { instruction } = effect {
                if matches!(**instruction, mechanics::Instruction::Support { .. }) {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

// Within a group all slots have the same predicate. With at least two
// slots, any fixed points in an assignment of distinct legal candidates
// can be swapped away (the original targets were distinct too).
fn possible(tx: &mut Tx, frame: &Frame, all: bool) -> Result<bool> {
    let mut start = 0;
    while start < frame.targets.len() {
        let mut end = start + 1;
        while end < frame.targets.len()
            && frame.target_group_ids.get(start) == frame.target_group_ids.get(end)
        {
            end += 1;
        }
        let old = &frame.targets[start..end];
        let mut count = 0;
        let players = tx.game.players.len();
        for i in 0..players + tx.game.objects.len() {
            tx.spend()?;
            let candidate = if i < players {
                Target::Player(Seat::try_from(i).map_err(|_| capacity())?)
            } else {
                Target::Object(tx.game.objects[i - players].id)
            };
            if (!all || old.len() == 1) && old.contains(&candidate) {
                continue;
            }
            if eligible(&tx.game, frame, start, &candidate)? {
                count += 1;
                if sufficient_candidates(all, old.len(), count) {
                    break;
                }
            }
        }
        if sufficient_candidates(all, old.len(), count) != all {
            return Ok(!all);
        }
        start = end;
    }
    Ok(all && !frame.targets.is_empty())
}

pub(super) fn apply(tx: &mut Tx, resolving: &Frame, order: &RetargetInstruction) -> Result<()> {
    let Some(index) = locate(&tx.game, resolving, &order.subject)? else {
        return Ok(());
    };
    let mut frame = tx.game.stack[index].clone();
    let (rule, all, one) = match order.kind {
        RetargetKind::ChangeAll => ("115.7a", true, false),
        RetargetKind::ChangeOne => ("115.7b", false, true),
        RetargetKind::ChangeAny => ("115.7c", false, false),
        RetargetKind::ChooseNew => ("115.7d", false, false),
    };
    if order.targets.len() != frame.targets.len() {
        return Err(illegal(rule, "retargetCount"));
    }
    if !frame.target_groups.is_empty() && frame.target_group_ids.is_empty() {
        return Err(unsupported("115.3", "missingTargetGroupIds"));
    }
    if frame.spell {
        frame.last_known = Some(Box::new(definitions::inspect(&tx.game, frame.source)?));
    }
    let mut seen = HashSet::new();
    let mut changed = Vec::with_capacity(order.targets.len());
    for (i, target) in order.targets.iter().enumerate() {
        tx.spend()?;
        if !seen.insert((frame.target_group_ids.get(i), target)) {
            return Err(illegal("115.3", "duplicateGroupTarget"));
        }
        let replacement = *target != frame.targets[i];
        if replacement && !eligible(&tx.game, &frame, i, target)? {
            return Err(illegal(rule, "illegalNewTarget"));
        }
        changed.push(replacement);
    }
    let mut changes = change_count(&changed);
    if !accepts_changes(all, one, frame.targets.len(), changes) {
        if changes > 1 && one || possible(tx, &frame, all)? {
            return Err(illegal(rule, "retargetChanges"));
        }
        changes = 0;
    }
    if changes != 0 {
        let old = std::mem::replace(&mut frame.targets, order.targets.clone());
        hidden22::ward_targets(tx, &mut frame, &old)?;
        tx.game.stack[index].ward_key = frame.ward_key;
        tx.game.stack[index].targets.clone_from(&order.targets);
    }
    tx.emit(
        &[rule, "115.7e", "115.7f", "700.2f"],
        "retarget",
        json!({"index":index,"source":frame.source,"changed":changes}),
    );
    Ok(())
}
