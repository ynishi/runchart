//! Tests of the views of every command, with the input they share.

use serde_json::{Value, json};

use super::*;
use crate::app::usecase::{self, Input};
use crate::domain::definitions::Definitions;
use crate::domain::fact::Records;
use crate::domain::fact::tests::{judgement, trial};
use crate::domain::slice::Slice;

fn input() -> Input {
    let trials = vec![
        trial("t1", "u1", "implement", 1),
        trial("t2", "u2", "implement", 2),
    ];
    let judgements = vec![
        judgement("review", "u1", true, 3),
        judgement("review", "u2", false, 4),
    ];
    Input {
        records: Records::new(trials, judgements).unwrap(),
        summary: InputSummary {
            lines_read: 4,
            ..InputSummary::default()
        },
    }
}

#[test]
fn the_text_and_the_json_of_a_report_carry_the_same_figures() {
    let input = input();
    let definitions = Definitions::defaults_for(&input.records);
    let report = usecase::report(&input, &definitions, &Slice::whole());
    let text = report_text(&report);
    assert!(
        text.starts_with("slice: whole\ninput: 4 lines read, 0 unread\n"),
        "{text}"
    );
    assert!(text.contains("review v1: 1/2  rate 0.500"), "{text}");
    assert!(text.contains("cannot tell"), "{text}");
    let json: Value = serde_json::from_str(&report_json(&report).unwrap()).unwrap();
    assert_eq!(json["v"], 1);
    assert_eq!(json["command"], "report");
    assert_eq!(json["rows"][0]["metric"], "review");
    assert_eq!(json["rows"][0]["kind"], "rate");
    assert_eq!(json["rows"][0]["estimate"]["good"], 1);
    assert_eq!(json["rows"][0]["standing"], "cannot_tell");
    assert_eq!(json["rows"][1]["kind"], "value");
    assert_eq!(json["input"]["lines_read"], 4);
}

#[test]
fn a_report_without_charts_or_experiments_says_so() {
    let input = input();
    let definitions = Definitions::defaults_for(&input.records);
    let charts = usecase::chart(&input, &definitions, &Slice::whole());
    assert!(chart_text(&charts).contains("no chart is defined"));
    let compared =
        usecase::compare_experiments(&input, &definitions, &Slice::whole(), None).unwrap();
    assert!(compare_text(&compared).contains("no experiment is defined"));
    let json: Value = serde_json::from_str(&compare_json(&compared).unwrap()).unwrap();
    assert_eq!(json["rows"], json!([]));
    // No run without a cost: the key is left out, as before.
    assert!(json["input"].get("unpriced_runs").is_none());
}

#[test]
fn an_analysis_is_printed_from_its_finding_alone() {
    let input = input();
    let definitions = Definitions::defaults_for(&input.records);
    let report = usecase::analyse_one(
        &input,
        &definitions,
        &Slice::whole(),
        "wilson",
        std::collections::BTreeMap::new(),
        &crate::domain::metric::MetricId::new("review").unwrap(),
        None,
    )
    .unwrap();
    let text = analysis_text(&report);
    assert!(
        text.contains(
            "review v1 wilson: cannot tell: the interval holds the baseline (cannot_tell)"
        ),
        "{text}"
    );
    assert!(text.contains("    good: 1/2\n"), "{text}");
    assert!(text.contains("    rate: 0.500\n"), "{text}");
    assert!(text.contains("    interval: 95% ["), "{text}");
    let json: Value = serde_json::from_str(&analysis_json(&report).unwrap()).unwrap();
    assert_eq!(json["v"], 1);
    assert_eq!(json["command"], "analyse");
    let row = &json["rows"][0];
    assert_eq!(row["method"], "wilson");
    assert_eq!(row["target"], json!({"kind": "metric", "id": "review"}));
    assert_eq!(row["evidence"]["state"], "enough");
    assert_eq!(
        row["figures"][0],
        json!({"label": "good", "kind": "fraction", "part": 1, "whole": 2})
    );
    assert_eq!(row["figures"][1]["unit"], "proportion");
    assert_eq!(row["conclusion"]["code"], "cannot_tell");
}

#[test]
fn a_number_is_printed_by_its_unit_alone() {
    // Two figures that would print alike are printed by their unit all the
    // same, whatever else is in the list.
    let figures = [
        Labelled {
            label: "median".to_owned(),
            quantity: Quantity::scalar(2.5004, Unit::Number),
        },
        Labelled {
            label: "limit".to_owned(),
            quantity: Quantity::scalar(2.5, Unit::Number),
        },
        Labelled {
            label: "change".to_owned(),
            quantity: Quantity::scalar(2.04, Unit::Points),
        },
        Labelled {
            label: "other change".to_owned(),
            quantity: Quantity::scalar(2.0400000001, Unit::Points),
        },
    ];
    let text = figures_text(&figures, "", UtcOffset::UTC);
    assert_eq!(
        text,
        "median: 2.500\nlimit: 2.500\nchange: +2.0pt\nother change: +2.0pt\n"
    );
    assert_eq!(
        quantity_text(
            &Quantity::interval95(-1.24, 3.0, Unit::Percent),
            UtcOffset::UTC
        ),
        "95% [-1.2%, +3.0%]"
    );
}

#[test]
fn a_ratio_near_1_shows_which_side_of_1_it_is_on() {
    assert_eq!(scalar_text(1.0, Unit::Ratio), "1.000");
    assert_eq!(scalar_text(0.937, Unit::Ratio), "0.937");
    assert_eq!(scalar_text(1.0004, Unit::Ratio), "1.0004");
    assert_eq!(scalar_text(0.99996, Unit::Ratio), "0.99996");
    assert_eq!(scalar_text(1.000_000_3, Unit::Ratio), "1.0000003");
    assert_eq!(
        quantity_text(
            &Quantity::interval95(0.999_98, 1.000_02, Unit::Ratio),
            UtcOffset::UTC
        ),
        "95% [0.99998, 1.00002]"
    );
    // Beyond 12 decimals the number is printed as it is.
    assert_eq!(
        scalar_text(1.0 + 1e-14, Unit::Ratio),
        format!("{}", 1.0 + 1e-14)
    );
    // A proportion or a number near 1 keeps its 3 decimals.
    assert_eq!(scalar_text(0.9999, Unit::Proportion), "1.000");
    assert_eq!(scalar_text(1.0004, Unit::Number), "1.000");
}

