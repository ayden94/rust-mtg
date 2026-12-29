use crate::life::Player;
use crate::numbers::{self, LifeResult, Signed};
use num_bigint::{BigInt, BigUint, Sign};
use serde_json::{json, Number, Value};
use std::io::{self, Read, Write};
use std::process::ExitCode;

mod catalog;
mod combo;
mod cr;
mod game;
mod json_input;
mod loops;
mod mechanics;
mod play;
mod state;
mod zones;

fn integer(value: &Value) -> Option<BigInt> {
    let raw = value.as_number()?.to_string();
    let (mantissa, exponent) = match raw.split_once(['e', 'E']) {
        Some((base, exp))
            if exp.strip_prefix('-').is_some_and(|digits| digits.bytes().all(|d| d == b'0')) =>
        {
            (base, 0)
        }
        Some((base, exp)) => (base, exp.parse::<usize>().ok()?),
        None => (raw.as_str(), 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let zeros = exponent.checked_sub(fraction.len())?;
    // Bound expansion of compact exponent notation at the I/O boundary.
    if zeros > 1_000_000 {
        return None;
    }
    let mut digits = String::with_capacity(whole.len() + fraction.len() + zeros);
    digits.push_str(whole);
    digits.push_str(fraction);
    digits.extend(std::iter::repeat_n('0', zeros));
    digits.parse().ok()
}

fn encode(n: &BigInt) -> Option<Number> {
    n.to_string().parse().ok()
}

fn successor(n: &BigUint) -> BigUint {
    BigUint::new(numbers::successor(&n.to_u32_digits()))
}

fn signed(n: &BigInt) -> Signed {
    let (sign, words) = n.to_u32_digits();
    Signed { negative: sign == Sign::Minus, words }
}

fn bigint(n: Signed) -> BigInt {
    BigInt::new(if n.negative { Sign::Minus } else { Sign::Plus }, n.words)
}

fn life_totals(
    totals: (&BigInt, &BigInt), player: Player, lose: bool, amount: &BigUint,
) -> (BigInt, BigInt) {
    match numbers::apply_effect(signed(totals.0), signed(totals.1), player, lose, amount.to_u32_digits()) {
        LifeResult::Checked(state) => (state.p1.into(), state.p2.into()),
        LifeResult::Exact(a, b) => (bigint(a), bigint(b)),
    }
}

fn execute(request: &Value) -> Option<Value> {
    if integer(&request["version"])? != BigInt::from(1) {
        return None;
    }
    let state = &request["state"];
    let p1 = integer(&state["playerOneLife"])?;
    let p2 = integer(&state["playerTwoLife"])?;
    let card = &request["card"];
    let id = card["id"].as_str().filter(|id| !id.is_empty())?;
    let target = request["target"].as_str()?;
    let player = match target {
        "p1" => Player::One,
        "p2" => Player::Two,
        _ => return None,
    };
    let effect = &card["effect"];
    let amount = integer(&effect["amount"])?;
    if amount.sign() == Sign::Minus {
        return None;
    }
    let kind = effect["kind"].as_str()?;
    let lose = match kind {
        "gainLife" => false,
        "loseLife" => true,
        _ => return None,
    };
    let (p1, p2) = life_totals((&p1, &p2), player, lose, amount.magnitude());
    Some(json!({
        "version": 1, "status": "success",
        "state": {"playerOneLife": encode(&p1)?, "playerTwoLife": encode(&p2)?},
        "event": {"kind": kind, "cardId": id, "target": target, "amount": encode(&amount)?}
    }))
}

pub fn run() -> io::Result<ExitCode> {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--cr-inventory") {
        return cr::run(std::env::args_os().skip(2));
    }
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--oracle-inventory") {
        return catalog::run_inventory();
    }
    let mut input = Vec::new();
    io::stdin().lock().read_to_end(&mut input)?;
    let (response, code) = match json_input::parse(&input) {
        Ok(request) if integer(&request["version"]) == Some(BigInt::from(8)) => {
            match game::execute(request) {
                Ok(response) => (response, ExitCode::SUCCESS),
                Err(response) => (response, ExitCode::FAILURE),
            }
        }
        Ok(request) if integer(&request["version"]) == Some(BigInt::from(7)) => {
            match catalog::execute(&request) {
                Ok(response) => (response, ExitCode::SUCCESS),
                Err(response) => (response, ExitCode::FAILURE),
            }
        }
        Ok(request) if integer(&request["version"]) == Some(BigInt::from(6)) => {
            match mechanics::execute(request) {
                Ok(response) => (response, ExitCode::SUCCESS),
                Err(response) => (response, ExitCode::FAILURE),
            }
        }
        Ok(request) if integer(&request["version"]) == Some(BigInt::from(5)) => {
            match loops::execute(request) {
                Ok(response) => (response, ExitCode::SUCCESS),
                Err(response) => (response, ExitCode::FAILURE),
            }
        }
        Ok(request) if integer(&request["version"]) == Some(BigInt::from(4)) => {
            match combo::execute(request) {
                Ok(response) => (response, ExitCode::SUCCESS),
                Err(response) => (response, ExitCode::FAILURE),
            }
        }
        Ok(request) if integer(&request["version"]) == Some(BigInt::from(3)) => {
            match play::execute(request) {
                Ok(response) => (response, ExitCode::SUCCESS),
                Err(response) => (response, ExitCode::FAILURE),
            }
        }
        Ok(request) if integer(&request["version"]) == Some(BigInt::from(2)) => {
            match zones::execute(request) {
                Ok(response) => (response, ExitCode::SUCCESS),
                Err(response) => (response, ExitCode::FAILURE),
            }
        }
        Ok(request) => match execute(&request) {
            Some(response) => (response, ExitCode::SUCCESS),
            None => (json!({"version": 1, "status": "error", "code": "invalid_request",
                "message": "unsupported or invalid v1 request"}), ExitCode::FAILURE),
        },
        Err(err) => (json!({"version": 1, "status": "error", "code": "invalid_json",
            "message": err.to_string()}), ExitCode::FAILURE),
    };
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &response)?;
    writeln!(stdout)?;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn successor_across_limb_boundaries_carries_into_new_word() {
        for bits in [0usize, 32, 64, 1024] {
            let expected = BigUint::from(1u32) << bits;
            let input = &expected - 1u32;

            let actual = successor(&input);

            assert_eq!(actual, expected);
        }
    }
}
