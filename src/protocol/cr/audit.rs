//! Baseline review of v1-v7. The original proof-evidence tiers remain
//! independent: a finding and a proposed check are not a test or a proof.
use super::{invalid, Entry, Status};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io;

const FILES: &[&str] = &[
    include_str!("../../../rules/audit/100-106.tsv"),
    include_str!("../../../rules/audit/107-112.tsv"),
    include_str!("../../../rules/audit/113-119.tsv"),
    include_str!("../../../rules/audit/120-123.tsv"),
    include_str!("../../../rules/audit/200-213.tsv"),
    include_str!("../../../rules/audit/300-315.tsv"),
    include_str!("../../../rules/audit/400-408.tsv"),
    include_str!("../../../rules/audit/500-514.tsv"),
    include_str!("../../../rules/audit/602-608.tsv"),
    include_str!("../../../rules/audit/609-616.tsv"),
    include_str!("../../../rules/audit/700.tsv"),
    include_str!("../../../rules/audit/701a.tsv"),
    include_str!("../../../rules/audit/701b.tsv"),
    include_str!("../../../rules/audit/702a.tsv"),
    include_str!("../../../rules/audit/702b.tsv"),
    include_str!("../../../rules/audit/702c.tsv"),
    include_str!("../../../rules/audit/702d.tsv"),
    include_str!("../../../rules/audit/702e.tsv"),
    include_str!("../../../rules/audit/703-712.tsv"),
    include_str!("../../../rules/audit/713-734.tsv"),
    include_str!("../../../rules/audit/800-811.tsv"),
    include_str!("../../../rules/audit/900-905.tsv"),
];

#[derive(Serialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum Disposition {
    Partial,
    Unsupported,
    Reference,
    External,
}

#[derive(Serialize)]
pub(super) struct Finding<'a> {
    disposition: Disposition,
    module: &'a str,
    finding: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    probe: Option<&'a str>,
}

#[derive(Default, Serialize)]
struct Counts {
    partial: usize,
    unsupported: usize,
    reference: usize,
    external: usize,
}

impl Counts {
    fn add(&mut self, disposition: Disposition) {
        match disposition {
            Disposition::Partial => self.partial += 1,
            Disposition::Unsupported => self.unsupported += 1,
            Disposition::Reference => self.reference += 1,
            Disposition::External => self.external += 1,
        }
    }
}

#[derive(Serialize)]
pub(super) struct Summary<'a> {
    baseline: &'static str,
    total: Counts,
    chapters: BTreeMap<&'a str, Counts>,
    v8_anchors: usize,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Anchor {
    #[serde(skip_serializing)]
    ids: Vec<String>,
    module: String,
    test: String,
    kernel: String,
    scope: String,
    limit: String,
}

pub(super) fn anchors() -> io::Result<Vec<Anchor>> {
    Ok(serde_json::from_str(include_str!(
        "../../../rules/v8.json"
    ))?)
}

fn row<'a>(id: &str, line: &'a str) -> io::Result<Finding<'a>> {
    let mut fields = line.split('\t');
    let (Some(key), Some(grade), Some(module), Some(finding), Some(probe), None) = (
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
        fields.next(),
    ) else {
        return Err(invalid(format!("Malformed CR assessment at {id}")));
    };
    if key != id
        || !module.starts_with("src/")
        || !module.ends_with(".rs")
        || module.contains("..")
        || finding.trim().is_empty()
        || probe.trim().is_empty()
    {
        return Err(invalid(format!(
            "Invalid assessment: expected {id}, got {key}"
        )));
    }
    let disposition = match grade {
        "partial" => Disposition::Partial,
        "unsupported" => Disposition::Unsupported,
        "reference" => Disposition::Reference,
        "external" => Disposition::External,
        _ => return Err(invalid(format!("Unknown disposition for {id}"))),
    };
    Ok(Finding {
        disposition,
        module,
        finding,
        probe: Some(probe),
    })
}

pub(super) fn attach<'a>(
    entries: &mut [Entry<'a>],
    anchors: &'a [Anchor],
) -> io::Result<Summary<'a>> {
    let mut rows = FILES.iter().flat_map(|file| file.lines());
    let mut evidence = BTreeMap::new();
    for anchor in anchors {
        if anchor.ids.is_empty()
            || [
                &anchor.module,
                &anchor.test,
                &anchor.kernel,
                &anchor.scope,
                &anchor.limit,
            ]
            .iter()
            .any(|s| s.trim().is_empty())
        {
            return Err(invalid("Incomplete v8 evidence"));
        }
        for id in &anchor.ids {
            if evidence.insert(id.as_str(), anchor).is_some() {
                return Err(invalid(format!("Duplicate v8 evidence: {id}")));
            }
        }
    }
    let mut summary = Summary {
        baseline: "281aa3e",
        total: Counts::default(),
        chapters: BTreeMap::new(),
        v8_anchors: evidence.len(),
    };
    for entry in entries {
        if matches!(entry.status, Status::Heading) {
            continue;
        }
        let finding = if let Some(review) = &entry.review {
            let unsupported = matches!(entry.status, Status::Unsupported);
            Finding {
                disposition: if unsupported {
                    Disposition::Unsupported
                } else {
                    Disposition::Partial
                },
                module: review.module,
                finding: if unsupported {
                    review.gap
                } else {
                    review.scope
                },
                probe: None,
            }
        } else {
            let line = rows
                .next()
                .ok_or_else(|| invalid(format!("Missing assessment: {}", entry.id)))?;
            row(entry.id, line)?
        };
        summary.total.add(finding.disposition);
        summary
            .chapters
            .entry(&entry.id[..1])
            .or_default()
            .add(finding.disposition);
        entry.audit = Some(finding);
        entry.v8 = evidence.remove(entry.id);
    }
    if let Some(id) = evidence.keys().next() {
        return Err(invalid(format!("Unknown v8 clause: {id}")));
    }
    if rows.next().is_some() {
        return Err(invalid("Unexpected extra CR assessment"));
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audit_rejects_misaligned_and_unsubstantiated_findings() {
        for line in [
            "400.7b\tpartial\tsrc/zone_kernel.rs\tMovement\tCheck a second move",
            "400.7a\tproved\tsrc/zone_kernel.rs\tMovement\tCheck a second move",
            "400.7a\tunsupported\tsrc/zone_kernel.rs\t\tCheck a second move",
            "400.7a\treference\tsrc/zone_kernel.rs\tTerminology\t",
        ] {
            assert!(row("400.7a", line).is_err());
        }
    }
}