#[test]
fn a_probability_too_small_for_its_decimals_is_a_bound_not_zero() {
    for (value, text) in [
        // What the four decimals can show is printed as before.
        (0.0312, "0.0312"),
        (0.5, "0.5000"),
        (0.0001, "0.0001"),
        (0.000_05, "0.0001"),
        (0.9999, "0.9999"),
        (0.999_949, "0.9999"),
        // Below what they show: the bound. A tail too small for a number
        // is worked out as 0, and is printed as the bound too.
        (0.000_000_03, "< 0.0001"),
        (0.000_049, "< 0.0001"),
        (1e-300, "< 0.0001"),
        (0.0, "< 0.0001"),
        // Above it: the bound on the other side, 1 included.
        (0.999_96, "> 0.9999"),
        (1.0 - 1e-12, "> 0.9999"),
        (1.0, "> 0.9999"),
    ] {
        assert_eq!(probability_text(value), text, "{value}");
        assert_eq!(scalar_text(value, Unit::Probability), text, "{value}");
    }
    // A finding prints it so, in a figure and in an interval, and the JSON
    // keeps the number.
    let finding = Finding::new("logit", Evidence::Enough)
        .figure("p value", Quantity::scalar(3e-8, Unit::Probability))
        .figure("other p value", Quantity::scalar(0.0312, Unit::Probability));
    let text = finding_text("logit", &finding, Counts::default(), UtcOffset::UTC);
    assert!(text.contains("    p value: < 0.0001\n"), "{text}");
    assert!(text.contains("    other p value: 0.0312\n"), "{text}");
    assert!(!text.contains("0.0000"), "{text}");
    assert_eq!(
        quantity_text(
            &Quantity::interval95(3e-8, 0.999_99, Unit::Probability),
            UtcOffset::UTC
        ),
        "95% [< 0.0001, > 0.9999]"
    );
    let json = serde_json::to_value(finding_dto(&finding, UtcOffset::UTC)).unwrap();
    assert_eq!(json["figures"][0]["value"], json!(3e-8), "{json}");
    // A proportion keeps its decimals: it is a share that was counted.
    assert_eq!(scalar_text(0.000_04, Unit::Proportion), "0.000");
}

#[test]
fn a_small_value_of_a_metric_keeps_three_significant_figures() {
    for (value, text) in [
        // At or above 0.1, and 0: three decimals, as before.
        (0.0, "0.000"),
        (0.1, "0.100"),
        (0.5, "0.500"),
        (1.0, "1.000"),
        (137_998.0, "137998.000"),
        (-2.5, "-2.500"),
        // Below 0.1: the decimals that show three significant figures.
        (0.05, "0.0500"),
        (0.015, "0.0150"),
        (0.004, "0.00400"),
        (0.0004, "0.000400"),
        (-0.004, "-0.00400"),
        // Just under a power of ten: three figures after rounding.
        (0.09996, "0.100"),
        (0.009_999_6, "0.0100"),
        (0.0996, "0.0996"),
        // Never more than 12 decimals.
        (1e-14, "0.000000000000"),
    ] {
        assert_eq!(amount_text(value), text, "{value}");
    }
    assert_ne!(amount_text(0.0004), amount_text(0.004));
    // A figure of a finding that is a value of a metric prints the same
    // way; a statistic keeps the decimals of its unit.
    assert_eq!(scalar_text(0.0004, Unit::Amount), "0.000400");
    assert_eq!(scalar_text(0.004, Unit::Amount), "0.00400");
    assert_eq!(scalar_text(2.5004, Unit::Amount), "2.500");
    assert_eq!(scalar_text(0.0004, Unit::Number), "0.000");
    assert_eq!(
        quantity_text(
            &Quantity::interval95(0.0004, 0.004, Unit::Amount),
            UtcOffset::UTC
        ),
        "95% [0.000400, 0.00400]"
    );
    assert_eq!(
        serde_json::to_value(unit_dto(Unit::Amount)).unwrap(),
        json!("amount")
    );
    assert_eq!(amount(None), "-");
    assert_eq!(amount(Some(0.004)), "0.00400");
}

#[test]
fn a_run_without_a_cost_is_printed_with_why() {
    let mut input = input();
    input.summary.unpriced.push(crate::app::ports::Unpriced {
        run: crate::domain::fact::RunKey::new("r2").unwrap(),
        reason: "the price table holds no price for the model m".to_owned(),
    });
    let definitions = Definitions::defaults_for(&input.records);
    let report = usecase::report(&input, &definitions, &Slice::whole());
    assert!(
        report_text(&report).contains("no cost for the run r2: the price table holds no price"),
        "{}",
        report_text(&report)
    );
    let json: Value = serde_json::from_str(&report_json(&report).unwrap()).unwrap();
    assert_eq!(json["input"]["unpriced_runs"][0]["run"], "r2");
}

/// Every value of a key `state`, at any depth of a JSON value.
fn states(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                if let Some(text) = inner.as_str().filter(|_| key == "state") {
                    found.push(text.to_owned());
                }
                states(inner, found);
            }
        }
        Value::Array(items) => {
            for item in items {
                states(item, found);
            }
        }
        _ => {}
    }
}

const REFERENCE: [f64; 8] = [10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];

fn xmr(after: &[f64], scale: Scale) -> ValueChart {
    let mut values = REFERENCE.to_vec();
    values.extend_from_slice(after);
    ValueChart::of(
        &crate::domain::metric::tests::cost_series(&values),
        &crate::domain::chart::ReferencePeriod::First(8),
        scale,
    )
}

