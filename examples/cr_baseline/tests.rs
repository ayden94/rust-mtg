use super::*;

const CASE: &str = "400.3\tjudge_zones\tredirect\tapplied\tMove to owner\n";
const LOG: &str = "CR_OBS\tjudge_zones\tredirect\tapplied\t\t\n";

fn inventory() -> Inventory {
    serde_json::from_str(
        r#"{"edition":"fixture","entries":[
            {"id":"400"},
            {"id":"400.3","audit":{"disposition":"unsupported","finding":"former gap"},"v8":{}},
            {"id":"400.3a","audit":{"disposition":"partial","finding":"old example"}},
            {"id":"615.2","audit":{"disposition":"reference","finding":"cross reference"}},
            {"id":"705.1","audit":{"disposition":"external","finding":"physical flip"}}
        ]}"#,
    )
    .unwrap()
}

#[test]
fn exact_observation_does_not_upgrade_a_child_or_credit_external_procedures() {
    let input = inventory();
    let cases = CASE.replace("400.3", "400.3 615.2 705.1");

    let report = assess(&input, &cases, LOG).unwrap();

    assert_eq!(report.clauses, 4);
    assert_eq!(report.total.actionable, 2);
    assert_eq!(report.chapters[&'4'].partial, 1);
    assert_eq!(report.chapters[&'4'].unconfirmed, 1);
    assert_eq!(report.total.reference, 1);
    assert_eq!(report.total.external, 1);
}

#[test]
fn missing_anchor_or_duplicate_or_nonclause_evidence_stops_the_report() {
    let input = inventory();
    for cases in [
        String::new(),
        CASE.repeat(2),
        CASE.replace("400.3", "400.3 400"),
        CASE.replace("400.3", "400.3 400.99"),
    ] {
        let result = assess(&input, &cases, LOG);

        assert!(result.is_err(), "{cases}");
    }
}

#[test]
fn another_suite_case_or_outcome_cannot_stand_in_for_the_reviewed_test() {
    let input = inventory();
    for log in [
        LOG.replace("judge_zones", "judge_view"),
        LOG.replace("redirect", "unrelated"),
        LOG.replace("applied", "suspended"),
        LOG.replace("applied", "illegal"),
    ] {
        let result = assess(&input, CASE, &log);

        assert!(result.is_err(), "{log}");
    }
}

#[test]
fn unsupported_requires_an_engine_reason_and_the_same_rule() {
    let input = inventory();
    let cases = CASE.replace("applied", "unsupported:destination");
    let log = "CR_OBS\tjudge_zones\tredirect\tunsupported\tdestination\t400.3\n";

    let report = assess(&input, &cases, log).unwrap();

    assert_eq!(report.total.unsupported, 1);
    assert!(assess(&input, &cases, &log.replace("400.3", "400.3a")).is_err());
    assert!(assess(&input, &cases, &log.replace("destination", "other")).is_err());
}

#[test]
fn caller_declared_unsupported_effect_never_counts_as_a_gap() {
    let input = inventory();
    let cases = CASE.replace("applied", "unsupported:declaredUnsupportedEffect");
    let log = "CR_OBS\tjudge_zones\tredirect\tunsupported\tdeclaredUnsupportedEffect\t400.3\n";

    let result = assess(&input, &cases, log);

    assert!(result.is_err());
}
