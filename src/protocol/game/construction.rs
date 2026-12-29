use super::super::json_input::typed_request;
use super::*;
use crate::judge_construction::count_with_limit;
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    version: u8,
    operation: String,
    format: Option<String>,
    policy: Option<Legality>,
    cards: Option<Vec<Card>>,
    fuel: Option<u64>,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Legality {
    Legal,
    Banned,
    Restricted,
    Unknown,
    External,
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum Copies {
    Standard,
    Unlimited,
    AtMost(u64),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Card {
    printings: Vec<Printing>,
    legality: Option<Legality>,
    traditional: Option<bool>,
    types: Option<Vec<Kind>>,
    basic: Option<bool>,
    snow: Option<bool>,
    copies: Option<Copies>,
    pool: Option<u64>,
    commander: Option<Commander>,
    identity: Option<Vec<u8>>,
    basic_land_types: Option<Vec<LandType>>,
    produces: Option<Vec<u8>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Printing {
    english_name: String,
    printed_name: Option<String>,
    main: u64,
    sideboard: u64,
}

#[derive(Deserialize, Clone, Copy)]
enum LandType {
    Plains,
    Island,
    Swamp,
    Mountain,
    Forest,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Commander {
    legendary: bool,
    vehicle: bool,
    spacecraft: bool,
    has_pt_box: Option<bool>,
    can_be_commander: bool,
    partner: Option<Partner>,
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
enum Partner {
    None,
    #[serde(rename = "partner")]
    Open,
    CharacterSelect,
    FatherAndSon,
    FriendsForever,
    Survivors,
    With(String),
    Other,
}

fn invalid(reason: &'static str) -> Stop {
    Stop::InvalidState { reason }
}

fn unknown(rule: &'static str, reason: &'static str) -> Stop {
    Stop::Indeterminate { rule, reason }
}

fn add(a: u64, b: u64) -> Result<u64> {
    Ok(count_with_limit(a, b, None).ok_or_else(capacity)?.0)
}

fn colors(set: &[u8]) -> Result<()> {
    if set.len() > 5
        || set
            .iter()
            .any(|&c| c >= 5 || set.iter().filter(|&&x| x == c).count() != 1)
    {
        return Err(invalid("colors"));
    }
    Ok(())
}

struct Report {
    events: Vec<Event>,
    fuel: u64,
    illegal: bool,
    external: bool,
    unknown: bool,
}

impl Report {
    fn spend(&mut self) -> Result<()> {
        self.fuel = self
            .fuel
            .checked_sub(1)
            .ok_or(Stop::Suspended { reason: "fuel" })?;
        Ok(())
    }

    fn record(&mut self, rules: &[&'static str], event: &'static str, details: Value) {
        self.events.push(Event {
            rules: rules.to_vec(),
            event,
            details,
        });
    }

    fn fail(&mut self, rule: &'static str, reason: &'static str, index: Option<usize>) {
        self.illegal = true;
        self.record(&[rule], "violation", json!({"reason":reason,"card":index}));
    }

    fn missing(&mut self, rule: &'static str, field: &'static str, index: Option<usize>) {
        self.unknown = true;
        self.record(&[rule], "unknown", json!({"field":field,"card":index}));
    }

    fn policy(&mut self, legality: Option<Legality>, index: Option<usize>) -> Result<()> {
        match legality {
            Some(Legality::Legal) => (),
            Some(Legality::Restricted) if index.is_some() => (),
            Some(Legality::Restricted) => return Err(invalid("restrictedPolicy")),
            Some(Legality::Banned) => self.fail("100.6", "banned", index),
            Some(Legality::External) => {
                self.external = true;
                self.record(&["100.6"], "external", json!({"card":index}));
            }
            None | Some(Legality::Unknown) => self.missing("100.6", "legality", index),
        }
        Ok(())
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.trim() == name && !name.chars().any(char::is_control)
}

// One class contains every submitted translation and interchangeable name.
// A shared English name may never be split across classes to reset a limit.
fn quantities<'a>(
    report: &mut Report,
    card: &'a Card,
    names: &mut BTreeSet<&'a str>,
) -> Result<(u64, u64)> {
    let mut class = BTreeSet::new();
    let (mut main, mut side) = (0, 0);
    for print in &card.printings {
        report.spend()?;
        if !valid_name(&print.english_name)
            || print
                .printed_name
                .as_deref()
                .is_some_and(|s| !valid_name(s))
            || (print.main == 0 && print.sideboard == 0)
        {
            return Err(invalid("printing"));
        }
        let name = print.english_name.as_str();
        if class.insert(name) && !names.insert(name) {
            return Err(invalid("overlappingNames"));
        }
        main = add(main, print.main)?;
        side = add(side, print.sideboard)?;
    }
    if class.is_empty() {
        return Err(invalid("emptyClass"));
    }
    Ok((main, side))
}

fn check_copies(
    report: &mut Report,
    format: &str,
    card: &Card,
    i: usize,
    main: u64,
    side: u64,
) -> Result<()> {
    report.policy(card.legality, Some(i))?;
    match card.traditional {
        Some(false) => report.fail("108.2a", "nontraditional", Some(i)),
        None => report.missing("108.2a", "traditional", Some(i)),
        Some(true) => (),
    }
    let land = match &card.types {
        Some(types) if types.is_empty() => return Err(invalid("emptyTypes")),
        Some(types) => types.contains(&Kind::Land),
        None => {
            report.missing("205.4c", "types", Some(i));
            false
        }
    };
    if card.basic == Some(true) && card.types.is_some() && !land {
        return Err(invalid("basicNonland"));
    }
    let basic = card.basic == Some(true) && land;
    let commander = format == "commander";
    let limited = format == "limited";
    let rule = if commander { "903.5b" } else { "100.2a" };
    let default = if commander { 1 } else { 4 };
    let limit = match card.copies {
        Some(Copies::AtMost(0)) => return Err(invalid("zeroCopyLimit")),
        Some(Copies::AtMost(n)) => Some(n),
        Some(Copies::Unlimited) => None,
        Some(Copies::Standard) if limited || basic => None,
        None => {
            report.missing("113.6n", "copies", Some(i));
            None
        }
        _ if card.types.is_none() || (land && card.basic.is_none()) => {
            report.missing("205.4c", "basic", Some(i));
            None
        }
        Some(Copies::Standard) => Some(default),
    };
    let (total, within) = count_with_limit(main, side, limit).ok_or_else(capacity)?;
    if !within {
        let source = if matches!(card.copies, Some(Copies::AtMost(_))) {
            "113.6n"
        } else {
            rule
        };
        report.fail(source, "copies", Some(i));
    }
    if card.legality == Some(Legality::Restricted) && total > 1 {
        report.fail("113.6n", "restricted", Some(i));
    }
    if limited {
        match card.pool {
            Some(n) if total > n => report.fail("100.2b", "outsidePool", Some(i)),
            Some(n) if total < n => report.fail("100.4b", "unusedPool", Some(i)),
            None => report.missing("100.2b", "pool", Some(i)),
            _ => (),
        }
    } else if card.pool.is_some() {
        return Err(invalid("unexpectedPool"));
    }
    let rules: &[&str] = match format {
        "limited" => &["100.2b", "100.4b", "113.6n"],
        "commander" => &["903.5b", "201.2", "201.3b", "205.4c", "113.6n"],
        _ => &["100.2a", "100.4a", "201.2", "201.3b", "205.4c", "113.6n"],
    };
    report.record(rules, "copies", json!({
        "card":i,"main":main,"sideboard":side,"combined":total,"limit":limit,
        "basicLand":basic,"snow":card.snow,"restricted":card.legality==Some(Legality::Restricted)
    }));
    Ok(())
}

fn pairing(a: &Partner, b: &Partner, first: &Card, second: &Card) -> bool {
    let named = |card: &Card, name: &str| card.printings.iter().any(|p| p.english_name == name);
    match (a, b) {
        (Partner::None, _) | (_, Partner::None) => false,
        (Partner::With(x), Partner::With(y)) => named(second, x) && named(first, y),
        _ => a == b,
    }
}

fn check_commanders(
    report: &mut Report,
    cards: &[Card],
    commanders: &[(usize, &Commander)],
) -> Result<()> {
    match commanders {
        [] => report.fail("903.3", "missingCommander", None),
        [(i, c)] => {
            if !c.can_be_commander {
                let creature = cards[*i]
                    .types
                    .as_ref()
                    .is_some_and(|t| t.contains(&Kind::Creature));
                if !c.legendary {
                    report.fail("903.3", "notLegendary", Some(*i));
                } else if !creature && !c.vehicle && cards[*i].types.is_some() {
                    if c.spacecraft && c.has_pt_box.is_none() {
                        report.missing("903.3", "hasPtBox", Some(*i));
                    } else if !c.spacecraft || c.has_pt_box != Some(true) {
                        report.fail("903.3", "commanderType", Some(*i));
                    }
                }
            }
        }
        [(i, a), (j, b)] => {
            if !a.legendary || !b.legendary {
                report.fail("702.124a", "notLegendary", None);
            }
            match (&a.partner, &b.partner) {
                (Some(Partner::Other), _) | (_, Some(Partner::Other)) => {
                    report.external = true;
                    report.record(&["702.124a"], "external", json!({"field":"partner"}));
                }
                (Some(x), Some(y)) => {
                    if !pairing(x, y, &cards[*i], &cards[*j]) {
                        let rule = match (x, y) {
                            (Partner::With(_), Partner::With(_)) => "702.124j",
                            (Partner::None, _) | (_, Partner::None) => "702.124a",
                            _ => "702.124f",
                        };
                        report.fail(rule, "incompatiblePartners", None);
                    }
                }
                _ => report.missing("702.124a", "partner", None),
            }
        }
        _ => report.fail("702.124g", "tooManyCommanders", None),
    }
    let mut union = BTreeSet::new();
    let mut complete = matches!(commanders.len(), 1 | 2);
    for &(i, _) in commanders {
        if let Some(identity) = &cards[i].identity {
            union.extend(identity.iter().copied());
        } else {
            complete = false;
        }
    }
    for (i, card) in cards.iter().enumerate() {
        report.spend()?;
        let outside = |set: &[u8]| complete && set.iter().any(|c| !union.contains(c));
        match &card.identity {
            None => report.missing("903.4", "identity", Some(i)),
            Some(set) if outside(set) => report.fail("903.5c", "identity", Some(i)),
            _ => (),
        }
        let Some(types) = &card.basic_land_types else {
            if card.types.as_ref().is_some_and(|t| t.contains(&Kind::Land)) {
                report.missing("903.5d", "basicLandTypes", Some(i));
            }
            continue;
        };
        if !types.is_empty() {
            let intrinsic: Vec<_> = types.iter().map(|&t| t as u8).collect();
            colors(&intrinsic)?;
            if card
                .types
                .as_ref()
                .is_some_and(|t| !t.contains(&Kind::Land))
            {
                return Err(invalid("landSubtype"));
            }
            match &card.produces {
                Some(set) if !intrinsic.iter().all(|c| set.contains(c)) => {
                    return Err(invalid("intrinsicMana"));
                }
                Some(set) if outside(set) => report.fail("903.5d", "landProduction", Some(i)),
                None if outside(&intrinsic) => report.fail("903.5d", "landProduction", Some(i)),
                None => report.missing("903.5d", "produces", Some(i)),
                _ => (),
            }
        }
    }
    let indices: Vec<_> = commanders.iter().map(|&(i, _)| i).collect();
    report.record(
        &["103.2c", "903.6", "903.4", "702.124c"],
        "commandZone",
        json!({"cards":indices,"identity":complete.then_some(union)}),
    );
    Ok(())
}

fn judge(request: Request) -> Result<Value> {
    let format = match request.format.as_deref() {
        Some(f @ ("constructed" | "limited" | "commander")) => f,
        Some(_) => return Err(unsupported("100.2", "format")),
        None => return Err(unknown("100.2", "format")),
    };
    let cards = request.cards.ok_or_else(|| unknown("100.2", "cards"))?;
    let mut report = Report {
        events: vec![],
        fuel: request.fuel.unwrap_or(65536),
        illegal: false,
        external: false,
        unknown: false,
    };
    report.policy(request.policy, None)?;
    let mut names = BTreeSet::new();
    let mut commanders = vec![];
    let (mut main, mut side) = (0, 0);
    for (i, card) in cards.iter().enumerate() {
        report.spend()?;
        let (m, s) = quantities(&mut report, card, &mut names)?;
        main = add(main, m)?;
        side = add(side, s)?;
        for set in [&card.identity, &card.produces].into_iter().flatten() {
            colors(set)?;
        }
        if let Some(c) = &card.commander {
            if matches!(&c.partner, Some(Partner::With(s)) if !valid_name(s)) {
                return Err(invalid("partnerName"));
            }
            if m == 0 || format != "commander" {
                report.fail("903.3", "designation", Some(i));
            }
            commanders.push((i, c));
        }
        check_copies(&mut report, format, card, i, m, s)?;
    }
    let (min, rule) = match format {
        "constructed" => (60, "100.2a"),
        "limited" => (40, "100.2b"),
        _ => (100, "903.5a"),
    };
    report.record(
        &[rule, "103.2a"],
        "deckSize",
        json!({"main":main,"sideboard":side}),
    );
    if main < min || (format == "commander" && main != 100) {
        report.fail(rule, "deckSize", None);
    }
    if format == "constructed" && side > 15 {
        report.fail("100.4a", "sideboardSize", None);
    }
    if format == "commander" {
        if side != 0 {
            report.fail("903.5f", "sideboard", None);
        }
        check_commanders(&mut report, &cards, &commanders)?;
    }
    let (status, verdict) = if report.illegal {
        ("illegal", "illegal")
    } else if report.external {
        ("unsupported", "external")
    } else if report.unknown {
        ("indeterminate", "unknown")
    } else {
        ("applied", "legal")
    };
    Ok(json!({
        "status":status,"verdict":verdict,"events":report.events,
        "remainingFuel":report.fuel,"main":main,"sideboard":side
    }))
}

pub(super) fn execute(input: Value) -> std::result::Result<Value, Value> {
    let request: Request = typed_request(&input)
        .map_err(|e| json!({"version":8,"status":"invalidRequest","reason":e.to_string()}))?;
    if request.version != 8 || request.operation != "deck" {
        return Err(json!({"version":8,"status":"invalidRequest","reason":"operation"}));
    }
    let mut response = judge(request).unwrap_or_else(|stop| json!(stop));
    response["version"] = json!(8);
    response["edition"] = json!("2026-11-06");
    if matches!(
        response["status"].as_str(),
        Some("illegal" | "invalidState")
    ) {
        Err(response)
    } else {
        Ok(response)
    }
}