#[test]
fn the_json_of_an_xmr_chart_never_says_signal() {
    // 30 is beyond the limits: the first point to look at, the latest and
    // the state at the end.
    let chart = xmr(&[11.0, 30.0], Scale::Linear);
    let json = serde_json::to_value(value_chart_dto(&chart, UtcOffset::UTC)).unwrap();
    assert_eq!(json["state"], "look_at");
    assert_eq!(json["signals"]["at_end"]["state"], "look_at");
    assert_eq!(json["signals"]["at_end"]["rule"], "beyond_limits");
    assert!(json["signals"].get("end_statistic").is_none());
    let mut found = Vec::new();
    states(&json, &mut found);
    assert_eq!(found.len(), 2, "{json}");
    assert!(found.iter().all(|state| state != "signal"), "{json}");
    let text = value_chart_text(&chart, ChartOrigin::CommandLine, UtcOffset::UTC);
    assert!(
        text.contains("; at the end: a point to look at at point 2 looked at"),
        "{text}"
    );
    assert!(!text.contains("signal at"), "{text}");
}

#[test]
fn a_rate_chart_gives_its_statistic_at_the_end() {
    use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
    use crate::domain::fact::Rate;
    // One failure in five: each climb of the statistic falls back to 0.
    let verdicts: Vec<bool> = (0..60).map(|i| i % 5 != 0).collect();
    let spec = CusumSpec::new(
        ReferenceRate::Declared(Rate::new(0.2).unwrap()),
        Rate::new(0.4).unwrap(),
        370.0,
    )
    .unwrap();
    let chart = RateChart::of(
        &crate::domain::metric::tests::rate_series(&verdicts),
        &ReferencePeriod::First(0),
        &spec,
    )
    .unwrap();
    let text = rate_chart_text(&chart, ChartOrigin::CommandLine, UtcOffset::UTC);
    assert!(
        text.ends_with("\n    signals: 0; at the end: in control, statistic 0.000"),
        "{text}"
    );
    let json = serde_json::to_value(rate_chart_dto(&chart, UtcOffset::UTC)).unwrap();
    assert_eq!(json["signals"]["at_end"]["state"], "in_control");
    assert_eq!(json["signals"]["end_statistic"], 0.0);
}

#[test]
fn a_shortened_default_baseline_says_so_in_both_forms() {
    use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
    use crate::domain::fact::Rate;
    let spec =
        CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
    let default = ReferencePeriod::Default(crate::domain::definitions::DEFAULT_BASELINE_RATE);
    // 74 points: a tenth is held at the least of 100, which takes half,
    // 37.
    let verdicts: Vec<bool> = (0..74).map(|i| i % 5 != 0).collect();
    let chart = RateChart::of(
        &crate::domain::metric::tests::rate_series(&verdicts),
        &default,
        &spec,
    )
    .unwrap();
    let text = rate_chart_text(&chart, ChartOrigin::CommandLine, UtcOffset::UTC);
    assert!(
        text.contains("\n    baseline: 37 points (a tenth of the series, at least 100), from "),
        "{text}"
    );
    assert!(
        text.contains(
            "; shortened from 100 to 37: the series has 74 points; fix it with --baseline-first or --baseline-until"
        ),
        "{text}"
    );
    let json = serde_json::to_value(rate_chart_dto(&chart, UtcOffset::UTC)).unwrap();
    assert_eq!(json["baseline"]["points"], 37);
    assert_eq!(json["baseline"]["shortened_from"], 100);
    assert_eq!(json["baseline"]["chosen"], "tenth_below_least");
    assert!(json["baseline"].get("far_from_rest").is_none(), "{json}");
    // 30 points: half is under the 20 a p0 needs.
    let short = RateChart::of(
        &crate::domain::metric::tests::rate_series(&[true; 30]),
        &default,
        &spec,
    )
    .unwrap();
    let text = rate_chart_text(&short, ChartOrigin::CommandLine, UtcOffset::UTC);
    assert!(
        text.starts_with("too short to chart: it has 30 points and needs 40; the default baseline is half the series and needs at least 20 points: give one with --baseline-first or --baseline-until"),
        "{text}"
    );
    // A baseline given by hand says nothing of how it was chosen.
    let given = RateChart::of(
        &crate::domain::metric::tests::rate_series(&verdicts),
        &ReferencePeriod::First(37),
        &spec,
    )
    .unwrap();
    let text = rate_chart_text(&given, ChartOrigin::CommandLine, UtcOffset::UTC);
    assert!(text.contains("\n    baseline: 37 points, from "), "{text}");
    let json = serde_json::to_value(rate_chart_dto(&given, UtcOffset::UTC)).unwrap();
    assert!(json["baseline"].get("chosen").is_none(), "{json}");
}

#[test]
fn a_p_chart_with_no_centre_names_the_rule_of_the_limits_asked_for() {
    use crate::domain::chart::PeriodSpec;
    use crate::domain::period::{DerivedKey, UtcOffset};
    // A chart too short to have a centre: no limits were used yet.
    let short = |limits: LimitsChoice| PChart {
        spec: PeriodSpec::new(DerivedKey::Day, 20)
            .unwrap()
            .with_limits(limits),
        offset: UtcOffset::UTC,
        centre: None,
        reference_periods: 0,
        reference_units: 0,
        reference_range: None,
        looked_at: 0,
        rows: Vec::new(),
        state: RateState::TooShort { have: 1, need: 2 },
        signals: None,
        default_baseline: None,
        limits_used: None,
    };
    let laney = period_chart_text(
        &short(LimitsChoice::Laney),
        ChartOrigin::CommandLine,
        UtcOffset::UTC,
    );
    assert!(
        laney.contains(": Laney's p′ limits of a period of n units p ± 3 s sqrt(p (1 - p) / n), clipped to [0, 1]; a period of fewer than 20 units is not judged\n"),
        "{laney}"
    );
    assert!(!laney.contains("\n    limits:"), "{laney}");
    let auto = period_chart_text(
        &short(LimitsChoice::Auto),
        ChartOrigin::CommandLine,
        UtcOffset::UTC,
    );
    assert!(
        auto.contains(": limits chosen by auto once the reference is drawn (laney from 6 judged reference periods, binomial below); a period of fewer than 20 units is not judged\n"),
        "{auto}"
    );
    assert!(!auto.contains("sqrt"), "{auto}");
    let binomial = period_chart_text(
        &short(LimitsChoice::Binomial),
        ChartOrigin::CommandLine,
        UtcOffset::UTC,
    );
    assert!(
        binomial.contains(
            ": limits of a period of n units p ± 3 sqrt(p (1 - p) / n), clipped to [0, 1];"
        ),
        "{binomial}"
    );
}

