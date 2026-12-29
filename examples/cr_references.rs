//! Rebuild the numeric cross-references from the digest-checked CR body.
//! Run via tools/check-cr.sh; this is not a parser for arbitrary editions.
use std::collections::BTreeMap;
use std::io::{self, Read, Write};

const INDEX: &str = include_str!("../rules/cr-20261106.tsv");

fn expand(start: &str, end: &str) -> String {
    if end.contains('.') {
        end.to_owned()
    } else if end.starts_with(|c: char| c.is_ascii_digit()) {
        format!("{}.{end}", start.split('.').next().unwrap_or_default())
    } else {
        let number = start.trim_end_matches(|c: char| c.is_ascii_lowercase());
        format!("{number}{end}")
    }
}

fn references<'a>(
    source: &str,
    text: &str,
    ids: &[&'a str],
    positions: &BTreeMap<&str, usize>,
) -> Result<Vec<&'a str>, String> {
    let mut result = Vec::new();
    for word in text.split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '.' | '-' | '–'))
    {
        let word = word.trim_end_matches('.');
        if word.bytes().take_while(u8::is_ascii_digit).count() != 3 {
            continue;
        }
        // The three bare 100s in these two clauses are deck sizes.
        if word == "100" && matches!(source, "702.124b" | "903.5a") {
            continue;
        }
        let (first, last) = match word.split_once(['–', '-']) {
            Some((a, b)) => (a, expand(a, b)),
            None => (word, word.to_owned()),
        };
        let position = |id: &str| {
            positions
                .get(id)
                .copied()
                .ok_or_else(|| format!("{source}: unresolved reference {word}"))
        };
        let from = position(first)?;
        let to = position(&last)?;
        let letter = |id: &str| id.ends_with(|c: char| c.is_ascii_lowercase());
        if from > to || letter(first) != letter(&last) {
            return Err(format!("{source}: invalid range {word}"));
        }
        // Source order skips absent letters; numeric ranges exclude children.
        for &target in &ids[from..=to] {
            if letter(target) == letter(first) && !result.contains(&target) {
                result.push(target);
            }
        }
    }
    Ok(result)
}

fn extract(text: &str) -> Result<String, String> {
    let mut ids = Vec::new();
    let mut lines = BTreeMap::new();
    for row in INDEX.lines() {
        let (line, id) = row.split_once('\t').ok_or("Invalid CR index")?;
        lines.insert(line.parse::<usize>().map_err(|e| e.to_string())?, id);
        ids.push(id);
    }
    let positions = ids.iter().copied().zip(0..).collect();
    let last = *lines.last_key_value().ok_or("Empty index")?.0;
    let mut output = String::new();
    let body: Vec<_> = text.lines().take(last).collect();
    if body.len() != last {
        return Err("Truncated CR input".into());
    }
    let mut labels = lines.into_iter().peekable();
    while let Some((line, id)) = labels.next() {
        if !id.contains('.') {
            continue;
        }
        let end = labels.peek().map_or(last, |(next, _)| next - 1);
        let (label, first) = body[line - 1].split_once(' ').ok_or("Missing CR label")?;
        if label.trim_end_matches('.') != id {
            return Err(format!("Expected {id} at line {line}"));
        }
        let mut paragraph = first.to_owned();
        for continuation in &body[line..end] {
            let part = continuation.trim();
            if !part.is_empty() && !part.starts_with("Example") {
                paragraph.push(' ');
                paragraph.push_str(part);
            }
        }
        let targets = references(id, &paragraph, &ids, &positions)?;
        if !targets.is_empty() {
            output.push_str(&format!("{id}\t{}\n", targets.join(" ")));
        }
    }
    Ok(output)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    let output = extract(&text)?;
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_follow_the_index_without_inventing_letters_or_including_children() {
        let ids = ["119.9", "119.9a", "119.10", "608.2j", "608.2k", "608.2m"];
        let positions = ids.into_iter().zip(0..).collect();
        let text = "119.9–10, 608.2j-m and 608.2j; 119.9–119.10.";

        let result = references("100.1", text, &ids, &positions).unwrap();

        assert_eq!(result, ["119.9", "119.10", "608.2j", "608.2k", "608.2m"]);
    }

    #[test]
    fn unresolved_or_backwards_ranges_fail_instead_of_losing_an_edge() {
        let ids = ["100.1", "100.2"];
        let positions = ids.into_iter().zip(0..).collect();
        for text in ["100.2–1", "100.1–3", "100.1 and 100.9"] {
            assert!(references("200.1", text, &ids, &positions).is_err());
        }
    }
}
