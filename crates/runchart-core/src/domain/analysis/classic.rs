//! The computations runchart had before the registry, as analyses: the
//! Wilson interval with the standing against a baseline, the summary of a
//! value, the Bernoulli CUSUM, XmR, and the Newcombe difference of two rates.
//!
//! Each calls the code of [`estimate`](crate::domain::estimate),
//! [`chart`](crate::domain::chart) and [`compare`](crate::domain::compare) and
//! gives the same figures; no formula is repeated here.
//!
//! ```text
//! wilson    rate   RateEstimate ──► good, rate, interval, baseline ──► standing
//! summary   value  ValueSummary ──► count, median, max
//! cusum     rate   RateChart    ──► design, statistic ──► in control / signal
//! xmr       value  ValueChart   ──► limits ──► in control / a point to look at
//! newcombe  groups Comparison   ──► each group's rate, the difference
//! ```
//!
//! # Parameters
//!
//! | method | keys |
//! |---|---|
//! | `wilson` | none |
//! | `summary` | none |
//! | `cusum` | `p1` (required): the rate of failure to detect; `p0`: the reference rate of failure, taken from the reference period when left out; `arl0` (default 370): the average number of observations to a false signal; `reference = { first = N }`: the reference period, required when `p0` is left out (then at least 20 points), `{ first = 0 }` otherwise |
//! | `xmr` | `reference = { first = N }` (required, at least 8 points) |
//! | `newcombe` | none |
//!
//! A reference period up to a moment (`until`) is a form of the charts of the
//! definitions file only: a moment is text of a file form, and the parameters
//! of an analysis hold no file form.
//!
//! # Labels and conclusions
//!
//! - `wilson`: `good` (good out of counted), `rate`, `interval`, `baseline`;
//!   conclusion `at_or_above`, `below` or `cannot_tell`. Nothing counted: not
//!   available, "none yet".
//! - `summary`: `count`, `median`, `max`. Nothing counted: "none yet".
//! - `cusum`: `reference points`, `points looked at`, `statistic`, and with a
//!   design `p0`, `p1`, `k`, `k used`, `h`, `arl0 target`, `arl0 reached`;
//!   `signal at` with a signal. Conclusion `signal` or `in_control`; a series
//!   too short, or a reference period too short, is too few and concludes
//!   nothing.
//! - `xmr`: `reference points`, `points looked at`, and with limits `centre`,
//!   `mean range`, `lower limit`, `upper limit`, `range limit`; `look at` with
//!   a point to look at. Conclusion `look_at` or `in_control`. A point to look
//!   at is a code of its own, not `signal`: a signal on a value is weaker than
//!   one on a rate ([`chart`](crate::domain::chart)).
//! - `newcombe`: a part for each group (reference first) with `good`, `rate`,
//!   `interval`; `other minus reference` and `interval`, in points. No
//!   conclusion; groups split after the fact carry a note that the difference
//!   says nothing about cause.

use std::sync::Arc;

use super::{
    AFTER_THE_FACT, Analysis, Evidence, Finding, GroupAnalysis, GroupInput, Labelled, Method,
    ParamError, Params, Part, Quantity, RateAnalysis, RateInput, Shape, Unit, ValueAnalysis,
    ValueInput,
};
use crate::domain::chart::{
    ChartError, CusumSpec, MIN_REFERENCE_RATE, MIN_REFERENCE_VALUE, RateChart, RateRule, RateState,
    ReferencePeriod, SignalPoint, ValueChart, ValueRule, ValueState,
};
use crate::domain::compare::Comparison;
use crate::domain::estimate::{RateEstimate, Standing, ValueSummary};
use crate::domain::fact::Rate;

/// The Wilson interval of a rate and its standing against the baseline.
pub const WILSON: Method = Method::new(
    "wilson",
    "the rate with its 95% Wilson interval, and where it stands against the baseline",
    Shape::Rate,
    build_wilson,
);

/// The count, median and largest of a value.
pub const SUMMARY: Method = Method::new(
    "summary",
    "the count, the median and the largest of a value",
    Shape::Value,
    build_summary,
);

/// The Bernoulli CUSUM of the rate of failure.
pub const CUSUM: Method = Method::new(
    "cusum",
    "the Bernoulli CUSUM of the rate of failure: in control, or a signal",
    Shape::Rate,
    build_cusum,
);

/// The XmR chart of a value.
pub const XMR: Method = Method::new(
    "xmr",
    "the XmR chart of a value: in control, or a point to look at",
    Shape::Value,
    build_xmr,
);