#[test]
fn a_reference_too_short_names_the_options_or_the_keys_by_its_origin() {
    use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
    use crate::domain::fact::Rate;
    let spec =
        CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
    // A moment before the fifth point: four reference points of 20.
    let chart = RateChart::of(
        &crate::domain::metric::tests::rate_series(&[true; 30]),
        &ReferencePeriod::Until(crate::domain::fact::Timestamp::from_millis(4001)),
        &spec,
    )
    .unwrap();
    assert_eq!(
        rate_chart_text(&chart, ChartOrigin::CommandLine, UtcOffset::UTC)
            .lines()
            .next(),
        Some(
            "the reference period holds 4 points and needs 20; change it with --baseline-first or --baseline-until"
        )
    );
    assert_eq!(
        rate_chart_text(&chart, ChartOrigin::DefinitionsFile, UtcOffset::UTC)
            .lines()
            .next(),
        Some(
            "the reference period holds 4 points and needs 20; change \"reference\" of the chart in the definitions file"
        )
    );
}

#[test]
fn a_rate_chart_gives_its_baseline_and_its_count_against_chance_in_both_forms() {
    use crate::domain::chart::{CusumSpec, ReferencePeriod, Sides};
    use crate::domain::fact::Rate;
    let mut verdicts: Vec<bool> = (0..200).map(|i| i % 5 != 0).collect();
    verdicts.extend(vec![true; 200]);
    let spec = CusumSpec::from_keys(
        Some(Rate::new(0.2).unwrap()),
        Sides::Both,
        Some(Rate::new(0.4).unwrap()),
        Some(Rate::new(0.1).unwrap()),
        None,
    )
    .unwrap();
    let chart = RateChart::of(
        &crate::domain::metric::tests::rate_series(&verdicts),
        &ReferencePeriod::First(0),
        &spec,
    )
    .unwrap();
    let text = rate_chart_text(&chart, ChartOrigin::CommandLine, UtcOffset::UTC);
    assert!(text.starts_with("SIGNAL at point "), "{text}");
    assert!(text.contains("the rate of failure fell"), "{text}");
    assert!(
        text.contains("\n    lower Bernoulli CUSUM (a fall of the rate of failure, p1 below p0): p0 0.200, p1 0.100,"),
        "{text}"
    );
    assert!(text.contains("\n    upper side: signals 0"), "{text}");
    assert!(
        text.contains("\n    baseline: no points; centre p0 0.200"),
        "{text}"
    );
    assert!(
        text.contains("\n    false signals expected by chance at the average run length reached: "),
        "{text}"
    );
    let json = serde_json::to_value(rate_chart_dto(&chart, UtcOffset::UTC)).unwrap();
    assert_eq!(json["rule"], "lower_above_limit");
    assert_eq!(json["sides"].as_array().unwrap().len(), 2);
    assert_eq!(json["sides"][1]["design"]["side"], "lower");
    assert_eq!(json["sides"][0]["signals"], 0);
    assert_eq!(json["baseline"]["centre"], 0.2);
    assert!(json["false_signals"]["expected"].is_number(), "{json}");
    let read = chart.false_signals().copied().unwrap();
    assert_eq!(json["false_signals"]["count"], read.count());
    // A declared baseline is never said to be shortened.
    assert!(json["baseline"].get("shortened_from").is_none(), "{json}");
    assert!(!text.contains("shortened from"), "{text}");
    // Two sides: no single statistic at the end.
    assert!(json["signals"].get("end_statistic").is_none());
}

#[test]
fn a_finding_that_is_not_representative_says_why_in_every_form() {
    use crate::app::usecase::Split;
    use crate::domain::metric::MetricId;
    // Two groups of six; in `a` the two bad units carry no cost.
    let key = crate::domain::fact::ConditionKey::new("group").unwrap();
    let mut trials = Vec::new();
    let mut judgements = Vec::new();
    for index in 0..12_i64 {
        let unit = format!("u{index:02}");
        let mut one = trial(&format!("t{index:02}"), &unit, "implement", index * 10);
        let group = if index < 6 { "a" } else { "b" };
        let good = index % 6 < 4;
        one.conditions.insert(key.clone(), group.to_owned());
        if group == "a" && !good {
            one.cost = crate::domain::fact::Measure::Absent(
                crate::domain::fact::AbsentReason::new("not recorded").unwrap(),
            );
        }
        trials.push(one);
        judgements.push(judgement("review", &unit, good, index * 10 + 1));
    }
    let input = Input {
        records: Records::new(trials, judgements).unwrap(),
        summary: InputSummary::default(),
    };
    let definitions = Definitions::defaults_for(&input.records);
    let split = Split {
        condition: key,
        reference: "a".to_owned(),
        other: "b".to_owned(),
        cost: None,
    };
    let given = std::collections::BTreeMap::from([
        (
            "value_metric".to_owned(),
            crate::domain::analysis::Param::Text("cost".to_owned()),
        ),
        (
            "needed".to_owned(),
            crate::domain::analysis::Param::Number(1.0),
        ),
        (
            "draws".to_owned(),
            crate::domain::analysis::Param::Number(200.0),
        ),
    ]);
    let report = usecase::analyse_one(
        &input,
        &definitions,
        &Slice::whole(),
        "utility",
        given,
        &MetricId::new("review").unwrap(),
        Some(&split),
    )
    .unwrap();
    let full = analysis_text(&report);
    let compact = analysis_compact_text(&report);
    let reason = "every bad unit of the group a (2) carries no value";
    for text in [&full, &compact] {
        assert!(text.contains("not representative: "), "{text}");
        assert!(text.contains(reason), "{text}");
    }
    assert!(
        full.contains("        units left out for the value: 2\n"),
        "{full}"
    );
    assert!(full.contains("        bad among them: 2\n"), "{full}");
    assert!(
        compact.contains("units left out for the value 2, bad among them 2"),
        "{compact}"
    );
    assert!(full.contains("    left-out margin: 0.050\n"), "{full}");
    let json: Value = serde_json::from_str(&analysis_json(&report).unwrap()).unwrap();
    let row = &json["rows"][0];
    assert_eq!(row["evidence"]["state"], "unrepresentative");
    assert!(row["evidence"]["reason"].as_str().unwrap().contains(reason));
    assert!(row["conclusion"].is_null());
}

