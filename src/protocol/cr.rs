use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{self, Write};
use std::process::ExitCode;

mod areas;
mod audit;
mod links;

const INDEX: &str = include_str!("../../rules/cr-20261106.tsv");
const REVIEWS: &str = include_str!("../../rules/coverage.json");
const AREAS: &str = include_str!("../../rules/areas.json");
const REFERENCES: &str = include_str!("../../rules/references.tsv");
const PREREQUISITES: &str = include_str!("../../rules/prerequisites.json");

pub(super) fn known_rule(id: &str) -> bool {
    static IDS: std::sync::LazyLock<std::collections::HashSet<&'static str>> =
        std::sync::LazyLock::new(|| {
            INDEX
                .lines()
                .filter_map(|row| row.split_once('\t').map(|(_, id)| id))
                .collect()
        });
    IDS.contains(id)
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", tag = "evidence", deny_unknown_fields)]
enum Assessment {
    Kernel { contract: String, test: String },
    Conditional { contract: String, test: String },
    Scenario { test: String },
    Inspection,
    Unsupported,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    ids: Vec<String>,
    module: String,
    scope: String,
    gap: String,
    assessment: Assessment,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Heading,
    Unassessed,
    Partial,
    Unsupported,
}

#[derive(Serialize)]
struct Review<'a> {
    module: &'a str,
    scope: &'a str,
    gap: &'a str,
    #[serde(flatten)]
    assessment: &'a Assessment,
}

#[derive(Serialize)]
struct Entry<'a> {
    id: &'a str,
    line: usize,
    status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    classification: Option<areas::Classification<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    audit: Option<audit::Finding<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    v8: Option<&'a audit::Anchor>,
    links: links::Links<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    review: Option<Review<'a>>,
}

#[derive(Default, Serialize)]
struct Counts {
    clauses: usize,
    unassessed: usize,
    unsupported: usize,
    partial: usize,
    kernel: usize,
    conditional: usize,
    scenario: usize,
    inspection: usize,
}

impl Counts {
    fn record(&mut self, entry: &Entry<'_>) {
        if matches!(entry.status, Status::Heading) {
            return;
        }
        self.clauses += 1;
        match entry.review.as_ref().map(|r| r.assessment) {
            None => self.unassessed += 1,
            Some(Assessment::Unsupported) => self.unsupported += 1,
            Some(Assessment::Kernel { .. }) => self.kernel += 1,
            Some(Assessment::Conditional { .. }) => self.conditional += 1,
            Some(Assessment::Scenario { .. }) => self.scenario += 1,
            Some(Assessment::Inspection) => self.inspection += 1,
        }
        self.partial = self.kernel + self.conditional + self.scenario + self.inspection;
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn valid_id(id: &str) -> bool {
    let (section, clause) = id.split_once('.').unwrap_or((id, ""));
    if !matches!(section.len(), 1 | 3)
        || section.starts_with('0')
        || !section.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    if id == section {
        return true;
    }
    let digits = clause.trim_end_matches(|c: char| c.is_ascii_lowercase());
    section.len() == 3
        && !digits.is_empty()
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit())
}

fn inventory<'a>(index: &'a str, groups: &'a [Group]) -> io::Result<Vec<Entry<'a>>> {
    let mut entries = Vec::new();
    let mut positions = BTreeMap::new();
    let mut previous_line = 0;
    for row in index.lines() {
        let (line, id) = row.split_once('\t').ok_or_else(|| invalid("Bad CR row"))?;
        let line = line.parse::<usize>().map_err(|_| invalid("Bad CR line"))?;
        if line <= previous_line || !valid_id(id) {
            return Err(invalid(format!("Invalid CR index at line {line}")));
        }
        previous_line = line;
        if positions.insert(id, entries.len()).is_some() {
            return Err(invalid(format!("Duplicate CR identifier: {id}")));
        }
        entries.push(Entry {
            id,
            line,
            status: if id.contains('.') {
                Status::Unassessed
            } else {
                Status::Heading
            },
            classification: None,
            audit: None,
            v8: None,
            links: links::Links::default(),
            review: None,
        });
    }
    for group in groups {
        let missing_evidence = match &group.assessment {
            Assessment::Kernel { contract, test } | Assessment::Conditional { contract, test } => {
                contract.trim().is_empty() || test.trim().is_empty()
            }
            Assessment::Scenario { test } => test.trim().is_empty(),
            Assessment::Inspection | Assessment::Unsupported => false,
        };
        if group.ids.is_empty()
            || missing_evidence
            || [&group.module, &group.scope, &group.gap]
                .iter()
                .any(|s| s.trim().is_empty())
        {
            return Err(invalid("Incomplete CR review"));
        }
        for id in &group.ids {
            let position = positions
                .get(id.as_str())
                .ok_or_else(|| invalid(format!("Unknown CR review: {id}")))?;
            let entry = &mut entries[*position];
            if !matches!(entry.status, Status::Unassessed) {
                return Err(invalid(format!("Heading or duplicate CR review: {id}")));
            }
            entry.status = match group.assessment {
                Assessment::Unsupported => Status::Unsupported,
                _ => Status::Partial,
            };
            entry.review = Some(Review {
                module: &group.module,
                scope: &group.scope,
                gap: &group.gap,
                assessment: &group.assessment,
            });
        }
    }
    Ok(entries)
}

#[derive(Serialize)]
struct Report<'a> {
    edition: &'static str,
    audit: audit::Summary<'a>,
    total: Counts,
    chapters: BTreeMap<&'a str, Counts>,
    routes: BTreeMap<areas::Route, Counts>,
    links: links::Totals,
    #[serde(skip_serializing_if = "Option::is_none")]
    priorities: Option<links::Priorities<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    areas: Option<BTreeMap<&'a str, Counts>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entries: Option<Vec<Entry<'a>>>,
}

