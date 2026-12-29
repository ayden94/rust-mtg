use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Number, Value};
use std::fmt;

const NUMBER_TOKEN: &str = "$serde_json::private::Number";

enum Key {
    Field(String),
    ExactNumber,
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct KeyVisitor;

        impl<'de> Visitor<'de> for KeyVisitor {
            type Value = Key;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a JSON object key or an exact number token")
            }

            // A real JSON key honors the newtype request even when its decoded
            // spelling matches serde_json's private arbitrary-precision token.
            fn visit_newtype_struct<D: Deserializer<'de>>(
                self,
                deserializer: D,
            ) -> Result<Key, D::Error> {
                String::deserialize(deserializer).map(Key::Field)
            }

            // The pinned number adapter instead supplies a string directly.
            fn visit_str<E: de::Error>(self, token: &str) -> Result<Key, E> {
                match token {
                    NUMBER_TOKEN => Ok(Key::ExactNumber),
                    _ => Err(E::custom("unexpected synthetic JSON key")),
                }
            }
        }

        deserializer.deserialize_newtype_struct("Key", KeyVisitor)
    }
}

struct Input(Value);

impl<'de> Deserialize<'de> for Input {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(InputVisitor).map(Self)
    }
}

struct InputVisitor;

impl<'de> Visitor<'de> for InputVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("JSON with unique object keys")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Value, A::Error> {
        let mut fields = Map::new();
        while let Some(key) = access.next_key::<Key>()? {
            match key {
                Key::ExactNumber => {
                    let digits = access.next_value::<String>()?;
                    return digits
                        .parse::<Number>()
                        .map(Value::Number)
                        .map_err(de::Error::custom);
                }
                Key::Field(name) => {
                    let Input(value) = access.next_value()?;
                    if fields.insert(name, value).is_some() {
                        return Err(de::Error::custom("duplicate JSON object key"));
                    }
                }
            }
        }
        // No protocol field has this name. Remove it only after validating
        // duplicates, so a later typed Number decode still sees an object.
        fields.remove(NUMBER_TOKEN);
        Ok(Value::Object(fields))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let mut items = Vec::new();
        while let Some(Input(item)) = seq.next_element()? {
            items.push(item);
        }
        Ok(Value::Array(items))
    }

    fn visit_bool<E>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_str<E>(self, value: &str) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Value, E> {
        Ok(Value::from(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Value, E> {
        Ok(Value::from(value))
    }
}

pub(super) fn parse(input: &[u8]) -> serde_json::Result<Value> {
    serde_json::from_slice::<Input>(input).map(|input| input.0)
}

pub(super) fn typed_request<T: de::DeserializeOwned>(request: &Value) -> serde_json::Result<T> {
    // Serde's internally tagged enum buffer rejects i128/u128 visits from
    // Value. Decode the validated JSON bytes so serde_json keeps exact digits
    // even when a returned snapshot crosses the machine-integer boundary.
    serde_json::from_slice(&serde_json::to_vec(request)?)
}
