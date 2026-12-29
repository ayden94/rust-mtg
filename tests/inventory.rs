use std::io::Write;
use std::process::{Command, Output, Stdio};

const ROW: &str =
    r#"{"lang":"en","games":["paper"],"legalities":{"legacy":"legal"},"oracle_id":"synthetic"}"#;

fn inventory(input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .arg("--oracle-inventory")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start local inventory CLI");
    child
        .stdin
        .take()
        .expect("inventory stdin")
        .write_all(input.as_bytes())
        .expect("send JSONL");
    child.wait_with_output().expect("collect inventory result")
}

#[test]
fn invalid_oracle_input_never_emits_a_partial_inventory() {
    let cases = [
        (
            format!("{ROW}\n{ROW}\n"),
            "Duplicate in-scope Oracle identity",
        ),
        (format!("{ROW}\n{{\n"), "Oracle row 2"),
        (
            format!("{ROW}\n"),
            "Unexpected inventory: 1 input rows, 1 in-scope IDs",
        ),
    ];

    for (input, reason) in cases {
        let output = inventory(&input);

        let diagnostic = String::from_utf8_lossy(&output.stderr);
        assert!(!output.status.success(), "{reason}: input was accepted");
        assert!(
            output.stdout.is_empty(),
            "{reason}: stdout must not contain a partial report"
        );
        assert!(
            diagnostic.contains(reason),
            "expected {reason:?}, got {diagnostic}"
        );
    }
}
