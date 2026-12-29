use super::integer;
use num_bigint::{BigInt, BigUint};
use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Number, Value};

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct CardId(pub Nat);

#[derive(Clone, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ObjectId(pub Nat);

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Nat(pub BigUint);

impl Nat {
    pub(super) fn product(&self, other: &BigUint) -> Self {
        Self(BigUint::new(crate::numbers::multiply(&self.0.to_u32_digits(), &other.to_u32_digits())))
    }

    pub(super) fn add_values(a: &BigUint, b: &BigUint) -> BigUint {
        BigUint::new(crate::payments::add(&a.to_u32_digits(), &b.to_u32_digits()))
    }

    pub(super) fn subtract_values(a: &BigUint, b: &BigUint) -> BigUint {
        BigUint::new(crate::payments::reduce(&a.to_u32_digits(), &b.to_u32_digits()))
    }
}

impl<'de> Deserialize<'de> for Nat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let n = Number::deserialize(deserializer)?;
        integer(&Value::Number(n))
            .and_then(|v| v.to_biguint())
            .map(Self)
            .ok_or_else(|| de::Error::custom("expected natural number"))
    }
}

impl Serialize for Nat {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let number: Number = self.0.to_string().parse().map_err(serde::ser::Error::custom)?;
        number.serialize(serializer)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Int(pub BigInt);

impl<'de> Deserialize<'de> for Int {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let n = Number::deserialize(deserializer)?;
        integer(&Value::Number(n))
            .map(Self)
            .ok_or_else(|| de::Error::custom("expected integer"))
    }
}

impl Serialize for Int {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let number: Number = self.0.to_string().parse().map_err(serde::ser::Error::custom)?;
        number.serialize(serializer)
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Player {
    P1,
    P2,
}

impl Player {
    pub fn other(self) -> Self {
        match self {
            Self::P1 => Self::P2,
            Self::P2 => Self::P1,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Zone {
    Library { player: Player },
    Hand { player: Player },
    Graveyard { player: Player },
    Battlefield,
    Stack,
    Exile,
    Command,
}

impl Zone {
    pub fn accepts(self, owner: Player, controller: Option<Player>) -> bool {
        match self {
            Zone::Library { player } | Zone::Hand { player } | Zone::Graveyard { player } =>
                player == owner && controller.is_none(),
            Zone::Battlefield | Zone::Stack => controller.is_some(),
            Zone::Exile | Zone::Command => controller.is_none(),
        }
    }

    pub fn visible(self, viewer: Player) -> bool {
        match self {
            Zone::Library { .. } => false,
            Zone::Hand { player } => player == viewer,
            Zone::Graveyard { .. } | Zone::Battlefield | Zone::Stack | Zone::Exile | Zone::Command => true,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Color {
    White,
    Blue,
    Black,
    Red,
    Green,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Characteristics {
    pub name: String,
    mana_cost: Option<String>,
    pub(super) colors: Vec<Color>,
    color_indicator: Vec<Color>,
    pub supertypes: Vec<String>,
    pub card_types: Vec<String>,
    pub(super) subtypes: Vec<String>,
    rules_text_ref: Option<String>,
    ability_refs: Vec<String>,
    pub(super) power: Option<Int>,
    pub toughness: Option<Int>,
    loyalty: Option<Nat>,
    defense: Option<Nat>,
}

impl Characteristics {
    pub fn permanent(name: String, card_types: Vec<String>, toughness: Option<Int>) -> Self {
        Self { name, card_types, toughness, ..Self::default() }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhysicalCard {
    pub id: CardId,
    pub definition_id: String,
    pub owner: Player,
    pub characteristics: Characteristics,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Counter {
    pub kind: String,
    pub amount: Nat,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GameObject {
    pub id: ObjectId,
    pub card: PhysicalCard,
    pub zone: Zone,
    pub controller: Option<Player>,
    pub counters: Vec<Counter>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Life {
    pub player_one_life: Int,
    pub player_two_life: Int,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub life: Life,
    pub next_object_id: Nat,
    pub objects: Vec<GameObject>,
}