/// The difference of two rates with its Newcombe interval.
pub const NEWCOMBE: Method = Method::new(
    "newcombe",
    "each group's rate and the difference of the two with its 95% Newcombe interval",
    Shape::Groups,
    build_newcombe,
);

/// This finding with its conclusion. The callers give a conclusion only with
/// enough evidence; were the evidence not enough, the finding is kept as it
/// is, without one.
pub(super) fn conclude(finding: Finding, code: &'static str, words: impl Into<String>) -> Finding {
    let without = finding.clone();
    finding.with_conclusion(code, words).unwrap_or(without)
}

/// The figures of a rate estimate: `good`, `rate` and `interval`.
pub(super) fn rate_figures(estimate: &RateEstimate) -> Vec<Labelled> {
    let nothing = || Quantity::Missing("nothing counted".to_owned());
    vec![
        Labelled {
            label: "good".to_owned(),
            quantity: Quantity::Fraction {
                part: estimate.good,
                whole: estimate.total,
            },
        },
        Labelled {
            label: "rate".to_owned(),
            quantity: estimate
                .rate
                .map_or_else(nothing, |rate| Quantity::scalar(rate, Unit::Proportion)),
        },
        Labelled {
            label: "interval".to_owned(),
            quantity: estimate.interval.map_or_else(nothing, |interval| {
                Quantity::interval95(interval.lower, interval.upper, Unit::Proportion)
            }),
        },
    ]
}

fn point(point: &SignalPoint) -> Quantity {
    Quantity::Point {
        number: point.number,
        unit: point.unit.clone(),
        at: point.at,
    }
}

fn count(points: usize) -> Quantity {
    Quantity::Count(points as u64)
}

/// Takes `reference = { first = N }`.
fn reference(params: &mut Params) -> Result<Option<ReferencePeriod>, ParamError> {
    let Some(mut table) = params.table("reference")? else {
        return Ok(None);
    };
    let first = table
        .whole("first", 0)?
        .ok_or_else(|| table.missing("first"))?;
    table.finish()?;
    let first = usize::try_from(first).map_err(|_| params.invalid("reference", "a count"))?;
    Ok(Some(ReferencePeriod::First(first)))
}

/// Takes a rate between 0 and 1.
fn rate(params: &mut Params, key: &str) -> Result<Option<Rate>, ParamError> {
    match params.number(key)? {
        None => Ok(None),
        Some(value) => Rate::new(value)
            .map(Some)
            .map_err(|_| params.invalid(key, "a rate between 0 and 1")),
    }
}

// ------------------------------------------------------------------ wilson

#[derive(Debug)]
struct Wilson;

fn build_wilson(_params: &mut Params) -> Result<Analysis, ParamError> {
    Ok(Analysis::Rate(Arc::new(Wilson)))
}

impl RateAnalysis for Wilson {
    fn analyse(&self, input: &RateInput<'_>) -> Finding {
        let estimate = RateEstimate::of(input.series);
        if estimate.total == 0 {
            return Finding::unavailable(WILSON.name, "none yet");
        }
        let mut finding = Finding::new(WILSON.name, Evidence::Enough);
        for figure in rate_figures(&estimate) {
            finding = finding.figure(figure.label, figure.quantity);
        }
        let finding = finding.figure(
            "baseline",
            Quantity::scalar(input.baseline.get(), Unit::Proportion),
        );
        let (code, words) = match estimate.standing(input.baseline) {
            Standing::AtOrAbove => ("at_or_above", "at or above the baseline"),
            Standing::Below => ("below", "below the baseline"),
            Standing::CannotTell => (
                "cannot_tell",
                "cannot tell: the interval holds the baseline",
            ),
        };
        conclude(finding, code, words)
    }
}

// ----------------------------------------------------------------- summary

#[derive(Debug)]
struct Summary;

fn build_summary(_params: &mut Params) -> Result<Analysis, ParamError> {
    Ok(Analysis::Value(Arc::new(Summary)))
}

impl ValueAnalysis for Summary {
    fn analyse(&self, input: &ValueInput<'_>) -> Finding {
        let summary = ValueSummary::of(input.series);
        match (summary.median, summary.max) {
            (Some(median), Some(max)) => Finding::new(SUMMARY.name, Evidence::Enough)
                .figure("count", Quantity::Count(summary.count))
                .figure("median", Quantity::scalar(median, Unit::Number))
                .figure("max", Quantity::scalar(max, Unit::Number)),
            _ => Finding::unavailable(SUMMARY.name, "none yet"),
        }
    }
}

