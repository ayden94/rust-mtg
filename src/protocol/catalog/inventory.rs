use super::{Ability, CARDS, REVISION, card};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

const SOURCE_ROWS: usize = 39_412;
const IN_SCOPE: usize = 31_543;

#[derive(Deserialize)]
struct SourceRow {
    lang: String,
    games: Vec<String>,
    legalities: Legalities,
    oracle_id: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Legalities {
    legacy: String,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Coverage {
    ExecutableProfile,
    UnsupportedProfile,
    UnclassifiedAbilities,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    oracle_id: String,
    legacy: String,
    coverage: Coverage,
    abilities: Option<&'static [Ability]>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Inventory {
    revision: &'static str,
    source_rows: usize,
    in_scope: usize,
    cards: Vec<Row>,
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

pub(in crate::protocol) fn run_inventory() -> io::Result<ExitCode> {
    let mut source_rows = 0;
    let mut seen = HashSet::with_capacity(IN_SCOPE);
    let mut covered = 0;
    let mut cards = Vec::with_capacity(IN_SCOPE);
    for line in io::stdin().lock().lines() {
        source_rows += 1;
        if source_rows > SOURCE_ROWS { return Err(invalid("unexpected Oracle input row count")); }
        let line = line?;
        let row: SourceRow = super::super::json_input::parse(line.as_bytes())
            .and_then(serde_json::from_value)
            .map_err(|error| invalid(format!("Oracle row {source_rows}: {error}")))?;
        let legacy = row.legalities.legacy;
        if row.lang != "en" || !row.games.iter().any(|game| game == "paper")
            || !matches!(legacy.as_str(), "legal" | "banned" | "restricted")
        {
            continue;
        }
        let id = match row.oracle_id {
            Some(serde_json::Value::String(id)) if !id.is_empty() => id,
            _ => return Err(invalid(format!("Oracle row {source_rows}: expected nonempty Oracle identity"))),
        };
        if !seen.insert(id.clone()) { return Err(invalid(format!("Duplicate in-scope Oracle identity: {id}"))); }
        let entry = card(&id);
        let coverage = match entry {
            Some(registered) => {
                covered += 1;
                if registered.profile().is_some() { Coverage::ExecutableProfile } else { Coverage::UnsupportedProfile }
            }
            None => Coverage::UnclassifiedAbilities,
        };
        cards.push(Row { oracle_id: id, legacy, coverage, abilities: entry.map(|entry| entry.abilities) });
    }
    let in_scope = seen.len();
    if source_rows != SOURCE_ROWS || in_scope != IN_SCOPE || covered != CARDS.len() {
        return Err(invalid(format!("Unexpected inventory: {source_rows} input rows, {in_scope} in-scope IDs, {covered} registered entries")));
    }
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, &Inventory { revision: REVISION, source_rows, in_scope, cards })?;
    writeln!(stdout)?;
    Ok(ExitCode::SUCCESS)
}
