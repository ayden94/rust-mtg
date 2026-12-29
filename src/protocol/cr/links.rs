use super::{invalid, Entry, Status};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Requirement {
    consumer: String,
    needs: Vec<String>,
    anchor: String,
    reason: String,
}

#[derive(Serialize)]
pub(super) struct Dependency<'a> {
    id: &'a str,
    anchor: &'a str,
    reason: &'a str,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Links<'a> {
    cites: Vec<&'a str>,
    cited_by: Vec<&'a str>,
    requires: Vec<Dependency<'a>>,
    required_by: Vec<Dependency<'a>>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Totals {
    citations: usize,
    prerequisites: usize,
    shared_pairs: usize,
}

pub(super) fn connect<'a>(
    entries: &mut [Entry<'a>],
    citations: &str,
    requirements: &'a [Requirement],
) -> io::Result<Totals> {
    let positions: BTreeMap<_, _> = entries.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
    let position = |id: &str| {
        positions
            .get(id)
            .copied()
            .ok_or_else(|| invalid(format!("Unknown CR endpoint: {id}")))
    };
    let mut totals = Totals::default();
    let mut sources = BTreeSet::new();
    for row in citations.lines() {
        let (source, targets) = row
            .split_once('\t')
            .ok_or_else(|| invalid("Bad CR citation row"))?;
        let i = position(source)?;
        if !sources.insert(source) || !source.contains('.') || targets.is_empty() {
            return Err(invalid(format!("Invalid CR citation source: {source}")));
        }
        for target in targets.split(' ') {
            let j = position(target)?;
            if i == j || entries[i].links.cites.contains(&target) {
                return Err(invalid(format!("Invalid citation {source} -> {target}")));
            }
            entries[i].links.cites.push(entries[j].id);
            entries[j].links.cited_by.push(entries[i].id);
            totals.citations += 1;
        }
    }
    // Requirements are reviewed per execution path. Neither citations nor
    // inherited section labels can create a requirement automatically.
    let mut pairs = BTreeSet::new();
    for rule in requirements {
        let i = position(&rule.consumer)?;
        if rule.needs.is_empty() || rule.reason.trim().is_empty() || rule.anchor.trim().is_empty() {
            return Err(invalid(format!("Missing evidence for {}", rule.consumer)));
        }
        for target in &rule.needs {
            let j = position(target)?;
            if i == j
                || !pairs.insert((i, j))
                || !matches!(entries[i].status, Status::Partial)
                || !matches!(entries[j].status, Status::Partial)
            {
                return Err(invalid(format!(
                    "Invalid prerequisite {} -> {target}",
                    rule.consumer
                )));
            }
            let edge = |id| Dependency {
                id,
                anchor: &rule.anchor,
                reason: &rule.reason,
            };
            let (from, to) = (entries[i].id, entries[j].id);
            entries[i].links.requires.push(edge(to));
            entries[j].links.required_by.push(edge(from));
            totals.prerequisites += 1;
            if entries[i].links.cites.contains(&to) {
                totals.shared_pairs += 1;
            }
        }
    }
    Ok(totals)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Rank<'a> {
    id: &'a str,
    area: &'a str,
    status: Status,
    citations: usize,
    consumers: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Priorities<'a> {
    most_cited: Vec<Rank<'a>>,
    most_required: Vec<Rank<'a>>,
    review_next: Vec<Rank<'a>>,
}

pub(super) fn priorities<'a>(entries: &[Entry<'a>]) -> Priorities<'a> {
    // Stable sort retains source order for ties. Section citations stay
    // attached to their headings and never boost all children of a section.
    let rank = |by_execution: bool, unassessed_only: bool| {
        let mut rows: Vec<_> = entries
            .iter()
            .filter_map(|entry| {
                let area = entry.classification.as_ref()?.area.name.as_str();
                if unassessed_only && !matches!(entry.status, Status::Unassessed) {
                    return None;
                }
                let citations = entry.links.cited_by.len();
                let consumers = entry.links.required_by.len();
                let score = if by_execution { consumers } else { citations };
                (score > 0).then_some(Rank {
                    id: entry.id,
                    area,
                    status: entry.status,
                    citations,
                    consumers,
                })
            })
            .collect();
        rows.sort_by_key(|item| {
            std::cmp::Reverse(if by_execution {
                item.consumers
            } else {
                item.citations
            })
        });
        rows.truncate(10);
        rows
    };
    Priorities {
        most_cited: rank(false, false),
        most_required: rank(true, false),
        review_next: rank(false, true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn citation_graph_rejects_bad_sources_targets_and_repeated_edges() {
        for citation in [
            "100\t100.1",
            "100.1\t100.1",
            "100.1\t100.2 100.2",
            "100.1\t100.2\n100.1\t100",
            "100.1\t900",
        ] {
            let mut entries = super::super::inventory("1\t100\n2\t100.1\n3\t100.2", &[]).unwrap();

            assert!(connect(&mut entries, citation, &[]).is_err(), "{citation}");
        }
    }

    #[test]
    fn citation_is_not_evidence_for_an_unreviewed_prerequisite() {
        let mut entries = super::super::inventory("1\t100.1\n2\t100.2", &[]).unwrap();
        entries[0].status = Status::Partial;
        let requirements = [Requirement {
            consumer: "100.1".into(),
            needs: vec!["100.2".into()],
            anchor: "src/turn.rs#end_step".into(),
            reason: "Test transition".into(),
        }];

        let result = connect(&mut entries, "100.1\t100.2", &requirements);

        assert!(result.is_err());
    }
}
