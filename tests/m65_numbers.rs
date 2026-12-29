use num_bigint::BigInt;
use serde_json::{json, Number, Value};
use std::io::Write;
use std::process::{Command, Stdio};

fn execute(input: &Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mtg"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{input}: {output:?}");
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn number(n: &BigInt) -> Number {
    n.to_string().parse().unwrap()
}

#[test]
fn life_at_machine_and_limb_boundaries_preserves_exact_state_and_event() {
    let wide = BigInt::from(1) << 1024usize;
    let one = BigInt::from(1);
    let zero = BigInt::from(0);
    for (life, amount, other) in [
        (BigInt::from(i64::MIN), one.clone(), zero.clone()),
        (zero.clone(), BigInt::from(1) << 63usize, one.clone()),
        (BigInt::from(i64::MAX), one.clone(), -&one),
        (&wide - &one, one.clone(), -&wide),
        (-&wide, one.clone(), wide.clone()),
        (wide.clone(), wide.clone(), -&wide),
        (-&wide, wide.clone(), one.clone()),
        (one.clone(), &wide + &one, -&one),
        (-&one, &wide + &one, one.clone()),
        (zero.clone(), zero.clone(), wide.clone()),
    ] {
        for target in ["p1", "p2"] {
            for kind in ["gainLife", "loseLife"] {
                let state = |changed: &BigInt| {
                    let (a, b) = if target == "p1" {
                        (changed, &other)
                    } else {
                        (&other, changed)
                    };
                    json!({"playerOneLife":number(a), "playerTwoLife":number(b)})
                };
                let request = json!({"version":1, "target":target, "state":state(&life),
                    "card":{"id":"life", "effect":{"kind":kind,"amount":number(&amount)}}});
                let expected = if kind == "gainLife" {
                    &life + &amount
                } else {
                    &life - &amount
                };

                let response = execute(&request);

                assert_eq!(
                    response,
                    json!({"version":1, "status":"success", "state":state(&expected),
                    "event":{"cardId":"life","kind":kind,"amount":number(&amount),"target":target}}),
                    "{request}"
                );
            }
        }
    }
}