#[test]
fn the_limits_of_an_xmr_chart_carry_the_lower_limit_as_computed() {
    let chart = xmr(&[11.0], Scale::Linear);
    let json = serde_json::to_value(value_chart_dto(&chart, UtcOffset::UTC)).unwrap();
    // Mean 11.375, mean moving range 10/7: 11.375 - 2.66 x 10/7.
    let computed = json["limits"]["lower_computed"].as_f64().unwrap();
    assert!((computed - 7.575).abs() < 1e-9, "{json}");
    assert_eq!(json["limits"]["lower"], json["limits"]["lower_computed"]);
}

#[test]
fn the_limit_of_the_range_is_a_factor_on_the_log_scale() {
    // Linear: 3.267 x 10/7 = 4.667, an amount of the value.
    let linear = value_chart_text(
        &xmr(&[11.0], Scale::Linear),
        ChartOrigin::CommandLine,
        UtcOffset::UTC,
    );
    assert!(linear.contains(", limit of the range 4.667\n"), "{linear}");
    assert!(!linear.contains('×'), "{linear}");
    let log = value_chart_text(
        &xmr(&[11.0], Scale::Log),
        ChartOrigin::CommandLine,
        UtcOffset::UTC,
    );
    assert!(log.contains(", limit of the range ×"), "{log}");
}

#[test]
fn a_value_chart_that_reads_within_chance_on_the_log_scale_says_so() {
    // 600 values of a log-normal distribution, the first 100 the baseline.
    let mut generator = crate::domain::analysis::random::Generator::new(7);
    let values: Vec<f64> = (0..600).map(|_| generator.normal().exp()).collect();
    let series = crate::domain::metric::tests::cost_series(&values);
    let reference = crate::domain::chart::ReferencePeriod::First(100);
    let linear = ValueChart::of(&series, &reference, Scale::Linear);
    let words = linear.log_scale.expect("the reading").words();
    // The note closes the chart, with how to ask where the chart came from.
    let text = value_chart_text(&linear, ChartOrigin::CommandLine, UtcOffset::UTC);
    assert!(
        text.ends_with(&format!(
            "\n    note: {words}; to chart it on the log scale, give --param scale=log"
        )),
        "{text}"
    );
    let text = value_chart_text(&linear, ChartOrigin::DefinitionsFile, UtcOffset::UTC);
    assert!(
        text.ends_with("; to chart it on the log scale, give scale = \"log\""),
        "{text}"
    );
    let json = serde_json::to_value(value_chart_dto(&linear, UtcOffset::UTC)).unwrap();
    let reading = &json["log_scale"];
    assert_eq!(reading["linear"]["reading"], "above", "{json}");
    assert_eq!(reading["linear"]["points"], 500, "{json}");
    assert_eq!(reading["linear"]["at_most"], 15, "{json}");
    assert_eq!(
        reading["linear"]["count"], json["signals"]["count"],
        "{json}"
    );
    assert_eq!(reading["log"]["reading"], "within", "{json}");
    assert_eq!(reading["left_out_at_zero"], 0, "{json}");
    // The chart on the log scale has no note and no key.
    let log = ValueChart::of(&series, &reference, Scale::Log);
    let text = value_chart_text(&log, ChartOrigin::CommandLine, UtcOffset::UTC);
    assert!(!text.contains("note:"), "{text}");
    let json = serde_json::to_value(value_chart_dto(&log, UtcOffset::UTC)).unwrap();
    assert!(json.get("log_scale").is_none(), "{json}");
    assert_eq!(reading["log"]["count"], json["signals"]["count"], "{json}");
    // A chart within what chance gives has none either.
    let text = value_chart_text(
        &xmr(&[11.0], Scale::Linear),
        ChartOrigin::CommandLine,
        UtcOffset::UTC,
    );
    assert!(!text.contains("note:"), "{text}");
}

/// Twelve units in two groups, `a` (8, 6 good) and `b` (4, 1 good),
/// costing 1 to 12.
fn grouped_input() -> Input {
    let key = crate::domain::fact::ConditionKey::new("group").unwrap();
    let mut trials = Vec::new();
    let mut judgements = Vec::new();
    for index in 0..12_i64 {
        let unit = format!("u{index:02}");
        let mut one = trial(&format!("t{index:02}"), &unit, "implement", index * 10);
        let group = if index < 8 { "a" } else { "b" };
        one.conditions.insert(key.clone(), group.to_owned());
        one.cost = crate::domain::fact::Measure::Present(
            crate::domain::fact::Amount::new((index + 1) as f64).unwrap(),
        );
        trials.push(one);
        let good = if index < 8 { index < 6 } else { index == 8 };
        judgements.push(judgement("review", &unit, good, index * 10 + 1));
    }
    Input {
        records: Records::new(trials, judgements).unwrap(),
        summary: InputSummary {
            lines_read: 24,
            ..InputSummary::default()
        },
    }
}