// ------------------------------------------------------------------- cusum

#[derive(Debug)]
struct Cusum {
    reference: ReferencePeriod,
    spec: CusumSpec,
}

fn build_cusum(params: &mut Params) -> Result<Analysis, ParamError> {
    let p1 = rate(params, "p1")?.ok_or_else(|| params.missing("p1"))?;
    let p0 = rate(params, "p0")?;
    let arl0 = params.number("arl0")?;
    let reference = match (reference(params)?, p0) {
        (Some(reference), _) => reference,
        (None, Some(_)) => ReferencePeriod::First(0),
        (None, None) => return Err(params.missing("reference")),
    };
    let spec = CusumSpec::from_definition(p0, p1, arl0).map_err(|error| match error {
        ChartError::Target { .. } => params.invalid("arl0", error.to_string()),
        ChartError::RateOrder { .. } | ChartError::LimitNotFound | ChartError::WrongKind => {
            params.invalid("p0", error.to_string())
        }
    })?;
    if !reference.can_hold(spec.min_reference()) {
        return Err(params.invalid(
            "reference",
            format!(
                "a reference period of at least {MIN_REFERENCE_RATE} points when \"p0\" is not given"
            ),
        ));
    }
    Ok(Analysis::Rate(Arc::new(Cusum { reference, spec })))
}

impl RateAnalysis for Cusum {
    fn analyse(&self, input: &RateInput<'_>) -> Finding {
        match RateChart::of(input.series, &self.reference, &self.spec) {
            Ok(chart) => rate_chart_finding(&chart),
            Err(error) => Finding::unavailable(CUSUM.name, error.to_string()),
        }
    }
}

fn rate_chart_finding(chart: &RateChart) -> Finding {
    let evidence = match &chart.state {
        RateState::InControl | RateState::Signal { .. } => Evidence::Enough,
        RateState::TooShort { have, need } | RateState::ReferenceTooShort { have, need } => {
            Evidence::TooFew {
                have: *have as u64,
                need: *need as u64,
            }
        }
    };
    let mut finding = Finding::new(CUSUM.name, evidence)
        .figure("reference points", count(chart.reference_points))
        .figure("points looked at", count(chart.looked_at))
        .figure("statistic", Quantity::scalar(chart.statistic, Unit::Number));
    if let Some(design) = &chart.design {
        finding = finding
            .figure("p0", Quantity::scalar(design.p0, Unit::Proportion))
            .figure("p1", Quantity::scalar(design.p1, Unit::Proportion))
            .figure("k", Quantity::scalar(design.k, Unit::Number))
            .figure("k used", Quantity::scalar(design.k_used, Unit::Number))
            .figure("h", Quantity::scalar(design.h, Unit::Number))
            .figure(
                "arl0 target",
                Quantity::scalar(design.arl0_target, Unit::Number),
            )
            .figure(
                "arl0 reached",
                Quantity::scalar(design.arl0_reached, Unit::Number),
            );
    }
    match &chart.state {
        RateState::Signal { point: at, rule } => {
            let words = match rule {
                RateRule::AboveLimit => "a signal: the CUSUM statistic rose above its limit",
            };
            conclude(finding.figure("signal at", point(at)), "signal", words)
        }
        RateState::InControl => conclude(
            finding,
            "in_control",
            "in control: nothing calls for action",
        ),
        RateState::TooShort { .. } => finding,
        RateState::ReferenceTooShort { .. } => finding.note(
            "the reference period holds too few points, and more points will not change that: change the period in the definition",
        ),
    }
}

// --------------------------------------------------------------------- xmr

#[derive(Debug)]
struct Xmr {
    reference: ReferencePeriod,
}

fn build_xmr(params: &mut Params) -> Result<Analysis, ParamError> {
    let reference = reference(params)?.ok_or_else(|| params.missing("reference"))?;
    if !reference.can_hold(MIN_REFERENCE_VALUE) {
        return Err(params.invalid(
            "reference",
            format!("a reference period of at least {MIN_REFERENCE_VALUE} points"),
        ));
    }
    Ok(Analysis::Value(Arc::new(Xmr { reference })))
}

impl ValueAnalysis for Xmr {
    fn analyse(&self, input: &ValueInput<'_>) -> Finding {
        value_chart_finding(&ValueChart::of(input.series, &self.reference))
    }
}

