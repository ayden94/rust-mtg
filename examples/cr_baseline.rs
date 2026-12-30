//! Recompute the M18 evidence floor from the inventory and passing v8 CLI tests.
//! This runs outside the adjudicator: no coverage label can authorize a play.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::process::{Command, Stdio};

const REVIEWED: &str = "ce3ad64b05dc7cf8b4619930b93fc9af97f3d275";
const CASES: &str = include_str!("../rules/m18.tsv");

#[derive(Deserialize)]
struct Inventory {
    edition: String,
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    audit: Option<Audit>,
    v8: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
struct Audit {
    disposition: Historical,
    probe: Option<String>,
    finding: String,
}

#[derive(Deserialize, Serialize, Copy, Clone)]
#[serde(rename_all = "lowercase")]
enum Historical {
    Partial,
    Unsupported,
    Reference,
    External,
}

#[derive(Serialize, Copy, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Grade {
    Partial,
    Unsupported,
    Unconfirmed,
    Reference,
    External,
}

#[derive(Serialize, Default)]
struct Counts {
    actionable: usize,
    // A passing example cannot establish exhaustive coverage.
    full: usize,
    partial: usize,
    unsupported: usize,
    unconfirmed: usize,
    reference: usize,
    external: usize,
}

impl Counts {
    fn record(&mut self, grade: Grade) {
        match grade {
            Grade::Partial => self.partial += 1,
            Grade::Unsupported => self.unsupported += 1,
            Grade::Unconfirmed => self.unconfirmed += 1,
            Grade::Reference => self.reference += 1,
            Grade::External => self.external += 1,
        }
        self.actionable = self.partial + self.unsupported + self.unconfirmed;
    }
}

#[derive(Serialize, Copy, Clone)]
struct Witness<'a> {
    suite: &'a str,
    case: &'a str,
    outcome: &'a str,
    scope: &'a str,
}

#[derive(Serialize)]
struct Row<'a> {
    id: &'a str,
    historical: Historical,
    baseline_probe_or_finding: &'a str,
    anchored: bool,
    grade: Grade,
    witness: Option<Witness<'a>>,
}

#[derive(Serialize)]
struct Report<'a> {
    reviewed_commit: &'static str,
    edition: &'a str,
    clauses: usize,
    total: Counts,
    chapters: BTreeMap<char, Counts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entries: Option<Vec<Row<'a>>>,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

// Only consume our test helper's records, never libtest's human-readable names
// or the rule IDs echoed in arbitrary events.
fn witnesses<'a>(cases: &'a str, log: &str) -> io::Result<BTreeMap<&'a str, Witness<'a>>> {
    let mut seen = BTreeSet::new();
    for line in log.lines().filter_map(|s| s.strip_prefix("CR_OBS\t")) {
        let fields: Vec<_> = line.split('\t').collect();
        let &[suite, case, status, reason, rule] = fields.as_slice() else {
            return Err(invalid("Malformed CLI observation"));
        };
        match status {
            "applied" | "gameOver" | "illegal" | "choiceRequired" => {
                seen.insert((suite, case, status, "", ""));
            }
            "unsupported" if !matches!(reason, "" | "declaredUnsupportedEffect") => {
                seen.insert((suite, case, status, reason, rule));
            }
            _ => continue,
        }
    }
    let mut result = BTreeMap::new();
    for line in cases.lines() {
        let fields: Vec<_> = line.split('\t').collect();
        let &[ids, suite, case, outcome, scope] = fields.as_slice() else {
            return Err(invalid(format!("Malformed evidence: {line}")));
        };
        if fields.iter().any(|s| s.trim().is_empty()) {
            return Err(invalid(format!("Incomplete evidence: {line}")));
        }
        let witness = Witness {
            suite,
            case,
            outcome,
            scope,
        };
        for id in ids.split_whitespace() {
            let key = match outcome.strip_prefix("unsupported:") {
                Some(reason) => (suite, case, "unsupported", reason, id),
                None => (suite, case, outcome, "", ""),
            };
            if !seen.contains(&key) {
                return Err(invalid(format!(
                    "Missing {outcome} for {id}: {suite}::{case}"
                )));
            }
            if result.insert(id, witness).is_some() {
                return Err(invalid(format!("Duplicate evidence for {id}")));
            }
        }
    }
    Ok(result)
}

fn assess<'a>(inventory: &'a Inventory, cases: &'a str, log: &str) -> io::Result<Report<'a>> {
    let mut evidence = witnesses(cases, log)?;
    let mut rows = Vec::new();
    let mut chapters = BTreeMap::<char, Counts>::new();
    let mut total = Counts::default();
    for entry in &inventory.entries {
        if !entry.id.contains('.') {
            continue;
        }
        let id = entry.id.as_str();
        let audit = entry
            .audit
            .as_ref()
            .ok_or_else(|| invalid(format!("No audit for {id}")))?;
        let anchored = entry.v8.is_some();
        let witness = evidence.remove(id);
        if anchored && witness.is_none() {
            return Err(invalid(format!("No reviewed test for v8 anchor {id}")));
        }
        let grade = match audit.disposition {
            Historical::Reference => Grade::Reference,
            Historical::External => Grade::External,
            Historical::Partial | Historical::Unsupported => match witness {
                None => Grade::Unconfirmed,
                Some(w) if w.outcome.starts_with("unsupported:") => Grade::Unsupported,
                Some(_) => Grade::Partial,
            },
        };
        let chapter = id.chars().next().ok_or_else(|| invalid("Empty clause"))?;
        total.record(grade);
        chapters.entry(chapter).or_default().record(grade);
        rows.push(Row {
            id,
            historical: audit.disposition,
            baseline_probe_or_finding: audit.probe.as_deref().unwrap_or(&audit.finding),
            anchored,
            grade,
            witness,
        });
    }
    if let Some(id) = evidence.keys().next() {
        return Err(invalid(format!("Unknown clause or heading: {id}")));
    }
    Ok(Report {
        reviewed_commit: REVIEWED,
        edition: &inventory.edition,
        clauses: rows.len(),
        total,
        chapters,
        entries: Some(rows),
    })
}

fn cargo(args: &[&str]) -> io::Result<Vec<u8>> {
    let output = Command::new(env!("CARGO"))
        .args(args)
        .env("MTG_CR_OBSERVE", "1")
        .stderr(Stdio::inherit())
        .output()?;
    if !output.status.success() {
        io::stderr().write_all(&output.stdout)?;
        return Err(io::Error::other(format!(
            "cargo {args:?}: {}",
            output.status
        )));
    }
    Ok(output.stdout)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let summary = match (args.next(), args.next()) {
        (None, None) => false,
        (Some(arg), None) if arg == "--summary" => true,
        _ => return Err("usage: cr_baseline [--summary]".into()),
    };
    let bytes = cargo(&[
        "run",
        "--locked",
        "--bin",
        "rust-mtg",
        "--",
        "--cr-inventory",
    ])?;
    let inventory: Inventory = serde_json::from_slice(&bytes)?;
    let log = cargo(&[
        "test",
        "--locked",
        "--test",
        "judge_*",
        "--",
        "--show-output",
    ])?;
    let mut report = assess(&inventory, CASES, std::str::from_utf8(&log)?)?;
    if summary {
        report.entries = None;
    }
    let mut out = io::stdout().lock();
    serde_json::to_writer_pretty(&mut out, &report)?;
    writeln!(out)?;
    Ok(())
}

#[cfg(test)]
#[path = "cr_baseline/tests.rs"]
mod tests;