#[test]
fn the_compact_form_carries_every_figure_of_each_shape_on_fewer_lines() {
    use crate::app::usecase::Split;
    use crate::domain::metric::MetricId;
    let input = grouped_input();
    let definitions = Definitions::defaults_for(&input.records);
    let review = MetricId::new("review").unwrap();
    let cost = MetricId::new("cost").unwrap();
    let split = Split {
        condition: crate::domain::fact::ConditionKey::new("group").unwrap(),
        reference: "a".to_owned(),
        other: "b".to_owned(),
        cost: None,
    };
    let shapes: [(&str, &MetricId, Option<&Split>); 4] = [
        ("wilson", &review, None),
        ("summary", &cost, None),
        ("newcombe", &review, Some(&split)),
        ("by-factor", &review, None),
    ];
    for (method, metric, split) in shapes {
        let report = usecase::analyse_one(
            &input,
            &definitions,
            &Slice::whole(),
            method,
            std::collections::BTreeMap::new(),
            metric,
            split,
        )
        .unwrap();
        let full = analysis_text(&report);
        let compact = analysis_compact_text(&report);
        let finding = &report.rows[0].finding;
        let every = finding
            .figures()
            .iter()
            .chain(finding.parts().iter().flat_map(|part| &part.figures));
        for figure in every {
            let value = quantity_text(&figure.quantity, UtcOffset::UTC);
            assert!(
                full.contains(&format!("{}: {value}", figure.label)),
                "{method}: {full}"
            );
            assert!(
                compact.contains(&format!("{} {value}", figure.label)),
                "{method}: {compact}"
            );
        }
        for part in finding.parts() {
            assert!(
                compact.contains(&format!("\n    {}: ", part.heading)),
                "{method}: {compact}"
            );
        }
        assert!(compact.lines().count() < full.lines().count(), "{method}");
    }
    // The shape of a line: the example of the issue.
    let report = usecase::analyse_one(
        &input,
        &definitions,
        &Slice::whole(),
        "by-factor",
        std::collections::BTreeMap::new(),
        &review,
        None,
    )
    .unwrap();
    let compact = analysis_compact_text(&report);
    assert!(
        compact.contains("\n    group = a: good 6/8, rate 0.750, interval 95% ["),
        "{compact}"
    );
    assert!(
        compact.contains("review v1 by-factor: units 12, group: highest minus lowest +50.0pt\n"),
        "{compact}"
    );
}

#[test]
fn a_report_by_a_key_has_a_line_a_metric_and_group_and_says_it_was_split_after_the_fact() {
    let input = grouped_input();
    let definitions = Definitions::defaults_for(&input.records);
    let key = crate::domain::fact::ConditionKey::new("group").unwrap();
    let by = usecase::report_by(&input, &definitions, &Slice::whole(), &key, 1).unwrap();
    let text = report_by_text(&by);
    assert!(
        text.contains(
            "by group (groups split after the fact: a difference here says nothing about cause)\n"
        ),
        "{text}"
    );
    assert!(
        text.contains("review v1, group = a: 6/8  rate 0.750"),
        "{text}"
    );
    assert!(
        text.contains("review v1, group = b: 1/4  rate 0.250"),
        "{text}"
    );
    // a: 1 to 8, sum 36, mean 4.5; p90 at 7 x 0.9 = 6.3: 7.3.
    assert!(
        text.contains(
            "cost v1, group = a: n 8  median 4.500  max 8.000  sum 36.000  mean 4.500  p90 7.300  ("
        ),
        "{text}"
    );
    let json: Value = serde_json::from_str(&report_by_json(&by).unwrap()).unwrap();
    assert_eq!(json["command"], "report");
    assert_eq!(json["by"]["condition"], "group");
    assert_eq!(json["by"]["assignment"], "after_the_fact");
    assert_eq!(json["by"]["groups"][0]["kind"], "value");
    assert_eq!(json["rows"].as_array().unwrap().len(), 6);
    assert_eq!(json["rows"][0]["group"]["value"], "a");
    assert_eq!(json["rows"][0]["kind"], "rate");
    assert_eq!(json["rows"][2]["metric"], "cost");
    assert_eq!(json["rows"][2]["sum"], 36.0);
    // The whole: 1 to 12, sum 78; p90 at 11 x 0.9 = 9.9, between 10 and
    // 11: 10.9; the largest tenth (the 1 unit of 12) carries 12/78.
    let whole = usecase::report(&input, &definitions, &Slice::whole());
    let text = report_text(&whole);
    assert!(
        text.contains("sum 78.000  mean 6.500  p90 10.900  share of the largest tenth 0.154  ("),
        "{text}"
    );
    let json: Value = serde_json::from_str(&report_json(&whole).unwrap()).unwrap();
    assert_eq!(json["rows"][1]["sum"], 78.0);
    assert!(json["rows"][1]["largest_tenth_share"].is_number());
}

#[test]
fn the_trials_left_out_for_their_id_are_counted_apart() {
    let mut input = input();
    let definitions = Definitions::defaults_for(&input.records);
    let plain = usecase::report(&input, &definitions, &Slice::whole());
    let json: Value = serde_json::from_str(&report_json(&plain).unwrap()).unwrap();
    // Without such lines nothing changes.
    assert!(json["input"].get("repeated_trials").is_none());
    assert!(!report_text(&plain).contains("of them"));
    for (line, reason) in [(5, "the same trial again"), (6, "another trial")] {
        input.summary.unread.push(crate::app::ports::Unread {
            source: "records.jsonl".to_owned(),
            line,
            reason: reason.to_owned(),
            kind: None,
        });
    }
    input.summary.repeated_trials = 1;
    input.summary.conflicting_trials = 1;
    let report = usecase::report(&input, &definitions, &Slice::whole());
    let text = report_text(&report);
    assert!(
        text.contains(
            "input: 4 lines read, 2 unread (of them 1 the same trial again, 1 another trial under a used id)\n"
        ),
        "{text}"
    );
    let notice = unread_text(&input.summary, UnreadListing::First);
    assert!(
        notice.ends_with(
            "2 lines were not read (of them 1 the same trial again, 1 another trial under a used id)\n"
        ),
        "{notice}"
    );
    let json: Value = serde_json::from_str(&report_json(&report).unwrap()).unwrap();
    assert_eq!(json["input"]["repeated_trials"], 1);
    assert_eq!(json["input"]["conflicting_trials"], 1);
}

