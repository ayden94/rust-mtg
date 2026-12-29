use super::{Effect, Layer, Modification, Nat, ObjectId, Permanent, RuleText};
use std::collections::HashMap;

type LockedTargets<'a> = HashMap<&'a Nat, Vec<ObjectId>>;

fn targets(effect: &Effect, board: &[Permanent], locked: &LockedTargets<'_>) -> Option<Vec<ObjectId>> {
    if let Some(ids) = locked.get(&effect.id) { return Some(ids.clone()); }
    effect.source.iter().all(|source| board.iter().any(|p| p.object == *source))
        .then(|| board.iter().filter(|p| effect.selector.includes(p)).map(|p| p.object.clone()).collect())
}

fn apply(effect: &Effect, layer: Layer, board: &mut [Permanent], targets: &[ObjectId]) {
    for change in effect.changes.iter().filter(|change| change.layer() == layer) {
        for p in board.iter_mut().filter(|p| targets.contains(&p.object)) {
            change.apply(p);
        }
    }
}

fn footprint(board: &[Permanent], selected: &[ObjectId], old: &str) -> Vec<(bool, Vec<(bool, bool)>)> {
    board.iter().filter(|p| selected.contains(&p.object)).map(|p| (
        p.characteristics.subtypes.iter().any(|subtype| subtype == old),
        p.text.iter().map(|rule| match rule {
            RuleText::WhenSubtypeDies { subtype, token, .. } => (subtype == old, token.subtype == old),
        }).collect(),
    )).collect()
}

fn dependency_edges(layer: Layer, board: &[Permanent], locked: &LockedTargets<'_>, pending: &[&Effect])
    -> Vec<Vec<usize>>
{
    let before: Vec<_> = pending.iter().map(|effect| targets(effect, board, locked)).collect();
    let mut edges = vec![Vec::new(); pending.len()];
    for (prerequisite_index, (&prerequisite, target_ids)) in pending.iter().zip(&before).enumerate() {
        let Some(ids) = target_ids else { continue };
        let mut changed = board.to_vec();
        apply(prerequisite, layer, &mut changed, ids);
        for (index, ((&effect, original), incoming)) in pending.iter().zip(&before).zip(&mut edges).enumerate() {
            if index == prerequisite_index || effect.characteristic_defining != prerequisite.characteristic_defining {
                continue;
            }
            if *original != targets(effect, &changed, locked) || (layer == Layer::Text &&
                original.as_ref().is_some_and(|selected| effect.changes.iter().any(|change| match change {
                    Modification::ReplaceSubtype { old, .. } =>
                        footprint(board, selected, old) != footprint(&changed, selected, old),
                    _ => false,
                })))
            {
                incoming.push(prerequisite_index);
            }
        }
    }
    edges
}

fn reaches(edges: &[Vec<usize>], start: usize, goal: usize) -> bool {
    let mut visited = vec![false; edges.len()];
    let mut frontier = vec![start];
    while let Some(next) = frontier.pop() {
        if next == goal { return true; }
        if !visited[next] {
            visited[next] = true;
            frontier.extend(&edges[next]);
        }
    }
    false
}

pub(in crate::protocol::mechanics) fn evaluate(base: &[Permanent], effects: &[Effect]) -> Vec<Permanent> {
    let mut board = base.to_vec();
    let mut locked = LockedTargets::new();
    for layer in [
        Layer::Copy, Layer::FaceDown, Layer::Control, Layer::Text, Layer::Types, Layer::Colors,
        Layer::Abilities, Layer::DefineStats, Layer::SetStats, Layer::AdjustStats, Layer::SwitchStats,
    ] {
        let mut pending: Vec<_> = effects.iter().filter(|effect|
            effect.changes.iter().any(|change| change.layer() == layer)).collect();
        pending.sort_by(|a, b| b.characteristic_defining.cmp(&a.characteristic_defining)
            .then(a.timestamp.cmp(&b.timestamp)));
        while !pending.is_empty() {
            let edges = dependency_edges(layer, &board, &locked, &pending);
            // Cyclic dependencies are ignored; the sorted order breaks the remaining tie.
            let next = edges.iter().enumerate().position(|(dependent, prerequisites)|
                prerequisites.iter().all(|&other| reaches(&edges, other, dependent))).unwrap_or(0);
            let effect = pending.remove(next);
            if let Some(ids) = targets(effect, &board, &locked) {
                apply(effect, layer, &mut board, &ids);
                locked.insert(&effect.id, ids);
            }
        }
    }
    board
}