fn value_chart_finding(chart: &ValueChart) -> Finding {
    let evidence = match &chart.state {
        ValueState::InControl | ValueState::LookAt { .. } => Evidence::Enough,
        ValueState::TooShort { have, need } | ValueState::ReferenceTooShort { have, need } => {
            Evidence::TooFew {
                have: *have as u64,
                need: *need as u64,
            }
        }
    };
    let mut finding = Finding::new(XMR.name, evidence)
        .figure("reference points", count(chart.reference_points))
        .figure("points looked at", count(chart.looked_at));
    if let Some(limits) = &chart.limits {
        finding = finding
            .figure("centre", Quantity::scalar(limits.centre, Unit::Number))
            .figure(
                "mean range",
                Quantity::scalar(limits.mean_range, Unit::Number),
            )
            .figure("lower limit", Quantity::scalar(limits.lower, Unit::Number))
            .figure("upper limit", Quantity::scalar(limits.upper, Unit::Number))
            .figure(
                "range limit",
                Quantity::scalar(limits.range_upper, Unit::Number),
            );
    }
    match &chart.state {
        ValueState::LookAt { point: at, rule } => {
            let words = match rule {
                ValueRule::BeyondLimits => {
                    "a point to look at, not a call to act: a value outside the limits"
                }
                ValueRule::RangeAboveLimit => {
                    "a point to look at, not a call to act: a move between two values above the limit of the range"
                }
                ValueRule::RunOnOneSide => {
                    "a point to look at, not a call to act: a run of values on one side of the centre line"
                }
            };
            conclude(finding.figure("look at", point(at)), "look_at", words)
        }
        ValueState::InControl => conclude(
            finding,
            "in_control",
            "in control: nothing calls for action",
        ),
        ValueState::TooShort { .. } => finding,
        ValueState::ReferenceTooShort { .. } => finding.note(
            "the reference period holds too few points, and more points will not change that: change the period in the definition",
        ),
    }
}

// ---------------------------------------------------------------- newcombe

#[derive(Debug)]
struct Newcombe;

fn build_newcombe(_params: &mut Params) -> Result<Analysis, ParamError> {
    Ok(Analysis::Groups(Arc::new(Newcombe)))
}

impl GroupAnalysis for Newcombe {
    fn analyse(&self, input: &GroupInput<'_>) -> Finding {
        let comparison = match Comparison::new(input.reference.rate, input.other.rate) {
            Ok(comparison) => comparison,
            Err(error) => return Finding::unavailable(NEWCOMBE.name, error.to_string()),
        };
        let difference = comparison.difference();
        let evidence = match difference {
            Some(_) => Evidence::Enough,
            None => Evidence::TooFew {
                have: comparison.reference().total.min(comparison.other().total),
                need: 1,
            },
        };
        let mut finding = Finding::new(NEWCOMBE.name, evidence)
            .part(Part {
                heading: input.reference.name.to_owned(),
                figures: rate_figures(comparison.reference()),
            })
            .part(Part {
                heading: input.other.name.to_owned(),
                figures: rate_figures(comparison.other()),
            });
        finding = match difference {
            Some(difference) => finding
                .figure(
                    "other minus reference",
                    Quantity::scalar(difference.value * 100.0, Unit::Points),
                )
                .figure(
                    "interval",
                    Quantity::interval95(
                        difference.lower * 100.0,
                        difference.upper * 100.0,
                        Unit::Points,
                    ),
                ),
            None => finding.figure(
                "other minus reference",
                Quantity::Missing("a group has nothing counted".to_owned()),
            ),
        };
        if input.assigned {
            finding
        } else {
            finding.note(AFTER_THE_FACT)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::{Group, Param, build};
    use super::*;
    use crate::domain::estimate::Baseline;
    use crate::domain::metric::tests::{cost_series, rate_series};

    fn rate_finding(name: &str, given: BTreeMap<String, Param>, verdicts: &[bool]) -> Finding {
        let Analysis::Rate(analysis) = build(name, given).unwrap() else {
            panic!("a rate analysis");
        };
        let series = rate_series(verdicts);
        analysis.analyse(&RateInput {
            series: &series,
            baseline: Baseline::default(),
        })
    }

    fn figure<'a>(finding: &'a Finding, label: &str) -> &'a Quantity {
        &finding
            .figures()
            .iter()
            .find(|figure| figure.label == label)
            .unwrap()
            .quantity
    }

