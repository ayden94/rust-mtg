use super::{invalid, Counts, Entry, Status};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::io;

#[derive(Clone, Copy, Deserialize, Serialize, Eq, PartialEq, Ord, PartialOrd)]
#[serde(rename_all = "camelCase")]
pub(super) enum Route {
    ExistingPath,
    ModelExtension,
    Reference,
    Variant,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Area {
    pub name: String,
    route: Route,
    anchor: String,
    reason: String,
    #[serde(skip_serializing)]
    families: Vec<String>,
}

#[derive(Serialize)]
pub(super) struct Classification<'a> {
    pub family: &'a str,
    #[serde(flatten)]
    pub area: &'a Area,
}

// Actions and abilities have independent mechanics within sections 701/702.
// For all other sections the owner is the three-digit section, not a prefix.
fn family(id: &str) -> &str {
    match id.split_once('.') {
        Some(("701" | "702", _)) => id.trim_end_matches(|c: char| c.is_ascii_lowercase()),
        Some((section, _)) => section,
        None => id,
    }
}

pub(super) fn classify<'a>(
    entries: &mut [Entry<'a>],
    areas: &'a [Area],
) -> io::Result<BTreeMap<Route, Counts>> {
    let mut owners = BTreeMap::new();
    let mut names = BTreeSet::new();
    for area in areas {
        if area.name.trim().is_empty()
            || !names.insert(&area.name)
            || area.anchor.trim().is_empty()
            || area.reason.trim().is_empty()
            || area.families.is_empty()
        {
            return Err(invalid(format!("Invalid CR area: {}", area.name)));
        }
        for key in &area.families {
            if owners.insert(key.as_str(), area).is_some() {
                return Err(invalid(format!("Conflicting CR family: {key}")));
            }
        }
    }
    let mut counts = BTreeMap::<Route, Counts>::new();
    let mut seen = BTreeSet::new();
    for entry in entries {
        if matches!(entry.status, Status::Heading) {
            continue;
        }
        let key = family(entry.id);
        let area = owners
            .get(key)
            .ok_or_else(|| invalid(format!("Unclassified CR clause: {}", entry.id)))?;
        seen.insert(key);
        entry.classification = Some(Classification { family: key, area });
        counts.entry(area.route).or_default().record(entry);
    }
    if let Some(key) = owners.keys().find(|key| !seen.contains(**key)) {
        return Err(invalid(format!("Unused CR family: {key}")));
    }
    Ok(counts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example(name: &str, keys: &[&str]) -> Area {
        Area {
            name: name.into(),
            route: Route::ExistingPath,
            anchor: "src/turn.rs".into(),
            reason: "Check timing".into(),
            families: keys.iter().map(|k| k.to_string()).collect(),
        }
    }

    #[test]
    fn classification_rejects_partial_ambiguous_or_stale_assignments() {
        let index = "1\t701.2\n2\t701.2a\n3\t701.20\n4\t701.20a";
        for areas in [
            vec![example("missing", &["701.2"])],
            vec![
                example("both", &["701.2", "701.20"]),
                example("conflict", &["701.2"]),
            ],
            vec![example("stale", &["701.2", "701.20", "701.30"])],
        ] {
            let mut entries = super::super::inventory(index, &[]).unwrap();

            assert!(classify(&mut entries, &areas).is_err());
        }
    }
}
