//! Cross-check actual CLI evidence, not string literals from source files.
use serde_json::Value;
use std::collections::HashSet;
use std::sync::LazyLock;

static IDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    include_str!("../../rules/cr-20261106.tsv")
        .lines()
        .map(|row| row.split_once('\t').expect("CR index").1)
        .collect()
});

fn check(id: &Value) {
    let id = id.as_str().expect("rule identifier must be a string");
    assert!(IDS.contains(id), "unknown CR reference: {id}");
}

pub fn response(bytes: &[u8]) -> Value {
    let report: Value = serde_json::from_slice(bytes).expect("JSON response");
    if let Some(rule) = report.get("rule") {
        check(rule);
    }
    for field in ["events", "violations"] {
        for event in report[field].as_array().into_iter().flatten() {
            if let Some(rule) = event.get("rule") {
                check(rule);
            }
            if let Some(rules) = event.get("rules") {
                let ids = rules.as_array().expect("rule list");
                assert!(!ids.is_empty(), "empty rule list: {event}");
                ids.iter().for_each(check);
            }
        }
    }
    if std::env::var_os("MTG_ABILITIES702_OBSERVE").is_some() {
        let thread = std::thread::current();
        let case = thread.name().expect("named integration test");
        let suite = env!("CARGO_CRATE_NAME");
        match report["status"].as_str() {
            Some("applied" | "gameOver") => {
                for event in report["events"].as_array().into_iter().flatten() {
                    let name = event["event"].as_str().expect("event kind");
                    println!("CR_702\t{suite}::{case}\t{name}");
                }
            }
            Some("illegal") => {
                if let Some(reason) = report["reason"].as_str() {
                    println!("CR_702\t{suite}::{case}\t!{reason}");
                }
            }
            _ => {}
        }
    }
    // Record only operation tags, never private objects or answers. This
    // stream is separate from the frozen M18 observations below.
    if std::env::var_os("MTG_ACTIONS701_OBSERVE").is_some() && report["status"] == "applied" {
        let thread = std::thread::current();
        let case = thread.name().expect("named integration test");
        for event in report["events"].as_array().into_iter().flatten() {
            let name = event["event"].as_str().expect("event kind");
            let details = &event["details"];
            let tag = match name {
                "statusAction" => details["action"].as_str().or_else(|| {
                    details["action"]
                        .as_object()?
                        .keys()
                        .next()
                        .map(String::as_str)
                }),
                "enteredFaceDown" => details["origin"].as_str(),
                "moved" => details["to"].as_str(),
                _ => None,
            };
            println!(
                "CR_701\t{}::{case}\t{}",
                env!("CARGO_CRATE_NAME"),
                tag.unwrap_or(name)
            );
        }
    }
    // Emit only test identity and outcome, never the private game snapshot.
    if std::env::var_os("MTG_CR_OBSERVE").is_some() {
        let thread = std::thread::current();
        let case = thread.name().expect("named integration test");
        let suite = env!("CARGO_CRATE_NAME");
        let status = report["status"].as_str().expect("CLI status");
        let reason = report["reason"].as_str().unwrap_or_default();
        let rule = report["rule"].as_str().unwrap_or_default();
        println!("CR_OBS\t{suite}\t{case}\t{status}\t{reason}\t{rule}");
    }
    report
}
