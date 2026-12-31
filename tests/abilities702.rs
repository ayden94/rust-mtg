//! The ledger is an executable index, not a count of proven clauses.
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

fn pinned_sections() -> BTreeMap<&'static str, String> {
    let mut sections = BTreeMap::<&str, String>::new();
    for row in include_str!("../rules/cr-20261106.tsv").lines() {
        let id = row.split_once('\t').unwrap().1;
        if !id.starts_with("702.") {
            continue;
        }
        if let Some(offset) = id.find(|c: char| c.is_ascii_lowercase()) {
            let (section, letter) = id.split_at(offset);
            sections.get_mut(section).unwrap().push_str(letter);
        } else {
            assert!(sections.insert(id, String::new()).is_none());
        }
    }
    sections.remove("702.1").unwrap();
    sections
}

fn identifier(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[test]
fn ability_witnesses_produce_the_recorded_events_and_rejections() {
    let mut sections = pinned_sections();
    let mut ledger = include_str!("../rules/abilities702.tsv").lines();
    assert_eq!(
        ledger.next(),
        Some("id\theading\tclauses\twitness\tobservations\tscope_and_residuals")
    );
    let mut suites = BTreeSet::new();
    let mut cases = BTreeSet::new();
    let mut required = BTreeMap::new();
    let mut previous = 1;
    for row in ledger {
        let fields: Vec<_> = row.split('\t').collect();
        let &[id, title, letters, witness, observations, scope] = fields.as_slice() else {
            panic!("invalid ability record: {row}");
        };
        let number = id.strip_prefix("702.").unwrap().parse::<u16>().unwrap();
        assert!(number > previous, "{id}");
        previous = number;
        assert_eq!(sections.remove(id).as_deref(), Some(letters), "{id}");
        assert!(!title.trim().is_empty() && !scope.trim().is_empty(), "{id}");
        let (suite, case) = witness.split_once("::").unwrap();
        assert!(suite.starts_with("judge_") && identifier(suite));
        assert!(case.split("::").all(identifier), "{case}");
        suites.insert(suite);
        cases.insert(case);
        assert!(
            observations.split(',').any(identifier),
            "{id}: no positive event"
        );
        for tag in observations.split(',') {
            assert!(identifier(tag.strip_prefix('!').unwrap_or(tag)), "{tag}");
            required
                .entry(format!("CR_702\t{witness}\t{tag}"))
                .or_insert_with(Vec::new)
                .push(id);
        }
    }
    // M23a covers 25 headings. Leave the other 170 explicitly ungraded.
    assert_eq!(sections.len(), 170);

    let mut cargo = Command::new(env!("CARGO"));
    cargo.args(["test", "--locked", "--offline"]);
    for suite in suites {
        cargo.args(["--test", suite]);
    }
    let output = cargo
        .args(["--", "--exact", "--show-output"])
        .args(cases)
        .env("MTG_ABILITIES702_OBSERVE", "1")
        .output()
        .unwrap();
    let log = String::from_utf8(output.stdout).unwrap();
    assert!(
        output.status.success(),
        "{}\n{log}",
        String::from_utf8_lossy(&output.stderr)
    );
    for line in log.lines() {
        required.remove(line);
    }
    assert!(
        required.is_empty(),
        "Missing ability evidence: {required:#?}"
    );
}