#[test]
fn an_agreement_is_printed_from_its_finding() {
    let input = input();
    let review = crate::domain::fact::Lens::new("review").unwrap();
    let report = usecase::agree(
        &input,
        &Slice::whole(),
        "agreement",
        std::collections::BTreeMap::new(),
        &review,
        &review,
    )
    .unwrap();
    let text = agreement_text(&report);
    assert!(
        text.contains("lenses review and review agreement: too few: 2 of the 20 needed"),
        "{text}"
    );
    assert!(text.contains("    first: review:\n"), "{text}");
    assert!(text.contains("(units 2: counted 2, "), "{text}");
    let json: Value = serde_json::from_str(&agreement_json(&report).unwrap()).unwrap();
    assert_eq!(json["command"], "agree");
    let row = &json["rows"][0];
    assert_eq!(
        row["lenses"],
        json!({"first": "review", "second": "review"})
    );
    assert_eq!(row["method"], "agreement");
    assert_eq!(row["evidence"]["state"], "too_few");
    assert_eq!(row["counts"]["counted"], 2);
}

/// [`grouped_input`] with no duration recorded, and a cost in the group
/// `a` only.
fn input_without_durations() -> Input {
    let mut input = grouped_input();
    let (mut trials, judgements) = input.records.into_parts();
    let absent = || {
        crate::domain::fact::Measure::Absent(
            crate::domain::fact::AbsentReason::new("not recorded").unwrap(),
        )
    };
    for (index, one) in trials.iter_mut().enumerate() {
        one.duration = absent();
        if index >= 8 {
            one.cost = absent();
        }
    }
    input.records = Records::new(trials, judgements).unwrap();
    input
}

#[test]
fn a_metric_with_no_counted_unit_is_left_out_of_the_text_and_named_and_the_json_keeps_it() {
    let input = input_without_durations();
    let definitions = Definitions::defaults_for(&input.records);
    let closing = "metrics left out, no unit of the slice counted: duration v1 (units 12: counted 0, no judgement 0, absent value 12) (--json gives them)\n";
    let whole = usecase::report(&input, &definitions, &Slice::whole());
    let text = report_text(&whole);
    assert!(text.contains("\nunits of the slice: 12\n"), "{text}");
    assert!(!text.contains("duration v1:"), "{text}");
    assert!(text.contains("review v1: 7/12"), "{text}");
    assert!(text.contains("cost v1: n 8  "), "{text}");
    assert!(text.ends_with(closing), "{text}");
    let json: Value = serde_json::from_str(&report_json(&whole).unwrap()).unwrap();
    let rows = json["rows"].as_array().unwrap();
    let duration = rows.iter().find(|row| row["metric"] == "duration").unwrap();
    assert_eq!(duration["counts"]["counted"], 0, "{json}");
    assert_eq!(duration["counts"]["absent_value"], 12, "{json}");
    // By a key: the cost has counted units in `a` alone, so both of its
    // rows stay, the row of `b` with n 0; duration has none in any group.
    let key = crate::domain::fact::ConditionKey::new("group").unwrap();
    let by = usecase::report_by(&input, &definitions, &Slice::whole(), &key, 1).unwrap();
    for text in [report_by_text(&by), report_by_compact_text(&by)] {
        let before = text.strip_suffix(closing).unwrap();
        assert!(!before.contains("duration v1"), "{text}");
        assert!(before.contains("cost v1"), "{text}");
    }
    assert!(
        report_by_text(&by).contains("cost v1, group = b: n 0  median -"),
        "{}",
        report_by_text(&by)
    );
    let json: Value = serde_json::from_str(&report_by_json(&by).unwrap()).unwrap();
    // Three metrics, two groups: nothing dropped.
    assert_eq!(json["rows"].as_array().unwrap().len(), 6, "{json}");
    assert_eq!(json["rows"][4]["metric"], "duration", "{json}");
    // Without such a metric there is no closing line.
    let full = grouped_input();
    let report = usecase::report(
        &full,
        &Definitions::defaults_for(&full.records),
        &Slice::whole(),
    );
    assert!(!report_text(&report).contains("left out"));
}

/// An input summary with `lines` unread lines of each reason given, the
/// reasons taking turns, line after line.
fn unread_summary(reasons: &[(&str, usize)]) -> InputSummary {
    let mut summary = InputSummary {
        lines_read: 10,
        ..InputSummary::default()
    };
    let mut line = 0;
    let most = reasons.iter().map(|(_, count)| *count).max().unwrap_or(0);
    for round in 0..most {
        for (reason, count) in reasons {
            if round < *count {
                line += 1;
                summary.unread.push(crate::app::ports::Unread {
                    source: "records.jsonl".to_owned(),
                    line,
                    reason: (*reason).to_owned(),
                    kind: None,
                });
            }
        }
    }
    summary
}

#[test]
fn the_unread_lines_of_one_kind_are_one_entry_whatever_each_names() {
    // Five lines, each another trial under a different used id, and one
    // line that is not JSON between them.
    let mut summary = InputSummary {
        lines_read: 10,
        ..InputSummary::default()
    };
    for line in 1..=6 {
        let unread = if line == 2 {
            crate::app::ports::Unread {
                source: "records.jsonl".to_owned(),
                line,
                reason: "not JSON".to_owned(),
                kind: None,
            }
        } else {
            crate::app::ports::Unread {
                source: "records.jsonl".to_owned(),
                line,
                reason: format!("another trial with the id of line {line} (t{line})"),
                kind: Some(crate::app::ports::UnreadKind {
                    name: "another trial with the id of an earlier one".to_owned(),
                    detail: format!("the id t{line} of line {line}"),
                }),
            }
        };
        summary.unread.push(unread);
    }
    assert_eq!(
        unread_text(&summary, UnreadListing::First),
        "5 lines not read: another trial with the id of an earlier one \
         (at records.jsonl:1 (the id t1 of line 1), records.jsonl:3 (the id t3 of line 3), \
         records.jsonl:4 (the id t4 of line 4) and 2 more)\n\
         1 line not read: not JSON (at records.jsonl:2)\n\
         6 lines were not read; --unread all lists every line\n"
    );
    // Every line keeps its own reason where every line is listed.
    let all = unread_text(&summary, UnreadListing::All);
    assert!(
        all.contains("records.jsonl:3: not read: another trial with the id of line 3 (t3)\n"),
        "{all}"
    );
    // The JSON holds both: the reason of the line, and the kind it is
    // counted by, which for a line without one is its reason.
    let input = Input { summary, ..input() };
    let definitions = Definitions::defaults_for(&input.records);
    let report = usecase::report(&input, &definitions, &Slice::whole());
    let json: Value = serde_json::from_str(&report_json(&report).unwrap()).unwrap();
    let unread = &json["input"]["unread"];
    assert_eq!(
        unread[0]["kind"],
        "another trial with the id of an earlier one"
    );
    assert_eq!(
        unread[0]["reason"],
        "another trial with the id of line 1 (t1)"
    );
    assert_eq!(unread[1]["kind"], "not JSON");
    assert_eq!(unread[1]["reason"], "not JSON");
}