    #[test]
    fn wilson_gives_the_figures_of_the_estimate_and_its_standing() {
        let mut verdicts = vec![true; 98];
        verdicts.extend([false, false]);
        let finding = rate_finding("wilson", BTreeMap::new(), &verdicts);
        assert_eq!(
            figure(&finding, "good"),
            &Quantity::Fraction {
                part: 98,
                whole: 100
            }
        );
        assert_eq!(finding.conclusion().unwrap().code, "at_or_above");
        let none = rate_finding("wilson", BTreeMap::new(), &[]);
        assert_eq!(
            none.evidence(),
            &Evidence::Unavailable("none yet".to_owned())
        );
        assert!(none.conclusion().is_none());
    }

    #[test]
    fn cusum_needs_p1_and_a_reference_without_p0() {
        assert!(matches!(
            build("cusum", BTreeMap::new()),
            Err(ParamError::Missing { ref key, .. }) if key == "p1"
        ));
        let p1 = BTreeMap::from([("p1".to_owned(), Param::Number(0.4))]);
        assert!(matches!(
            build("cusum", p1),
            Err(ParamError::Missing { ref key, .. }) if key == "reference"
        ));
        let short = BTreeMap::from([
            ("p1".to_owned(), Param::Number(0.4)),
            (
                "reference".to_owned(),
                Param::Table(BTreeMap::from([("first".to_owned(), Param::Number(5.0))])),
            ),
        ]);
        assert!(matches!(
            build("cusum", short),
            Err(ParamError::Invalid { ref key, .. }) if key == "reference"
        ));
    }

    #[test]
    fn cusum_names_the_point_of_a_signal_and_says_in_control() {
        let declared = || {
            BTreeMap::from([
                ("p0".to_owned(), Param::Number(0.2)),
                ("p1".to_owned(), Param::Number(0.4)),
            ])
        };
        let mut verdicts = vec![true; 20];
        verdicts.extend(vec![false; 20]);
        let signal = rate_finding("cusum", declared(), &verdicts);
        assert_eq!(signal.conclusion().unwrap().code, "signal");
        assert!(matches!(
            figure(&signal, "signal at"),
            Quantity::Point { .. }
        ));
        let stable: Vec<bool> = (0..60).map(|i| i % 5 != 0).collect();
        let in_control = rate_finding("cusum", declared(), &stable);
        assert_eq!(in_control.conclusion().unwrap().code, "in_control");
        let short = rate_finding("cusum", declared(), &[]);
        assert!(matches!(short.evidence(), Evidence::TooFew { .. }));
        assert!(short.conclusion().is_none());
    }

    #[test]
    fn xmr_looks_at_a_value_beyond_the_limits() {
        let reference = BTreeMap::from([(
            "reference".to_owned(),
            Param::Table(BTreeMap::from([("first".to_owned(), Param::Number(8.0))])),
        )]);
        let Analysis::Value(analysis) = build("xmr", reference).unwrap() else {
            panic!("a value analysis");
        };
        let mut values = vec![10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];
        values.extend([11.0, 30.0]);
        let series = cost_series(&values);
        let finding = analysis.analyse(&ValueInput { series: &series });
        assert_eq!(finding.conclusion().unwrap().code, "look_at");
        assert!(matches!(
            figure(&finding, "look at"),
            Quantity::Point { number: 2, .. }
        ));
    }

    #[test]
    fn newcombe_gives_the_difference_in_points_and_no_conclusion() {
        let Analysis::Groups(analysis) = build("newcombe", BTreeMap::new()).unwrap() else {
            panic!("a group analysis");
        };
        let group = |good: usize, total: usize| {
            let verdicts: Vec<bool> = (0..total).map(|index| index < good).collect();
            rate_series(&verdicts)
        };
        let (reference, other) = (group(48, 80), group(56, 70));
        let finding = analysis.analyse(&GroupInput {
            reference: Group {
                name: "control",
                rate: &reference,
                values: BTreeMap::new(),
            },
            other: Group {
                name: "treatment",
                rate: &other,
                values: BTreeMap::new(),
            },
            assigned: false,
        });
        let Quantity::Scalar { value, unit } = figure(&finding, "other minus reference") else {
            panic!("a number");
        };
        assert!((value - 20.0).abs() < 1e-9);
        assert_eq!(*unit, Unit::Points);
        assert!(finding.conclusion().is_none());
        assert_eq!(finding.notes(), [AFTER_THE_FACT.to_owned()]);
        assert_eq!(finding.parts()[0].heading, "control");
    }
}
