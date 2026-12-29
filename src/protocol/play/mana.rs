use super::Nat;
use num_bigint::BigUint;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::protocol) enum ManaKind {
    White, Blue, Black, Red, Green, Colorless,
}

#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::protocol) struct Pool {
    white: Nat,
    blue: Nat,
    black: Nat,
    red: Nat,
    green: Nat,
    colorless: Nat,
}

impl Pool {
    fn values(&self) -> [&BigUint; 6] {
        [&self.white.0, &self.blue.0, &self.black.0, &self.red.0, &self.green.0, &self.colorless.0]
    }

    fn slot(&mut self, mana: ManaKind) -> &mut Nat {
        match mana {
            ManaKind::White => &mut self.white,
            ManaKind::Blue => &mut self.blue,
            ManaKind::Black => &mut self.black,
            ManaKind::Red => &mut self.red,
            ManaKind::Green => &mut self.green,
            ManaKind::Colorless => &mut self.colorless,
        }
    }

    pub(in crate::protocol) fn add_one(&mut self, mana: ManaKind) {
        self.slot(mana).0 += 1u8;
    }

    pub(in crate::protocol) fn add(&mut self, mana: ManaKind, amount: &Nat) {
        self.slot(mana).0 += &amount.0;
    }

    fn total(&self) -> BigUint {
        self.values().into_iter().sum()
    }

    fn bounded(&self) -> Option<[u64; 6]> {
        let [white, blue, black, red, green, colorless] = self.values();
        Some([
            white.try_into().ok()?, blue.try_into().ok()?, black.try_into().ok()?,
            red.try_into().ok()?, green.try_into().ok()?, colorless.try_into().ok()?,
        ])
    }

    fn from_bounded([white, blue, black, red, green, colorless]: [u64; 6]) -> Self {
        Self {
            white: Nat(white.into()), blue: Nat(blue.into()), black: Nat(black.into()),
            red: Nat(red.into()), green: Nat(green.into()), colorless: Nat(colorless.into()),
        }
    }

    fn zip(&self, other: &Self, f: impl Fn(&BigUint, &BigUint) -> BigUint) -> Self {
        Self {
            white: Nat(f(&self.white.0, &other.white.0)),
            blue: Nat(f(&self.blue.0, &other.blue.0)),
            black: Nat(f(&self.black.0, &other.black.0)),
            red: Nat(f(&self.red.0, &other.red.0)),
            green: Nat(f(&self.green.0, &other.green.0)),
            colorless: Nat(f(&self.colorless.0, &other.colorless.0)),
        }
    }
}

#[derive(Clone, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(in crate::protocol) struct Pools {
    pub(in crate::protocol) p1: Pool,
    pub(in crate::protocol) p2: Pool,
}

impl Pools {
    pub(in crate::protocol) fn plus(&self, other: &Self) -> Self {
        Self { p1: self.p1.zip(&other.p1, |a, b| a + b), p2: self.p2.zip(&other.p2, |a, b| a + b) }
    }

    pub(in crate::protocol) fn cap(&self, other: &Self) -> Self {
        let cap = |a: &BigUint, b: &BigUint| match (u64::try_from(a), u64::try_from(b)) {
            (Ok(available), Ok(demand)) => crate::progression::cap_mana(available, demand).into(),
            _ => a.min(b).clone(),
        };
        Self { p1: self.p1.zip(&other.p1, cap), p2: self.p2.zip(&other.p2, cap) }
    }

    pub(in crate::protocol) fn subtract(&self, other: &Self) -> Self {
        let difference = |a: &BigUint, b: &BigUint| if a >= b { a - b } else { BigUint::default() };
        Self { p1: self.p1.zip(&other.p1, difference), p2: self.p2.zip(&other.p2, difference) }
    }

    pub(in crate::protocol) fn within(&self, other: &Self) -> bool {
        self.p1.values().into_iter().chain(self.p2.values())
            .zip(other.p1.values().into_iter().chain(other.p2.values())).all(|(a, b)| a <= b)
    }

    pub(in crate::protocol) fn scale(&self, n: &Nat) -> Self {
        Self { p1: self.p1.zip(&self.p1, |a, _| a * &n.0),
            p2: self.p2.zip(&self.p2, |a, _| a * &n.0) }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(in crate::protocol) struct Cost {
    generic: Nat,
    required: Pool,
}

impl Cost {
    pub(in crate::protocol) fn add(&mut self, extra: &Self) {
        self.generic.0 += &extra.generic.0;
        self.required = self.required.zip(&extra.required, |a, b| a + b);
    }

    pub(in crate::protocol) fn adjust_generic(&mut self, reduction: &Nat, floor: &Nat) {
        fn saturating_sub(a: &BigUint, b: &BigUint) -> BigUint {
            if a >= b { a - b } else { BigUint::default() }
        }
        self.generic.0 = saturating_sub(&self.generic.0, &reduction.0)
            .max(saturating_sub(&floor.0, &self.required.total()));
    }

    pub(in crate::protocol) fn pay(&self, available: &Pool, payment: &Pool) -> Option<Pool> {
        if let (Some(required), Some(available), Some(payment), Ok(generic)) = (
            self.required.bounded(), available.bounded(), payment.bounded(), u64::try_from(&self.generic.0),
        ) {
            return crate::progression::pay_exact(&required, &available, &payment, generic)
                .map(Pool::from_bounded);
        }
        if !self.required.values().into_iter().zip(payment.values()).zip(available.values())
            .all(|((needed, spent), have)| needed <= spent && spent <= have)
            || payment.total() != self.required.total() + &self.generic.0
        {
            return None;
        }
        Some(Pool {
            white: Nat(&available.white.0 - &payment.white.0),
            blue: Nat(&available.blue.0 - &payment.blue.0),
            black: Nat(&available.black.0 - &payment.black.0),
            red: Nat(&available.red.0 - &payment.red.0),
            green: Nat(&available.green.0 - &payment.green.0),
            colorless: Nat(&available.colorless.0 - &payment.colorless.0),
        })
    }
}
