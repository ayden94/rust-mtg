use super::Nat;
use crate::payments;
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
        let slot = self.slot(mana);
        slot.0 = crate::protocol::successor(&slot.0);
    }

    pub(in crate::protocol) fn add(&mut self, mana: ManaKind, amount: &Nat) {
        let slot = self.slot(mana);
        slot.0 = Nat::add_values(&slot.0, &amount.0);
    }

    pub(in crate::protocol) fn digits(&self) -> payments::Pool {
        self.values().map(BigUint::to_u32_digits)
    }

    pub(in crate::protocol) fn from_digits(lanes: payments::Pool) -> Self {
        let [white, blue, black, red, green, colorless] = lanes.map(|d| Nat(BigUint::new(d)));
        Self { white, blue, black, red, green, colorless }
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
        Self { p1: self.p1.zip(&other.p1, Nat::add_values), p2: self.p2.zip(&other.p2, Nat::add_values) }
    }

    pub(in crate::protocol) fn cap(&self, other: &Self) -> Self {
        let cap = |a: &BigUint, b: &BigUint| match (u64::try_from(a), u64::try_from(b)) {
            (Ok(available), Ok(demand)) => crate::progression::cap_mana(available, demand).into(),
            _ => BigUint::new(payments::cap(&a.to_u32_digits(), &b.to_u32_digits())),
        };
        Self { p1: self.p1.zip(&other.p1, cap), p2: self.p2.zip(&other.p2, cap) }
    }

    pub(in crate::protocol) fn subtract(&self, other: &Self) -> Self {
        Self { p1: self.p1.zip(&other.p1, Nat::subtract_values), p2: self.p2.zip(&other.p2, Nat::subtract_values) }
    }

    pub(in crate::protocol) fn within(&self, other: &Self) -> bool {
        self.p1.values().into_iter().chain(self.p2.values())
            .zip(other.p1.values().into_iter().chain(other.p2.values()))
            .all(|(a, b)| payments::within(&a.to_u32_digits(), &b.to_u32_digits()))
    }

    pub(in crate::protocol) fn scale(&self, n: &Nat) -> Self {
        Self { p1: self.p1.zip(&self.p1, |a, _| n.product(a).0),
            p2: self.p2.zip(&self.p2, |a, _| n.product(a).0) }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(in crate::protocol) struct Cost {
    generic: Nat,
    required: Pool,
}

impl Cost {
    pub(in crate::protocol) fn digits(&self) -> payments::Cost {
        payments::Cost { required: self.required.digits(), generic: self.generic.0.to_u32_digits() }
    }

    pub(in crate::protocol) fn pay(&self, available: &Pool, payment: &Pool) -> Option<Pool> {
        if let (Some(required), Some(available), Some(payment), Ok(generic)) = (
            self.required.bounded(), available.bounded(), payment.bounded(), u64::try_from(&self.generic.0),
        ) {
            return crate::progression::pay_exact(&required, &available, &payment, generic)
                .map(Pool::from_bounded);
        }
        payments::pay(&self.digits(), &available.digits(), &payment.digits()).map(Pool::from_digits)
    }
}
