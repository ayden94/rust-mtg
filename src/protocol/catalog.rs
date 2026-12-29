mod inventory;

pub(super) use inventory::run_inventory;

use super::play::{mana::ManaKind, model::Entry};
use serde::Serialize;
use serde_json::{Value, json};

const REVISION: &str = "oracle-2026-12-11-m6.1";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum Implementation {
    BasicLandMana { mana: ManaKind },
    Unsupported { reason: &'static str },
}

#[derive(Serialize)]
struct Ability {
    id: &'static str,
    implementation: Implementation,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Card {
    oracle_id: &'static str,
    abilities: &'static [Ability],
}

impl Card {
    fn profile(&self) -> Option<Entry> {
        let [Ability { implementation: Implementation::BasicLandMana { mana }, .. }] = self.abilities
            else { return None };
        Some(Entry::basic_land(self.oracle_id.to_owned(), *mana))
    }
}

const fn intrinsic(mana: ManaKind) -> [Ability; 1] {
    [Ability { id: "intrinsic-mana", implementation: Implementation::BasicLandMana { mana } }]
}

const PARTIAL: &str = "checked in v4 fixtures, not bound to a complete card profile";
const CARDS: [Card; 7] = [
    Card { oracle_id: "bc71ebf6-2056-41f7-be35-b2e5c34afa99", abilities: &intrinsic(ManaKind::White) },
    Card { oracle_id: "b2c6aa39-2d2a-459c-a555-fb48ba993373", abilities: &intrinsic(ManaKind::Blue) },
    Card { oracle_id: "56719f6a-1a6c-4c0a-8d21-18f7d7350b68", abilities: &intrinsic(ManaKind::Black) },
    Card { oracle_id: "a3fb7228-e76b-4e96-a40e-20b5fed75685", abilities: &intrinsic(ManaKind::Red) },
    Card { oracle_id: "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6", abilities: &intrinsic(ManaKind::Green) },
    Card { oracle_id: "cb814e16-acf7-41d5-a357-1323dcc369f3", abilities: &[
        Ability { id: "tap-for-mana", implementation: Implementation::Unsupported {
            reason: "v3 cannot activate abilities of creatures",
        }},
        Ability { id: "counter-to-untap", implementation: Implementation::Unsupported { reason: PARTIAL } },
    ] },
    Card { oracle_id: "79770e65-740a-44c7-bea2-a24e6a722c22", abilities: &[
        Ability { id: "reduce-counters", implementation: Implementation::Unsupported { reason: PARTIAL } },
    ] },
];

fn card(id: &str) -> Option<&'static Card> {
    CARDS.iter().find(|entry| entry.oracle_id == id)
}

fn error(code: &str) -> Value {
    json!({"version":7,"status":"error","revision":REVISION,"code":code})
}

pub(super) fn execute(request: &Value) -> Result<Value, Value> {
    let revision = request["revision"].as_str().ok_or_else(|| error("invalid_request"))?;
    if revision != REVISION { return Err(error("revision_mismatch")); }
    match request["operation"].as_str() {
        Some("coverage") => Ok(json!({"version":7,"status":"coverage","revision":REVISION,"cards":CARDS})),
        Some("resolveCard") => {
            let id = request["oracleId"].as_str().ok_or_else(|| error("invalid_request"))?;
            let entry = card(id).ok_or_else(|| error("unknown_identity"))?.profile()
                .ok_or_else(|| error("unsupported_card"))?;
            Ok(json!({"version":7,"status":"resolveCard","revision":REVISION,"entry":entry}))
        }
        _ => Err(error("invalid_request")),
    }
}
