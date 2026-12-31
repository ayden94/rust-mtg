use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

pub(super) fn run(state: &Value, actions: &[Value], fuel: u64) -> Value {
    invoke(
        &json!({"version":8,"operation":"adjudicate","state":state,"actions":actions,"fuel":fuel}),
    )
}

pub(super) fn invoke(request: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(request.to_string().as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let report = super::ruling::response(&out.stdout);
    assert_eq!(
        out.status.success(),
        !matches!(
            report["status"].as_str(),
            Some("illegal" | "invalidRequest" | "invalidState")
        ),
        "{report}"
    );
    report
}
