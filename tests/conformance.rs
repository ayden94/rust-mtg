use serde::Deserialize;
use serde_json::Value;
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