#[test]
fn the_unread_lines_are_counted_by_reason_with_the_first_three_of_each() {
    // Lines 1, 3, 5, 6 and 7 are "not JSON", 2 and 4 "no version".
    let summary = unread_summary(&[("not JSON", 5), ("no version (\"v\")", 2)]);
    let notice = unread_text(&summary, UnreadListing::First);
    assert_eq!(
        notice,
        "5 lines not read: not JSON (at records.jsonl:1, records.jsonl:3, records.jsonl:5 and 2 more)\n\
         2 lines not read: no version (\"v\") (at records.jsonl:2, records.jsonl:4)\n\
         7 lines were not read; --unread all lists every line\n"
    );
    let all = unread_text(&summary, UnreadListing::All);
    assert_eq!(all.lines().count(), 8, "{all}");
    assert!(
        all.starts_with(
            "records.jsonl:1: not read: not JSON\nrecords.jsonl:2: not read: no version (\"v\")\n"
        ),
        "{all}"
    );
    assert!(all.ends_with("\n7 lines were not read\n"), "{all}");
    // Three of a reason are all named, and nothing says more.
    let three = unread_summary(&[("not JSON", 3)]);
    assert_eq!(
        unread_text(&three, UnreadListing::First),
        "3 lines not read: not JSON (at records.jsonl:1, records.jsonl:2, records.jsonl:3)\n\
         3 lines were not read\n"
    );
    let one = unread_summary(&[("not JSON", 1)]);
    assert_eq!(
        unread_text(&one, UnreadListing::First),
        "1 line not read: not JSON (at records.jsonl:1)\n\
         1 line was not read\n"
    );
    assert!(
        unread_text(&one, UnreadListing::All).ends_with("\n1 line was not read\n"),
        "{}",
        unread_text(&one, UnreadListing::All)
    );
    assert_eq!(
        unread_text(&InputSummary::default(), UnreadListing::First),
        ""
    );
}

#[test]
fn the_compact_form_of_a_report_by_a_key_holds_the_figures_of_the_long_form() {
    let input = grouped_input();
    let definitions = Definitions::defaults_for(&input.records);
    let key = crate::domain::fact::ConditionKey::new("group").unwrap();
    let by = usecase::report_by(&input, &definitions, &Slice::whole(), &key, 1).unwrap();
    let long = report_by_text(&by);
    let compact = report_by_compact_text(&by);
    // One row a group, under two lines of headings.
    let heading = by_heading_text(&by);
    let table: Vec<&str> = compact
        .split_once(heading.as_str())
        .unwrap()
        .1
        .lines()
        .collect();
    assert_eq!(table.len(), 2 + by.groups.len() + 1, "{compact}");
    assert!(
        table[0].contains("review v1") && table[0].contains("cost v1"),
        "{compact}"
    );
    for name in ["good/total", "rate", "95%", "n", "median", "p90", "sum"] {
        assert!(
            table[1].split_whitespace().any(|cell| cell == name),
            "{name}: {compact}"
        );
    }
    for (index, group) in by.groups.iter().enumerate() {
        let heading = group.heading(key.as_str());
        let line = table[2 + index];
        assert!(line.starts_with(&heading), "{compact}");
        let mut cells = Vec::new();
        for row in by.rows.iter().filter(|row| &row.group == group) {
            // The same figures, word for word, in the long form.
            let figures = compact_cells(&row.measurement.figure);
            let long_line = long
                .lines()
                .find(|line| line.starts_with(&format!("{}, {heading}: ", row.measurement.key)))
                .unwrap();
            match row.measurement.figure {
                Figure::Rate { .. } => assert!(
                    long_line.contains(&format!(
                        "{}  rate {}  95% {}",
                        figures[0], figures[1], figures[2]
                    )),
                    "{long_line}"
                ),
                Figure::Value(_) => assert!(
                    long_line.contains(&format!("n {}  median {}", figures[0], figures[1]))
                        && long_line.contains(&format!("sum {}", figures[3]))
                        && long_line.contains(&format!("p90 {}", figures[2])),
                    "{long_line}"
                ),
            }
            cells.extend(figures);
        }
        // The row holds them in the order of the metrics.
        let row: Vec<&str> = line[heading.len()..]
            .split("  ")
            .map(str::trim)
            .filter(|cell| !cell.is_empty())
            .collect();
        assert_eq!(row, cells, "{compact}");
    }
    // a: 6/8, rate 0.750; b: 1/4; cost of a: 8 units, sum 36.
    assert!(
        table[2].contains("6/8") && table[2].contains("0.750") && table[2].contains("36.000"),
        "{compact}"
    );
    assert!(table[3].contains("1/4"), "{compact}");
    // The counts of each metric over every group: the units of the slice.
    assert_eq!(
        *table.last().unwrap(),
        "over every group: review v1 units 12: counted 12, no judgement 0, absent value 0; \
         cost v1 units 12: counted 12, no judgement 0, absent value 0; \
         duration v1 units 12: counted 12, no judgement 0, absent value 0"
    );
    assert!(compact.lines().count() < long.lines().count(), "{compact}");
}

#[test]
fn the_methods_are_listed_with_their_shape() {
    let text = methods_text(crate::domain::analysis::METHODS);
    assert!(
        text.lines()
            .any(|line| line.starts_with("wilson ") && line.contains("a rate metric"))
    );
    assert!(text.lines().any(|line| line.starts_with("by-factor ")));
}
