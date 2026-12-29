use serde_json::{json, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn run(executable: impl AsRef<std::ffi::OsStr>, input: &str) -> (i32, Value) {
    let mut child = Command::new(executable)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch CLI");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("send request");
    let output = child.wait_with_output().expect("read CLI");
    assert!(output.stderr.is_empty(), "{:?}", output.stderr);
    (
        output.status.code().expect("process exit"),
        serde_json::from_slice(&output.stdout).expect("JSON response"),
    )
}

fn cli(input: &str) -> (i32, Value) {
    run(env!("CARGO_BIN_EXE_rust-mtg"), input)
}

fn request(amount: &str, life: &str, kind: &str, target: &str) -> String {
    format!(
        r#"{{"version":1,"state":{{"playerOneLife":{life},"playerTwoLife":20}},
        "card":{{"id":"effect","effect":{{"kind":"{kind}","amount":{amount}}}}},
        "target":"{target}"}}"#
    )
}

#[test]
fn preserves_the_other_player_and_supports_signed_life() {
    let (code, value) = cli(&request("22", "20", "loseLife", "p2"));
    assert_eq!(code, 0);
    assert_eq!(
        value,
        json!({"version":1,"status":"success",
        "state":{"playerOneLife":20,"playerTwoLife":-2},
        "event":{"kind":"loseLife","cardId":"effect","target":"p2","amount":22}})
    );
}

#[test]
fn keeps_exact_values_beyond_machine_integers() {
    for (life, amount, expected) in [
        ("9223372036854775807", "1", "9223372036854775808"),
        (
            "-1",
            "123456789012345678901234567890",
            "123456789012345678901234567889",
        ),
        ("20", "1.20e2", "140"),
    ] {
        let (code, value) = cli(&request(amount, life, "gainLife", "p1"));
        assert_eq!(code, 0);
        assert_eq!(value["state"]["playerOneLife"].to_string(), expected);
        assert_eq!(value["state"]["playerTwoLife"], 20);
    }
}

#[test]
fn rejects_non_integral_notation_and_negative_amounts() {
    for amount in ["1.0", "100e-2", "-1", "\"1\"", "null"] {
        let (code, value) = cli(&request(amount, "20", "gainLife", "p1"));
        assert_eq!(code, 1);
        assert_eq!(value["code"], "invalid_request");
    }
    let (code, value) = cli("{");
    assert_eq!(code, 1);
    assert_eq!(value["code"], "invalid_json");
}

#[test]
fn rejects_duplicate_keys_before_running_even_in_ignored_fields() {
    for input in [
        request("1", "20", "gainLife", "p1")
            .replace("\"version\":1", "\"version\":7,\"version\":1"),
        request("1", "20", "gainLife", "p1").replace(
            "\"version\":1",
            r#""version":1,"ignored":[{"item":1,"\u0069tem":2}]"#,
        ),
    ] {
        let (code, value) = cli(&input);
        assert_eq!(code, 1);
        assert_eq!(value["code"], "invalid_json");
    }
}

#[test]
fn v1_never_decodes_object_keys_as_scalar_tokens() {
    for key in [
        "$serde_json::private::Number",
        "$serde_json::private::RawValue",
    ] {
        let object = format!(r#"{{"{key}":"3"}}"#);
        let input = request(&object, "20", "loseLife", "p2");

        let (code, response) = cli(&input);

        assert_eq!(code, 1, "{input}");
        assert_eq!(response["code"], "invalid_request");
        assert!(response.get("state").is_none());
        assert!(response.get("event").is_none());
    }
}

#[test]
fn v1_ignores_ordinary_objects_with_private_looking_keys() {
    for key in [
        "$serde_json::private::Number",
        "$serde_json::private::RawValue",
    ] {
        let input = request("3", "20", "loseLife", "p2").replacen(
            '{',
            &format!(r#"{{"ignored":{{"{key}":"x"}},"#),
            1,
        );

        let (code, response) = cli(&input);

        assert_eq!(code, 0, "{input}");
        assert_eq!(response["state"]["playerTwoLife"], 17);
    }
}

#[test]
fn v1_checks_nesting_in_ignored_fields_before_applying_life() {
    let base = request("3", "20", "loseLife", "p2");
    for depth in [126, 127] {
        let nested = format!("{}0{}", "[".repeat(depth), "]".repeat(depth));
        let input = base.replacen('{', &format!(r#"{{"ignored":{nested},"#), 1);

        let (code, response) = cli(&input);

        if depth == 126 {
            assert_eq!(code, 0);
            assert_eq!(response["state"]["playerTwoLife"], 17);
        } else {
            assert_eq!(code, 1);
            assert_eq!(response["code"], "invalid_json");
            assert!(response.get("state").is_none());
            assert!(response.get("event").is_none());
        }
    }
}

#[test]
#[ignore = "requires the externally built pinned Lean executable in LEAN_MTG_BIN"]
fn agrees_with_pinned_lean_v1() {
    let lean = std::env::var_os("LEAN_MTG_BIN").expect("set LEAN_MTG_BIN to the pinned executable");
    let inputs = [
        "{".to_owned(),
        request("22", "20", "loseLife", "p2"),
        request("1.0", "20", "gainLife", "p1"),
        request("1e2", "20", "gainLife", "p1"),
        request("1e-00", "20", "gainLife", "p1"),
        request("1e-01", "20", "gainLife", "p1"),
        request("100e-2", "20", "gainLife", "p1"),
        request("-0", "20", "gainLife", "p1"),
        request("123456789012345678901234567890", "20", "gainLife", "p1"),
        request("1", "9223372036854775807", "gainLife", "p1"),
        request("1", "20", "gainLife", "p1")
            .replace("\"version\":1", "\"version\":7,\"version\":1"),
    ];
    for input in inputs {
        let (rust_status, mut rust) = cli(&input);
        let (lean_status, mut baseline) = run(&lean, &input);
        assert_eq!(rust_status, lean_status, "{input}");
        if rust_status != 0 {
            rust.as_object_mut()
                .expect("error response")
                .remove("message");
            baseline
                .as_object_mut()
                .expect("error response")
                .remove("message");
        }
        assert_eq!(rust, baseline, "{input}");
    }
}
