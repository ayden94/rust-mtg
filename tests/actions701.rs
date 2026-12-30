//! A heading witness is a passing CLI scenario, not full credit for its clauses.
use std::collections::BTreeSet;
use std::process::Command;

// Independent transcription of the 2026-11-06 action titles and required
// operation tags. 701.1 introduces the vocabulary; it is not an action.
const ACTIONS: [(&str, &str); 71] = [
    ("Activate", "activate"),
    ("Attach", "attached"),
    ("Behold", "behold"),
    ("Cast", "cast"),
    ("Counter", "countered"),
    ("Create", "tokenCreated"),
    ("Destroy", "destroyed"),
    ("Discard", "discard"),
    ("Double", "doubled"),
    ("Triple", "tripleStats"),
    ("Exchange", "exchangeLifeStat"),
    ("Exile", "exile"),
    ("Fight", "fight"),
    ("Goad", "goad"),
    ("Investigate", "investigate"),
    ("Mill", "millCost"),
    ("Play", "play"),
    ("Regenerate", "regenerated"),
    ("Reveal", "reveal"),
    ("Sacrifice", "sacrificed"),
    ("Scry", "scry"),
    ("Search", "search"),
    ("Shuffle", "shuffle"),
    ("Surveil", "surveil"),
    ("Tap and Untap", "tapStatus"),
    ("Transform", "transformed"),
    ("Convert", "converted"),
    ("Fateseal", "fateseal"),
    ("Clash", "clash"),
    ("Planeswalk", "planeswalked"),
    ("Set in Motion", "schemeSetInMotion"),
    ("Abandon", "schemeAbandoned"),
    ("Proliferate", "proliferate"),
    ("Detain", "detain"),
    ("Populate", "populate"),
    ("Monstrosity", "monstrosity"),
    ("Vote", "voteResult"),
    ("Bolster", "bolster"),
    ("Manifest", "manifest"),
    ("Support", "support"),
    ("Meld", "melded"),
    ("Exert", "exert"),
    ("Explore", "explore"),
    ("Assemble", "assembled"),
    ("Adapt", "adapt"),
    ("Amass", "amass"),
    ("Learn", "learn"),
    ("Venture into the Dungeon", "roomEntered"),
    ("Connive", "connive"),
    ("Open an Attraction", "opened"),
    ("Roll to Visit Your Attractions", "visited"),
    ("Incubate", "incubated"),
    ("The Ring Tempts You", "tempted"),
    ("Face a Villainous Choice", "villainousChoice"),
    ("Time Travel", "timeTravel"),
    ("Discover", "discovered"),
    ("Cloak", "cloak"),
    ("Collect Evidence", "collectEvidence"),
    ("Suspect", "suspect"),
    ("Forage", "forage"),
    ("Manifest Dread", "manifestedDread"),
    ("Endure", "endure"),
    ("Harness", "harness"),
    ("Airbend", "airbent"),
    ("Earthbend", "earthbent"),
    ("Waterbend", "waterbend"),
    ("Blight", "blight"),
    ("Heal", "heal"),
    ("Recruit", "recruit"),
    ("Empower Jace", "empowerJace"),
    ("Assimilate", "assimilated"),
];

fn identifier(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[test]
fn pinned_actions_require_named_passing_cli_witnesses_and_matching_operations() {
    let mut index = include_str!("../rules/cr-20261106.tsv")
        .lines()
        .map(|line| line.split_once('\t').unwrap().1)
        .filter(|id| id.starts_with("701."));
    assert_eq!(index.next(), Some("701.1"));
    let mut rows = include_str!("../rules/actions701.tsv").lines();
    assert_eq!(
        rows.next(),
        Some("id\theading\tclauses\timplementation\twitness\tscope_and_residuals")
    );
    let mut suites = BTreeSet::new();
    let mut cases = BTreeSet::new();
    let mut required = BTreeSet::new();
    for (offset, (name, event)) in ACTIONS.iter().enumerate() {
        let row = rows.next().expect("missing action");
        let fields: Vec<_> = row.split('\t').collect();
        let &[id, title, letters, implementation, witness, scope] = fields.as_slice() else {
            panic!("bad action record: {row}");
        };
        assert_eq!(id, format!("701.{}", offset + 2));
        assert_eq!(index.next(), Some(id));
        assert_eq!(title, *name);
        assert!(!letters.is_empty() && !scope.trim().is_empty(), "{row}");
        for letter in letters.chars() {
            assert!(letter.is_ascii_lowercase());
            assert_eq!(index.next().unwrap(), format!("{id}{letter}"));
        }
        let (module, function) = implementation.split_once("::").unwrap();
        assert!(module.split('/').all(identifier) && identifier(function));
        let source = std::fs::read_to_string(format!("src/protocol/game/{module}.rs")).unwrap();
        assert!(
            source.lines().any(|line| {
                let Some((visibility, rest)) = line.trim_start().split_once("fn ") else {
                    return false;
                };
                if !matches!(
                    visibility,
                    "" | "pub " | "pub(super) " | "pub(in crate::protocol::game) "
                ) {
                    return false;
                }
                rest.strip_prefix(function).is_some_and(|args| {
                    args.starts_with('(') || args.starts_with('<') && args.contains(">(")
                })
            }),
            "{implementation}"
        );
        let (suite, case) = witness.split_once("::").unwrap();
        assert!(suite.starts_with("judge_") && identifier(suite) && identifier(case));
        suites.insert(suite);
        cases.insert(case);
        required.insert(format!("CR_701\t{witness}\t{event}"));
    }
    assert_eq!(index.next(), None);
    assert_eq!(rows.next(), None);
    assert_eq!(required.len(), ACTIONS.len());

    // Run exactly the selected libtest cases. Missing, renamed, ignored and
    // unsupported-only tests cannot supply an applied observation. This
    // integration target is deliberately outside the judge_* namespace.
    let mut cargo = Command::new(env!("CARGO"));
    cargo.args(["test", "--locked", "--offline"]);
    for suite in suites {
        cargo.args(["--test", suite]);
    }
    let output = cargo
        .args(["--", "--exact", "--show-output"])
        .args(cases)
        .env("MTG_ACTIONS701_OBSERVE", "1")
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
        "Missing applied witnesses: {required:#?}"
    );
}