pub(super) fn run(mut args: impl Iterator<Item = OsString>) -> io::Result<ExitCode> {
    let selector = args
        .next()
        .map(|arg| arg.into_string().map_err(|_| invalid("Expected CR ID")))
        .transpose()?;
    let area = if selector.as_deref() == Some("--area") {
        Some(
            args.next()
                .and_then(|arg| arg.into_string().ok())
                .ok_or_else(|| invalid("Expected CR area name"))?,
        )
    } else {
        None
    };
    if args.next().is_some() {
        return Err(invalid("Unexpected CR inventory argument"));
    }
    let groups: Vec<Group> = serde_json::from_str(REVIEWS)?;
    let areas: Vec<areas::Area> = serde_json::from_str(AREAS)?;
    let requirements: Vec<links::Requirement> = serde_json::from_str(PREREQUISITES)?;
    let mut entries = inventory(INDEX, &groups)?;
    let routes = areas::classify(&mut entries, &areas)?;
    let anchors = audit::anchors()?;
    let audit = audit::attach(&mut entries, &anchors)?;
    let links = links::connect(&mut entries, REFERENCES, &requirements)?;
    let mut total = Counts::default();
    let mut chapters = BTreeMap::<&str, Counts>::new();
    for entry in &entries {
        total.record(entry);
        chapters.entry(&entry.id[..1]).or_default().record(entry);
    }
    if entries.len() != 3340 || total.clauses != 3183 || chapters.len() != 9 {
        return Err(invalid("Incomplete 2026-11-06 CR inventory"));
    }
    // Select only after computing edition-wide totals. No prefix inheritance:
    // a move proof about 400.7 says nothing about its individual exceptions.
    let mut priorities = None;
    let mut areas_summary = None;
    let entries = match selector.as_deref() {
        None => Some(entries),
        Some("--summary") => None,
        Some("--v8") => {
            entries.retain(|entry| entry.v8.is_some());
            Some(entries)
        }
        Some("--priorities") => {
            priorities = Some(links::priorities(&entries));
            None
        }
        Some("--areas") => {
            let mut counts = BTreeMap::<&str, Counts>::new();
            for entry in &entries {
                if let Some(class) = &entry.classification {
                    counts.entry(&class.area.name).or_default().record(entry);
                }
            }
            areas_summary = Some(counts);
            None
        }
        Some("--area") => {
            entries.retain(|entry| {
                entry.classification.as_ref().map(|c| &c.area.name) == area.as_ref()
            });
            if entries.is_empty() {
                return Err(invalid("Unknown CR area"));
            }
            Some(entries)
        }
        Some(id) => {
            entries.retain(|entry| entry.id == id);
            if entries.is_empty() {
                return Err(invalid(format!("Unknown CR ID: {id}")));
            }
            Some(entries)
        }
    };
    let report = Report {
        edition: "2026-11-06",
        audit,
        total,
        chapters,
        routes,
        links,
        priorities,
        areas: areas_summary,
        entries,
    };
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &report)?;
    writeln!(stdout)?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_rejects_ambiguous_or_malformed_source_indexes() {
        for index in [
            "2\t400.7\n3\t400.7",
            "2\t400.7\n1\t400.7a",
            "2\t400.7.a",
            "2\t400.7a1",
            "2\t40.7",
            "2\t400.",
        ] {
            let result = inventory(index, &[]);

            assert!(result.is_err(), "accepted {index:?}");
        }
    }

    #[test]
    fn inventory_rejects_heading_unknown_or_duplicate_review_targets() {
        let index = "1\t400\n3\t400.7\n5\t400.7a";
        for ids in [vec!["400"], vec!["400.70"], vec!["400.7", "400.7"]] {
            let group = Group {
                ids: ids.into_iter().map(String::from).collect(),
                module: "src/zone_kernel.rs".into(),
                scope: "Ordinary objects".into(),
                gap: "Permanent spells".into(),
                assessment: Assessment::Inspection,
            };

            let result = inventory(index, std::slice::from_ref(&group));

            assert!(result.is_err(), "accepted {:?}", group.ids);
        }
    }
}
