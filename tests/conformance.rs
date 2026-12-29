use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::io::Write;
use std::process::{Command, Stdio};

#[derive(Deserialize)]
struct Fixture {
    label: String,
    request: Value,
}

fn run(executable: &OsStr, request: &[u8]) -> (i32, Value) {
    let mut child = Command::new(executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("launch {}: {error}", executable.to_string_lossy()));
    child
        .stdin
        .take()
        .expect("CLI stdin")
        .write_all(request)
        .expect("write request");
    let output = child.wait_with_output().expect("collect CLI output");
    assert!(
        output.stderr.is_empty(),
        "CLI stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let status = output
        .status
        .code()
        .expect("CLI terminated without an exit status");
    let mut response: Value = serde_json::from_slice(&output.stdout).expect("CLI JSON response");
    if status == 1 {
        response
            .as_object_mut()
            .expect("CLI error envelope")
            .remove("message");
    }
    (status, response)
}

#[test]
fn tagged_requests_accept_an_allocator_above_u64() {
    let cases = [
        (
            include_bytes!("../conformance/v3-differential.json").as_slice(),
            "choiceRequired",
        ),
        (
            include_bytes!("../conformance/v4-mana-differential.json").as_slice(),
            "suspended",
        ),
        (
            include_bytes!("../conformance/v5-additive-differential.json").as_slice(),
            "analysis",
        ),
    ];
    for (bytes, expected_status) in cases {
        let fixtures: Vec<Fixture> = serde_json::from_slice(bytes).expect("fixture array");
        let mut request = fixtures
            .into_iter()
            .next()
            .expect("initial request")
            .request;
        let id = serde_json::json!(1_u128 << 80);
        request["state"]["game"]["nextObjectId"] = id.clone();
        let input = serde_json::to_vec(&request).expect("request");

        let (exit, response) = run(OsStr::new(env!("CARGO_BIN_EXE_rust-mtg")), &input);

        assert_eq!(exit, 0, "{response}");
        assert_eq!(response["status"], expected_status);
        if expected_status != "analysis" {
            assert_eq!(response["state"]["game"]["nextObjectId"], id);
        }
    }
}

#[test]
fn intervention_preserves_the_exhausted_budget_instead_of_rejecting_the_response() {
    let fixtures: Vec<Fixture> = serde_json::from_slice(include_bytes!(
        "../conformance/v5-additive-differential.json"
    ))
    .expect("shortcut scenarios");
    let mut request = fixtures
        .into_iter()
        .find(|case| case.request["operation"] == "intervene")
        .expect("valid intervention")
        .request;
    for (lane, reason) in [
        ("automatic", "automaticBudget"),
        ("actions", "actionBudget"),
    ] {
        let previous = request["budget"][lane].take();
        request["budget"][lane] = 0.into();
        let input = serde_json::to_vec(&request).expect("request");

        let result = run(OsStr::new(env!("CARGO_BIN_EXE_rust-mtg")), &input);

        assert_eq!(
            result,
            (
                0,
                serde_json::json!({"version":5,"status":"suspended","reason":reason})
            )
        );
        request["budget"][lane] = previous;
    }
}

#[test]
fn scenario_rule_references_resolve_to_reviewed_clauses_or_section_headings() {
    let rust = OsStr::new(env!("CARGO_BIN_EXE_rust-mtg"));
    let output = Command::new(rust).arg("--cr-inventory").output().unwrap();
    assert!(output.status.success());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let status: BTreeMap<_, _> = report["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["id"].as_str().unwrap(), row["status"].as_str().unwrap()))
        .collect();
    let mut seen = BTreeSet::new();
    for file in std::fs::read_dir("conformance").unwrap() {
        let path = file.unwrap().path();
        if path.extension() != Some(OsStr::new("json")) {
            continue;
        }
        let fixtures: Vec<Fixture> = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        for fixture in fixtures {
            let request = serde_json::to_vec(&fixture.request).unwrap();

            let (exit, response) = run(rust, &request);

            assert!(matches!(exit, 0 | 1), "{}", fixture.label);
            let events = response["events"].as_array().into_iter().flatten();
            for item in [&response, &response["analysis"]].into_iter().chain(events) {
                if let Some(rules) = item.get("rules") {
                    for rule in rules.as_array().expect("rule list") {
                        let id = rule.as_str().expect("rule number");
                        assert!(
                            matches!(status.get(id), Some(&"partial" | &"heading")),
                            "{}: unexpected CR reference {id}",
                            fixture.label
                        );
                        seen.insert(id.to_owned());
                    }
                }
            }
        }
    }
    assert!(seen.contains("400.7") && seen.contains("733.4"));
    println!("Distinct scenario CR references: {}", seen.len());
}

#[test]
#[ignore = "requires LEAN_MTG_BIN and paths to fixture arrays in MTG_CONFORMANCE_FIXTURES"]
fn shared_scenarios_match_pinned_lean_responses_and_exit_status() {
    let lean = std::env::var_os("LEAN_MTG_BIN").expect("set LEAN_MTG_BIN to the pinned executable");
    let paths = std::env::var_os("MTG_CONFORMANCE_FIXTURES").expect("set fixture array paths");
    let rust = OsStr::new(env!("CARGO_BIN_EXE_rust-mtg"));

    assert!(!paths.is_empty(), "at least one fixture file is required");
    for path in std::env::split_paths(&paths) {
        let bytes =
            std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let fixtures: Vec<Fixture> = serde_json::from_slice(&bytes).expect("fixture array");
        assert!(!fixtures.is_empty(), "no requests in {}", path.display());
        for fixture in fixtures {
            let request = serde_json::to_vec(&fixture.request).expect("serialize fixture request");
            assert_eq!(
                run(rust, &request),
                run(&lean, &request),
                "{}",
                fixture.label
            );
        }
    }
}
