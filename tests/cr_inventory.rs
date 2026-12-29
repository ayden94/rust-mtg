use serde_json::Value;
use std::collections::HashSet;
use std::path::Path;
use std::process::Command;

fn report(args: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .arg("--cr-inventory")
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.stderr);
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn exact_rule_lookup_does_not_inherit_a_parent_proof() {
    let parent = report(&["400.7"]);
    let exception = report(&["400.7a"]);
    let late_suffix = report(&["704.5aa"]);

    assert_eq!(parent["entries"].as_array().unwrap().len(), 1);
    assert_eq!(parent["entries"][0]["review"]["contract"], "move_one");
    assert_eq!(exception["entries"][0]["status"], "unassessed");
    assert!(exception["entries"][0].get("review").is_none());
    assert_eq!(late_suffix["entries"][0]["id"], "704.5aa");
    assert_eq!(late_suffix["entries"][0]["status"], "unsupported");
    assert_eq!(parent["total"], exception["total"]);
}

#[test]
fn invalid_inventory_queries_emit_no_partial_report() {
    for args in [
        vec!["400.7000"],
        vec!["400.7", "400.7a"],
        vec!["--unknown"],
        vec!["--area"],
        vec!["--area", "unknown"],
        vec!["--area", "casting", "601.2a"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
            .arg("--cr-inventory")
            .args(args)
            .output()
            .unwrap();

        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}

#[test]
fn area_lookup_partitions_all_clauses_without_granting_coverage() {
    let areas = report(&["--areas"]);
    let casting = report(&["--area", "casting"]);
    let full = report(&[]);
    let entries = full["entries"].as_array().unwrap();

    for entry in entries {
        if entry["status"] == "heading" {
            assert!(entry.get("classification").is_none());
            continue;
        }
        let class = &entry["classification"];
        let name = class["name"].as_str().unwrap();
        assert!(areas["areas"].get(name).is_some());
        assert!(Path::new(class["anchor"].as_str().unwrap()).is_file());
        if entry["status"] == "unassessed" {
            assert!(entry.get("review").is_none());
        }
    }
    for partition in ["routes", "areas"] {
        for (field, count) in full["total"].as_object().unwrap() {
            let sum: u64 = areas[partition]
                .as_object()
                .unwrap()
                .values()
                .map(|item| item[field].as_u64().unwrap())
                .sum();
            assert_eq!(count, sum, "{partition}.{field}");
        }
    }
    let rows = casting["entries"].as_array().unwrap();
    assert_eq!(rows.len(), areas["areas"]["casting"]["clauses"]);
    assert!(rows
        .iter()
        .all(|e| e["classification"]["name"] == "casting"));
    assert_eq!(casting["total"], full["total"]);
}

#[test]
fn ranges_include_intermediate_steps_but_not_unrelated_exceptions_or_deck_sizes() {
    let full = report(&[]);
    let entries = full["entries"].as_array().unwrap();
    let links = |id: &str| &entries.iter().find(|e| e["id"] == id).unwrap()["links"];

    let cites = links("602.2b")["cites"].as_array().unwrap();
    assert!(cites.contains(&Value::from("601.2f")));
    assert!(!cites.contains(&Value::from("601.2a")));
    assert!(links("601.2f")["citedBy"]
        .as_array()
        .unwrap()
        .contains(&Value::from("602.2b")));
    assert!(!links("903.13g")["cites"]
        .as_array()
        .unwrap()
        .contains(&Value::from("903.9b")));
    for id in ["903.5a", "702.124b"] {
        assert!(!links(id)["cites"]
            .as_array()
            .unwrap()
            .contains(&Value::from("100")));
    }
}

#[test]
fn citations_and_execution_edges_are_independent_and_reversible() {
    let full = report(&[]);
    let entries: std::collections::BTreeMap<_, _> = full["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| (e["id"].as_str().unwrap(), &e["links"]))
        .collect();
    let mut shared = 0;
    let mut counts = [0; 4];

    for (id, links) in &entries {
        let list = |key: &str| links[key].as_array().unwrap();
        for (i, key) in ["cites", "citedBy", "requires", "requiredBy"]
            .iter()
            .enumerate()
        {
            counts[i] += list(key).len();
        }
        for target in list("cites") {
            assert!(entries[target.as_str().unwrap()]["citedBy"]
                .as_array()
                .unwrap()
                .contains(&Value::from(*id)));
        }
        for edge in list("requires") {
            let target = edge["id"].as_str().unwrap();
            let (path, _) = edge["anchor"].as_str().unwrap().split_once('#').unwrap();
            assert!(Path::new(path).is_file());
            assert!(entries[target]["requiredBy"]
                .as_array()
                .unwrap()
                .iter()
                .any(|reverse| reverse["id"] == *id
                    && reverse["anchor"] == edge["anchor"]
                    && reverse["reason"] == edge["reason"]));
            shared += usize::from(list("cites").contains(&edge["id"]));
        }
    }
    assert_eq!(counts[0], counts[1]);
    assert_eq!(counts[2], counts[3]);
    assert_eq!(counts[0], full["links"]["citations"]);
    assert_eq!(counts[2], full["links"]["prerequisites"]);
    assert_eq!(shared, full["links"]["sharedPairs"]);
    assert!(0 < shared && shared < counts[2] && shared < counts[0]);
}

#[test]
fn priorities_rank_independent_counts_and_filter_reviewed_rules() {
    let full = report(&[]);
    let ranking = report(&["--priorities"]);
    for (key, metric) in [
        ("mostCited", "citedBy"),
        ("mostRequired", "requiredBy"),
        ("reviewNext", "citedBy"),
    ] {
        let mut entries: Vec<_> = full["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["status"] != "heading")
            .filter(|e| key != "reviewNext" || e["status"] == "unassessed")
            .filter(|e| !e["links"][metric].as_array().unwrap().is_empty())
            .collect();
        entries.sort_by_key(|e| std::cmp::Reverse(e["links"][metric].as_array().unwrap().len()));
        let ranks = ranking["priorities"][key].as_array().unwrap();
        assert_eq!(ranks.len(), entries.len().min(10));
        for (rank, entry) in ranks.iter().zip(entries) {
            assert_eq!(rank["id"], entry["id"]);
            assert_eq!(
                rank["citations"],
                entry["links"]["citedBy"].as_array().unwrap().len()
            );
            assert_eq!(
                rank["consumers"],
                entry["links"]["requiredBy"].as_array().unwrap().len()
            );
        }
    }
}

#[test]
fn v8_anchors_do_not_rewrite_historical_unsupported_or_grant_full_coverage() {
    let report = report(&["--v8"]);
    let entries = report["entries"].as_array().unwrap();
    let redirect = entries.iter().find(|e| e["id"] == "400.3").unwrap();

    assert_eq!(redirect["audit"]["disposition"], "unsupported");
    assert_eq!(redirect["v8"]["kernel"], "src/judge_zones.rs#destination");
    assert_eq!(entries.len(), report["audit"]["v8_anchors"]);
    for row in entries {
        let evidence = &row["v8"];
        for field in ["module", "test", "kernel"] {
            let path = evidence[field].as_str().unwrap().split('#').next().unwrap();
            assert!(Path::new(path).is_file(), "{path}");
        }
        assert!(evidence["limit"].is_string());
        assert!(evidence.get("verified").is_none());
    }
}

#[test]
fn baseline_audit_distinguishes_unmodeled_exceptions_from_missing_test_evidence() {
    let full = report(&[]);
    let entries = full["entries"].as_array().unwrap();

    let exception = entries.iter().find(|r| r["id"] == "400.7a").unwrap();
    assert_eq!(exception["audit"]["disposition"], "unsupported");
    assert_eq!(exception["status"], "unassessed");
    assert!(exception["audit"]["probe"].is_string());
    for row in entries {
        if row["status"] == "heading" {
            assert!(row.get("audit").is_none());
        } else {
            let finding = &row["audit"];
            assert!(Path::new(finding["module"].as_str().unwrap()).is_file());
            assert!(finding["finding"].is_string());
            if row["status"] == "unassessed" {
                assert!(finding["probe"].is_string());
            } else {
                assert_eq!(finding["disposition"], row["status"]);
            }
        }
    }
    let counts = full["audit"]["total"].as_object().unwrap();
    let total: u64 = counts.values().map(|n| n.as_u64().unwrap()).sum();
    assert_eq!(full["total"]["clauses"], total);
    for (kind, count) in counts {
        let actual = entries
            .iter()
            .filter(|row| row["audit"]["disposition"] == kind.as_str())
            .count();
        assert_eq!(actual, *count);
    }
}

#[test]
fn chapter_totals_partition_clauses_and_exclude_headings() {
    let summary = report(&["--summary"]);
    let full = report(&[]);
    let entries = full["entries"].as_array().unwrap();
    let mut ids = HashSet::new();

    for entry in entries {
        let id = entry["id"].as_str().unwrap();
        assert!(ids.insert(id), "{id}");
        if let Some((section, suffix)) = id.split_once('.') {
            assert!(ids.contains(section), "{id}: missing section");
            let number = suffix.trim_end_matches(|c: char| c.is_ascii_lowercase());
            if number != suffix {
                assert!(ids.contains(format!("{section}.{number}").as_str()), "{id}");
            }
        }
        if let Some(review) = entry.get("review") {
            for path in [review["module"].as_str(), review["test"].as_str()]
                .into_iter()
                .flatten()
            {
                assert!(Path::new(path).is_file(), "{id}: missing {path}");
            }
        }
    }
    assert!(summary.get("entries").is_none());
    assert_eq!(full["total"], summary["total"]);
    let chapters = summary["chapters"].as_object().unwrap();
    for (field, total) in summary["total"].as_object().unwrap() {
        let count: u64 = chapters.values().map(|c| c[field].as_u64().unwrap()).sum();
        let observed = entries
            .iter()
            .filter(|e| match field.as_str() {
                "clauses" => e["id"].as_str().unwrap().contains('.'),
                "partial" | "unassessed" | "unsupported" => e["status"] == field.as_str(),
                _ => e["review"]["evidence"] == field.as_str(),
            })
            .count();
        assert_eq!(total, count, "{field}");
        assert_eq!(count, observed as u64, "{field}");
    }
}
