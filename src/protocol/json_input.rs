use serde::de::{self, Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::{value::RawValue, Value};
use std::collections::HashMap;
use std::fmt;

struct Object<'a>(HashMap<String, &'a RawValue>);

impl<'de> Deserialize<'de> for Object<'de> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct UniqueKeys;

        impl<'de> Visitor<'de> for UniqueKeys {
            type Value = Object<'de>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object with unique keys")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
                let mut members = HashMap::new();
                while let Some((key, value)) = access.next_entry::<String, &RawValue>()? {
                    if members.insert(key, value).is_some() {
                        return Err(de::Error::custom("duplicate JSON object key"));
                    }
                }
                Ok(Object(members))
            }
        }

        deserializer.deserialize_map(UniqueKeys)
    }
}

fn check_unique_keys(raw: &RawValue, depth: u8) -> serde_json::Result<()> {
    if depth == 128 {
        return Err(de::Error::custom("JSON nesting limit exceeded"));
    }
    let text = raw.get();
    match text.as_bytes().first() {
        Some(b'{') => {
            for member in serde_json::from_str::<Object<'_>>(text)?.0.into_values() {
                check_unique_keys(member, depth + 1)?;
            }
        }
        Some(b'[') => {
            for element in serde_json::from_str::<Vec<&RawValue>>(text)? {
                check_unique_keys(element, depth + 1)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn parse(input: &[u8]) -> serde_json::Result<Value> {
    let raw: &RawValue = serde_json::from_slice(input)?;
    check_unique_keys(raw, 0)?;
    serde_json::from_str(raw.get())
}
