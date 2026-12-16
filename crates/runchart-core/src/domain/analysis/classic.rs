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
//! summary   value  ValueSummary ──► count, median, max, sum, mean, p90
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
//! | `cusum` | `side` (default `"upper"`): `"upper"` watches a rise of the rate of failure, `"lower"` a fall, `"both"` both, each side with its own statistic, signals and restart; `p1`: the rate of failure to detect above `p0`, required without `side`, and with `side` the odds of failure doubled when left out; `p1_lower`: the rate below `p0` the lower side detects, the odds halved when left out; `p0`: the reference rate of failure, taken from the reference period when left out; `arl0` (default 370): the average number of observations to a false signal, of each side; `reference = { first = N }`: the reference period, required when `p0` is left out (then at least 20 points), `{ first = 0 }` otherwise; `list` (default false): list every signal and the episodes; `episode_gap` (only with `list`, default 20): two signals are in one episode when fewer points than this lie between them |
//! | `xmr` | `reference = { first = N }` (at least 8 points; left out, the default baseline of a chart of a value: the first tenth of the series, at least 20 and at most 100 points, or half a series shorter than twice that); `scale` (default `"linear"`): `"log"` draws the chart on the natural logarithm of the values, leaves values of 0 out and counts them, and gives the limits back on the values' own scale; `list` and `episode_gap` as for `cusum` |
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
//! - `summary`: `count`, `median`, `max`, `sum`, `mean`, `p90`, and from 10
//!   units on `share of the largest tenth` (of the sum, carried by the
//!   `count / 10` largest units). Nothing counted: "none yet".
//! - `cusum` and `xmr` with `list = true` add the figure `episode gap`, a
//!   part for each signal (`signal <i>` for a rate, `point to look at <i>`
//!   for a value) with `at` and `rule`, and a part for each episode
//!   (`episode <i>`) with `first`, `last` and `signals` (a value: `points to
//!   look at`). Without `list` there are no parts, as before.
//! - `cusum`: `reference points`, `points looked at`; with a design `sides`
//!   (`upper`, `lower` or `both`); for one side `statistic` and `p0`, `p1`
//!   (on the lower side the rate below `p0`), `k`, `k used`, `h`, `arl0
//!   target`, `arl0 reached`, and for both sides a part `upper side` and a
//!   part `lower side` with those figures and the side's own `signals`,
//!   `statistic at the end` and reading against chance; once drawn,
//!   `signals` (how many over the sides, each side's statistic set back to 0
//!   after each), `latest signal` when there was one, `at the end` (`in
//!   control` or `in a signal: <rule>`), `statistic at the end` for one side
//!   (the statistic at the last point, the restarts included), and the
//!   count read against chance: `false signals expected` (a number of
//!   signals: the points looked at over the ARL reached, summed over the
//!   sides), `false signals at most` (the 99% Poisson quantile of that) and
//!   `signals against chance` (`within what chance gives` or `more than
//!   chance gives`; [`chart`](crate::domain::chart) says how);
//!   `signal at` with a signal, the first one. Conclusion `signal` or
//!   `in_control`, from the first signal of either side; a series too
//!   short, or a reference period too short, is too few and concludes
//!   nothing.
//! - `xmr`: `reference points`, `points looked at`, `scale` (`linear` or
//!   `log`), `left out at 0` on the log scale, and with limits `centre`,
//!   `mean range`, `lower limit`, `upper limit`, `range limit` (on the
//!   values' own scale; on the log scale the mean range and the limit of the
//!   range are factors between two values that follow each other, named
//!   `mean range (factor)` and `limit of the range (factor)`); once drawn,
//!   `signals`, `latest signal` and `at the end` (`in control` or `a point to
//!   look at: <rule>`, never a signal); `look at` with a point to look at,
//!   the first one. A lower limit held at 0 carries a note that says so, and
//!   so does the log scale. A chart given no `reference` carries a note of
//!   the baseline it took (`no reference was given: the baseline is the
//!   first <n> points (<how it was chosen>); give reference = { first = N }
//!   to fix it`), with what was shortened or what the series needs when it
//!   is short. Conclusion `look_at` or `in_control`. A point to
//!   look at is a code of its own, not `signal`: a signal on a value is
//!   weaker than one on a rate ([`chart`](crate::domain::chart)).
//!
//! The words of a rule are those of [`RateRule::words`] and
//! [`ValueRule::words`], as the views print them.
//! - `newcombe`: a part for each group (reference first) with `good`, `rate`,
//!   `interval`; `other minus reference` and `interval`, in points. No
//!   conclusion; groups split after the fact carry a note that the difference
//!   says nothing about cause.

use std::sync::Arc;

use super::{
    AFTER_THE_FACT, Analysis, Evidence, Finding, GroupAnalysis, GroupInput, Labelled, Method,
    ParamError, Params, Part, Quantity, RateAnalysis, RateInput, Shape, Unit, ValueAnalysis,
    ValueInput, labelled,
};
use crate::domain::chart::{
    AtEnd, ChanceReading, CusumDesign, CusumSpec, DEFAULT_BASELINE_VALUE, DEFAULT_EPISODE_GAP,
    DefaultBaseline, FalseSignals, MIN_REFERENCE_RATE, MIN_REFERENCE_VALUE, NoSideNamed, RateChart,
    RateRule, RateState, ReferencePeriod, Scale, SideChart, Sides, SignalPoint, Signals,
    ValueChart, ValueRule, ValueState, Watch, episodes,
};
use crate::domain::compare::Comparison;
use crate::domain::estimate::{MIN_FOR_TENTH, RateEstimate, Standing, ValueSummary};

/// The Wilson interval of a rate and its standing against the baseline.
pub const WILSON: Method = Method::new(
    "wilson",
    "the rate with its 95% Wilson interval, and where it stands against the baseline",
    Shape::Rate,
    build_wilson,
);

/// The count, median, largest, sum, mean and 90th percentile of a value.
pub const SUMMARY: Method = Method::new(
    "summary",
    "the count, the median, the largest, the sum, the mean and the 90th percentile of a value",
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
    "the XmR chart of a value: in control, or a point to look at (reference = { first = N } sets the baseline; without it, the first tenth of the series, at least 20 and at most 100 points, or half a shorter series)",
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

/// The figures of the signals of a chart that goes on after each: `signals`,
/// `latest signal` when there was one, and `at the end`, the end state in
/// the chart's own words (`in_signal`: `in a signal` for a rate, `a point to
/// look at` for a value) with the rule's words.
fn signal_figures<R: Copy>(
    mut finding: Finding,
    signals: &Signals<R>,
    rule_words: fn(R) -> &'static str,
    in_signal: &str,
) -> Finding {
    finding = finding.figure("signals", count(signals.count));
    if let Some(latest) = &signals.latest {
        finding = finding.figure("latest signal", point(&latest.point));
    }
    let at_end = match &signals.at_end {
        AtEnd::InControl => "in control".to_owned(),
        AtEnd::InSignal(raised) => format!("{in_signal}: {}", rule_words(raised.rule)),
    };
    finding.figure("at the end", Quantity::Text(at_end))
}

/// Takes `list` and `episode_gap`: the gap of the episodes when the signals
/// are to be listed, `None` when they are not.
fn listing(params: &mut Params) -> Result<Option<usize>, ParamError> {
    let list = params.flag_or("list", false)?;
    let gap = params.whole("episode_gap", 0)?;
    if !list {
        return match gap {
            Some(_) => Err(params.invalid("episode_gap", "a gap only with \"list = true\"")),
            None => Ok(None),
        };
    }
    let gap = gap.unwrap_or(DEFAULT_EPISODE_GAP as u64);
    usize::try_from(gap)
        .map(Some)
        .map_err(|_| params.invalid("episode_gap", "a smaller whole number"))
}

/// A part for each signal (`<one> <i>`, with `at` and `rule`), then a part
/// for each episode (`episode <i>`, with `first`, `last` and `<many>`, how
/// many), and the figure `episode gap`. `one` and `many` are the chart's own
/// words: `signal` and `signals` for a rate, `point to look at` and `points
/// to look at` for a value.
fn listed<R: Copy>(
    mut finding: Finding,
    signals: &Signals<R>,
    rule_words: fn(R) -> &'static str,
    (one, many): (&str, &str),
    gap: usize,
) -> Finding {
    finding = finding.figure("episode gap", count(gap));
    for (index, raised) in signals.list.iter().enumerate() {
        finding = finding.part(Part {
            heading: format!("{one} {}", index + 1),
            figures: vec![
                labelled("at", point(&raised.point)),
                labelled("rule", Quantity::Text(rule_words(raised.rule).to_owned())),
            ],
        });
    }
    for (index, episode) in episodes(&signals.list, gap).iter().enumerate() {
        finding = finding.part(Part {
            heading: format!("episode {}", index + 1),
            figures: vec![
                labelled("first", point(&episode.first.point)),
                labelled("last", point(&episode.last.point)),
                labelled(many, count(episode.count)),
            ],
        });
    }
    finding
}

/// The note of a chart whose reference holds too few points, worded by what
/// the reader gives to the analysis, so that it holds whether the
/// parameters come from the definitions file or from `--param`.
const REFERENCE_TOO_SHORT: &str = "the reference period holds too few points, and more points will not change that: give a longer reference (reference = { first = N })";

/// The note of a chart that was given no reference and took the default
/// baseline: the count it took and how that was chosen, that the count was
/// shortened to half a short series or that half the series is under what
/// the method needs, and what to give to fix the baseline. A baseline that
/// is the first stretch of the series moves as records are added, so the
/// reader is told that it was not chosen by them.
fn default_baseline_note(fitted: &DefaultBaseline) -> String {
    let fix = "give reference = { first = N } to fix it";
    let how = fitted.chosen_words();
    if fitted.refused() {
        format!(
            "no reference was given: the default baseline is half the series and needs at least {} points, so the series needs {}; {fix}",
            fitted.floor(),
            fitted.need()
        )
    } else if fitted.shortened() {
        format!(
            "no reference was given: the baseline is the first {} points, shortened from {} ({how}) to half the series of {} points; {fix}",
            fitted.used(),
            fitted.count(),
            fitted.series()
        )
    } else {
        format!(
            "no reference was given: the baseline is the first {} points ({how}); {fix}",
            fitted.used()
        )
    }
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
        if summary.count == 0 {
            return Finding::unavailable(SUMMARY.name, "none yet");
        }
        let mut finding = Finding::new(SUMMARY.name, Evidence::Enough);
        for figure in summary_figures(&summary) {
            finding = finding.figure(figure.label, figure.quantity);
        }
        finding
    }
}

/// The figures of the summary of a value: `count`, `median`, `max`, `sum`,
/// `mean`, `p90`, and `share of the largest tenth` from
/// [`MIN_FOR_TENTH`] units on. A figure that has no value (nothing counted,
/// or a sum of 0 for the share) is missing with the reason.
pub(super) fn summary_figures(summary: &ValueSummary) -> Vec<Labelled> {
    let number = |value: Option<f64>| {
        value.map_or_else(
            || Quantity::Missing("nothing counted".to_owned()),
            |value| Quantity::scalar(value, Unit::Amount),
        )
    };
    let mut figures = vec![
        labelled("count", Quantity::Count(summary.count)),
        labelled("median", number(summary.median)),
        labelled("max", number(summary.max)),
        labelled("sum", number(summary.sum)),
        labelled("mean", number(summary.mean)),
        labelled("p90", number(summary.p90)),
    ];
    if summary.count >= MIN_FOR_TENTH {
        figures.push(labelled(
            "share of the largest tenth",
            summary.largest_tenth_share.map_or_else(
                || Quantity::Missing("the sum is 0".to_owned()),
                |share| Quantity::scalar(share, Unit::Proportion),
            ),
        ));
    }
    figures
}

// ------------------------------------------------------------------- cusum

#[derive(Debug)]
struct Cusum {
    reference: ReferencePeriod,
    spec: CusumSpec,
    listing: Option<usize>,
}

fn build_cusum(params: &mut Params) -> Result<Analysis, ParamError> {
    // The keys are read by the chart's own inputs, as a chart of the
    // definitions file reads them.
    let spec = CusumSpec::from_params(params, NoSideNamed::NeedsP1)?;
    let reference = match (reference(params)?, spec.min_reference()) {
        (Some(reference), _) => reference,
        (None, 0) => ReferencePeriod::First(0),
        (None, _) => return Err(params.missing("reference")),
    };
    if !reference.can_hold(spec.min_reference()) {
        return Err(params.invalid(
            "reference",
            format!(
                "a reference period of at least {MIN_REFERENCE_RATE} points when \"p0\" is not given"
            ),
        ));
    }
    let listing = listing(params)?;
    Ok(Analysis::Rate(Arc::new(Cusum {
        reference,
        spec,
        listing,
    })))
}

impl RateAnalysis for Cusum {
    fn analyse(&self, input: &RateInput<'_>) -> Finding {
        match RateChart::of(input.series, &self.reference, &self.spec) {
            Ok(chart) => rate_chart_finding(&chart, self.listing),
            Err(error) => Finding::unavailable(CUSUM.name, error.to_string()),
        }
    }
}

fn rate_chart_finding(chart: &RateChart, listing: Option<usize>) -> Finding {
    let evidence = match chart.state() {
        RateState::InControl | RateState::Signal { .. } => Evidence::Enough,
        RateState::TooShort { have, need } | RateState::ReferenceTooShort { have, need } => {
            Evidence::TooFew {
                have: *have as u64,
                need: *need as u64,
            }
        }
    };
    let mut finding = Finding::new(CUSUM.name, evidence)
        .figure("reference points", count(chart.reference_points()))
        .figure("points looked at", count(chart.looked_at()));
    let one_side = match chart.sides() {
        Some(Watch::Both { upper, lower }) => {
            finding = finding.figure("sides", Quantity::Text(Sides::Both.name().to_owned()));
            for (heading, side) in [("upper side", upper), ("lower side", lower)] {
                finding = finding.part(Part {
                    heading: heading.to_owned(),
                    figures: side_figures(side),
                });
            }
            None
        }
        Some(Watch::Upper(side) | Watch::Lower(side)) => Some(side),
        None => None,
    };
    if let Some(side) = one_side {
        finding = finding
            .figure("sides", Quantity::Text(side.design.side.name().to_owned()))
            .figure("statistic", Quantity::scalar(side.statistic, Unit::Number));
        for figure in design_figures(&side.design) {
            finding = finding.figure(figure.label, figure.quantity);
        }
    } else if chart.sides().is_none() {
        finding = finding.figure("statistic", Quantity::scalar(0.0, Unit::Number));
    }
    if let Some(signals) = chart.signals() {
        finding = signal_figures(finding, signals, RateRule::words, "in a signal");
        if let Some(gap) = listing {
            finding = listed(
                finding,
                signals,
                RateRule::words,
                ("signal", "signals"),
                gap,
            );
        }
    }
    if let Some(statistic) = one_side.and_then(|side| side.end_statistic) {
        finding = finding.figure(
            "statistic at the end",
            Quantity::scalar(statistic, Unit::Number),
        );
    }
    if let Some(false_signals) = chart.false_signals() {
        for figure in chance_figures(false_signals) {
            finding = finding.figure(figure.label, figure.quantity);
        }
    }
    match chart.state() {
        RateState::Signal { point: at, rule } => conclude(
            finding.figure("signal at", point(at)),
            "signal",
            format!("a signal: {}", rule.words()),
        ),
        RateState::InControl => conclude(
            finding,
            "in_control",
            "in control: nothing calls for action",
        ),
        RateState::TooShort { .. } => finding,
        RateState::ReferenceTooShort { .. } => finding.note(REFERENCE_TOO_SHORT),
    }
}

/// The figures of the design of a side: `p0`, `p1` (on the lower side, the
/// rate below `p0`), `k`, `k used`, `h`, `arl0 target`, `arl0 reached`.
fn design_figures(design: &CusumDesign) -> Vec<Labelled> {
    vec![
        labelled("p0", Quantity::scalar(design.p0, Unit::Proportion)),
        labelled("p1", Quantity::scalar(design.p1, Unit::Proportion)),
        labelled("k", Quantity::scalar(design.k, Unit::Number)),
        labelled("k used", Quantity::scalar(design.k_used, Unit::Number)),
        labelled("h", Quantity::scalar(design.h, Unit::Number)),
        labelled(
            "arl0 target",
            Quantity::scalar(design.arl0_target, Unit::Number),
        ),
        labelled(
            "arl0 reached",
            Quantity::scalar(design.arl0_reached, Unit::Number),
        ),
    ]
}

/// The figures of the count of signals read against chance: `false signals
/// expected` (a number of signals), `false signals at most` (the 99%
/// quantile) and `signals against chance` (`within what chance gives` or
/// `more than chance gives`).
pub(crate) fn chance_figures(false_signals: &FalseSignals) -> Vec<Labelled> {
    vec![
        labelled(
            "false signals expected",
            Quantity::scalar(false_signals.expected(), Unit::Number),
        ),
        labelled(
            "false signals at most",
            Quantity::Count(false_signals.at_most()),
        ),
        labelled(
            "signals against chance",
            Quantity::Text(chance_words(false_signals.reading()).to_owned()),
        ),
    ]
}

/// A reading of the count of signals in words.
#[must_use]
pub fn chance_words(reading: ChanceReading) -> &'static str {
    match reading {
        ChanceReading::Within => "within what chance gives",
        ChanceReading::Above => "more than chance gives",
    }
}

/// The figures of one side of a chart that watches both: its statistic and
/// design, its count of signals, its statistic at the end, and its count
/// read against chance.
fn side_figures(side: &SideChart) -> Vec<Labelled> {
    let mut figures = vec![labelled(
        "statistic",
        Quantity::scalar(side.statistic, Unit::Number),
    )];
    figures.extend(design_figures(&side.design));
    if let Some(signals) = &side.signals {
        figures.push(labelled("signals", count(signals.count)));
    }
    if let Some(statistic) = side.end_statistic {
        figures.push(labelled(
            "statistic at the end",
            Quantity::scalar(statistic, Unit::Number),
        ));
    }
    if let Some(false_signals) = &side.false_signals {
        figures.extend(chance_figures(false_signals));
    }
    figures
}

// --------------------------------------------------------------------- xmr

#[derive(Debug)]
struct Xmr {
    reference: ReferencePeriod,
    scale: Scale,
    listing: Option<usize>,
}

fn build_xmr(params: &mut Params) -> Result<Analysis, ParamError> {
    // Without a reference the chart takes the default baseline of XmR, the
    // one `chart --metric` takes: the method asks the same of both doors.
    let reference = reference(params)?.unwrap_or(ReferencePeriod::Default(DEFAULT_BASELINE_VALUE));
    if !reference.can_hold(MIN_REFERENCE_VALUE) {
        return Err(params.invalid(
            "reference",
            format!("a reference period of at least {MIN_REFERENCE_VALUE} points"),
        ));
    }
    let scale = Scale::from_params(params)?;
    let listing = listing(params)?;
    Ok(Analysis::Value(Arc::new(Xmr {
        reference,
        scale,
        listing,
    })))
}

impl ValueAnalysis for Xmr {
    fn analyse(&self, input: &ValueInput<'_>) -> Finding {
        let chart = ValueChart::of(input.series, &self.reference, self.scale);
        value_chart_finding(&chart, self.listing)
    }
}

/// The note of a lower limit held at 0.
const LOWER_HELD: &str =
    "the lower limit was computed below 0 and is held at 0: a value cannot be negative";

fn value_chart_finding(chart: &ValueChart, listing: Option<usize>) -> Finding {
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
        .figure("points looked at", count(chart.looked_at))
        .figure("scale", Quantity::Text(chart.scale.name().to_owned()));
    if chart.scale == Scale::Log {
        finding = finding
            .figure("left out at 0", count(chart.left_out_at_zero))
            .note("the chart is drawn on the natural logarithm of the values; its limits are given back on the values' own scale, and values of 0 are left out");
    }
    // On the log scale the mean range and the limit of the range are factors
    // between two values that follow each other, and are named so.
    // The centre and the limits are values of the metric on either scale;
    // a range is one on the linear scale and a factor, a plain number, on
    // the log scale.
    let (mean_range, range_limit, range_unit) = match chart.scale {
        Scale::Linear => ("mean range", "range limit", Unit::Amount),
        Scale::Log => (
            "mean range (factor)",
            "limit of the range (factor)",
            Unit::Number,
        ),
    };
    if let Some(limits) = &chart.limits {
        finding = finding
            .figure("centre", Quantity::scalar(limits.centre, Unit::Amount))
            .figure(mean_range, Quantity::scalar(limits.mean_range, range_unit))
            .figure("lower limit", Quantity::scalar(limits.lower, Unit::Amount))
            .figure("upper limit", Quantity::scalar(limits.upper, Unit::Amount))
            .figure(
                range_limit,
                Quantity::scalar(limits.range_upper, range_unit),
            );
        if limits.lower_held_at_zero {
            finding = finding.note(LOWER_HELD);
        }
    }
    if let Some(fitted) = &chart.default_baseline {
        finding = finding.note(default_baseline_note(fitted));
    }
    if let Some(reading) = &chart.log_scale {
        finding = finding.note(format!(
            "{}; to chart it on the log scale, give scale = \"log\"",
            reading.words()
        ));
    }
    if let Some(signals) = &chart.signals {
        finding = signal_figures(finding, signals, ValueRule::words, "a point to look at");
        if let Some(gap) = listing {
            let words = ("point to look at", "points to look at");
            finding = listed(finding, signals, ValueRule::words, words, gap);
        }
    }
    match &chart.state {
        ValueState::LookAt { point: at, rule } => conclude(
            finding.figure("look at", point(at)),
            "look_at",
            format!("a point to look at, not a call to act: {}", rule.words()),
        ),
        ValueState::InControl => conclude(
            finding,
            "in_control",
            "in control: nothing calls for action",
        ),
        ValueState::TooShort { .. } => finding,
        ValueState::ReferenceTooShort { .. } => finding.note(REFERENCE_TOO_SHORT),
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

    use super::super::{ComparedGroup, Param, build};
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
            rounds: &BTreeMap::new(),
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
    fn cusum_watches_both_sides_and_reads_its_count_against_chance() {
        let given = BTreeMap::from([
            ("side".to_owned(), Param::Text("both".to_owned())),
            ("p0".to_owned(), Param::Number(0.2)),
            ("p1".to_owned(), Param::Number(0.4)),
            ("p1_lower".to_owned(), Param::Number(0.1)),
        ]);
        // One failure in five for 200 points, then none.
        let mut verdicts: Vec<bool> = (0..200).map(|i| i % 5 != 0).collect();
        verdicts.extend(vec![true; 200]);
        let finding = rate_finding("cusum", given, &verdicts);
        assert_eq!(finding.conclusion().unwrap().code, "signal");
        assert!(
            finding
                .conclusion()
                .unwrap()
                .words
                .contains("the rate of failure fell"),
            "{finding:?}"
        );
        assert_eq!(
            figure(&finding, "sides"),
            &Quantity::Text("both".to_owned())
        );
        let headings: Vec<&str> = finding.parts().iter().map(|p| p.heading.as_str()).collect();
        assert_eq!(headings, ["upper side", "lower side"]);
        let upper = &finding.parts()[0];
        let upper_signals = upper.figures.iter().find(|f| f.label == "signals").unwrap();
        assert_eq!(upper_signals.quantity, Quantity::Count(0));
        assert!(matches!(
            figure(&finding, "false signals expected"),
            Quantity::Scalar {
                unit: Unit::Number,
                ..
            }
        ));
        assert!(matches!(
            figure(&finding, "false signals at most"),
            Quantity::Count(_)
        ));
        // A side's rate is refused on a side not watched, and a side's name
        // is one of three.
        let lower_p1 = BTreeMap::from([
            ("side".to_owned(), Param::Text("lower".to_owned())),
            ("p0".to_owned(), Param::Number(0.2)),
            ("p1".to_owned(), Param::Number(0.4)),
        ]);
        assert!(matches!(
            build("cusum", lower_p1),
            Err(ParamError::Invalid { ref key, .. }) if key == "p1"
        ));
        let left = BTreeMap::from([
            ("side".to_owned(), Param::Text("left".to_owned())),
            ("p0".to_owned(), Param::Number(0.2)),
        ]);
        assert!(matches!(
            build("cusum", left),
            Err(ParamError::Invalid { ref key, .. }) if key == "side"
        ));
    }

    #[test]
    fn a_cusum_in_control_reads_its_count_as_within_chance() {
        let given = BTreeMap::from([
            ("p0".to_owned(), Param::Number(0.2)),
            ("p1".to_owned(), Param::Number(0.4)),
        ]);
        let stable: Vec<bool> = (0..1000).map(|i| i % 5 != 0).collect();
        let finding = rate_finding("cusum", given, &stable);
        assert_eq!(finding.conclusion().unwrap().code, "in_control");
        assert_eq!(figure(&finding, "signals"), &Quantity::Count(0));
        assert_eq!(
            figure(&finding, "signals against chance"),
            &Quantity::Text("within what chance gives".to_owned())
        );
        // 1000 points over the ARL reached.
        let arl = match figure(&finding, "arl0 reached") {
            Quantity::Scalar { value, .. } => *value,
            other => panic!("{other:?}"),
        };
        let expected = match figure(&finding, "false signals expected") {
            Quantity::Scalar { value, .. } => *value,
            other => panic!("{other:?}"),
        };
        assert!((expected - 1000.0 / arl).abs() < 1e-9);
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
        let finding = analysis.analyse(&ValueInput {
            series: &series,
            conditions: &BTreeMap::new(),
        });
        assert_eq!(finding.conclusion().unwrap().code, "look_at");
        assert!(matches!(
            figure(&finding, "look at"),
            Quantity::Point { number: 2, .. }
        ));
        assert_eq!(figure(&finding, "signals"), &Quantity::Count(1));
        assert!(matches!(
            figure(&finding, "latest signal"),
            Quantity::Point { number: 2, .. }
        ));
        assert_eq!(
            figure(&finding, "at the end"),
            &Quantity::Text("a point to look at: a value outside the limits".to_owned())
        );
        assert_eq!(
            finding.conclusion().unwrap().words,
            "a point to look at, not a call to act: a value outside the limits"
        );
        assert!(
            finding
                .figures()
                .iter()
                .all(|figure| figure.label != "statistic at the end")
        );
        assert_eq!(
            figure(&finding, "scale"),
            &Quantity::Text("linear".to_owned())
        );
    }

    fn xmr_of(scale: Option<&str>, values: &[f64]) -> Finding {
        let mut given = BTreeMap::from([(
            "reference".to_owned(),
            Param::Table(BTreeMap::from([("first".to_owned(), Param::Number(8.0))])),
        )]);
        if let Some(scale) = scale {
            given.insert("scale".to_owned(), Param::Text(scale.to_owned()));
        }
        let Analysis::Value(analysis) = build("xmr", given).unwrap() else {
            panic!("a value analysis");
        };
        let series = cost_series(values);
        analysis.analyse(&ValueInput {
            series: &series,
            conditions: &BTreeMap::new(),
        })
    }

    #[test]
    fn xmr_on_a_long_tailed_value_names_the_log_scale_in_a_note() {
        // 600 values of a log-normal distribution, the first 100 the
        // reference: more points to look at than chance gives on the
        // linear scale, and no more than that on the log scale.
        let mut generator = crate::domain::analysis::random::Generator::new(7);
        let values: Vec<f64> = (0..600).map(|_| generator.normal().exp()).collect();
        let series = cost_series(&values);
        let finding_on = |scale: Option<&str>| {
            let mut given = BTreeMap::from([(
                "reference".to_owned(),
                Param::Table(BTreeMap::from([("first".to_owned(), Param::Number(100.0))])),
            )]);
            if let Some(scale) = scale {
                given.insert("scale".to_owned(), Param::Text(scale.to_owned()));
            }
            let Analysis::Value(analysis) = build("xmr", given).unwrap() else {
                panic!("a value analysis");
            };
            analysis.analyse(&ValueInput {
                series: &series,
                conditions: &BTreeMap::new(),
            })
        };
        let pointer = "to chart it on the log scale, give scale = \"log\"";
        let linear = finding_on(None);
        let notes: Vec<&String> = linear
            .notes()
            .iter()
            .filter(|note| note.ends_with(pointer))
            .collect();
        assert_eq!(notes.len(), 1, "{:?}", linear.notes());
        assert!(
            notes[0].contains("of the 500 points looked at are points to look at"),
            "{}",
            notes[0]
        );
        // The figures of the chart are as they are without the note.
        assert!(matches!(figure(&linear, "signals"), Quantity::Count(count) if *count > 15));
        // On the log scale there is nothing to point at.
        let log = finding_on(Some("log"));
        assert!(
            !log.notes().iter().any(|note| note.ends_with(pointer)),
            "{:?}",
            log.notes()
        );
    }

    #[test]
    fn xmr_without_a_reference_takes_the_default_baseline_and_says_so() {
        let on = |given: BTreeMap<String, Param>, values: &[f64]| {
            let Analysis::Value(analysis) = build("xmr", given).unwrap() else {
                panic!("a value analysis");
            };
            let series = cost_series(values);
            analysis.analyse(&ValueInput {
                series: &series,
                conditions: &BTreeMap::new(),
            })
        };
        let first = |count: f64| {
            BTreeMap::from([(
                "reference".to_owned(),
                Param::Table(BTreeMap::from([("first".to_owned(), Param::Number(count))])),
            )])
        };
        let values = |count: usize| -> Vec<f64> {
            (0..count)
                .map(|index| if index % 2 == 0 { 10.0 } else { 12.0 })
                .collect()
        };
        let fix = "give reference = { first = N } to fix it";
        let about_the_default = |finding: &Finding| -> Vec<String> {
            finding
                .notes()
                .iter()
                .filter(|note| note.starts_with("no reference was given"))
                .cloned()
                .collect()
        };

        // 300 points: a tenth is 30, between 20 and 100. The figures are
        // those of the chart with that reference declared, and one note
        // says where the baseline came from.
        let default = on(BTreeMap::new(), &values(300));
        let declared = on(first(30.0), &values(300));
        assert_eq!(default.evidence(), &Evidence::Enough);
        assert_eq!(figure(&default, "reference points"), &Quantity::Count(30));
        assert_eq!(default.figures(), declared.figures());
        assert_eq!(default.conclusion(), declared.conclusion());
        assert_eq!(
            about_the_default(&default),
            [format!(
                "no reference was given: the baseline is the first 30 points (a tenth of the series); {fix}"
            )]
        );
        // A reference that was given is not spoken of.
        assert!(about_the_default(&declared).is_empty());

        // 30 points: a tenth is under the least count of 20, and half the
        // series is 15.
        let short = on(BTreeMap::new(), &values(30));
        assert_eq!(figure(&short, "reference points"), &Quantity::Count(15));
        assert_eq!(
            about_the_default(&short),
            [format!(
                "no reference was given: the baseline is the first 15 points, shortened from 20 (a tenth of the series, at least 20) to half the series of 30 points; {fix}"
            )]
        );

        // 10 points: half the series is under the 8 points XmR needs.
        let too_short = on(BTreeMap::new(), &values(10));
        assert_eq!(
            too_short.evidence(),
            &Evidence::TooFew { have: 10, need: 16 }
        );
        assert_eq!(
            about_the_default(&too_short),
            [format!(
                "no reference was given: the default baseline is half the series and needs at least 8 points, so the series needs 16; {fix}"
            )]
        );

        // The list of the methods names the key and what stands in for it.
        assert!(
            XMR.summary.contains(
                "reference = { first = N } sets the baseline; without it, the first tenth of the series, at least 20 and at most 100 points, or half a shorter series"
            ),
            "{}",
            XMR.summary
        );
    }

    #[test]
    fn a_reference_too_short_names_the_parameter_the_reader_gives() {
        // On the log scale the 0 among the first 8 is left out: 7 reference
        // values, under the 8 XmR needs.
        let values = [0.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0, 1.5];
        let finding = xmr_of(Some("log"), &values);
        assert!(
            finding
                .notes()
                .iter()
                .any(|note| note == REFERENCE_TOO_SHORT),
            "{:?}",
            finding.notes()
        );
        assert!(REFERENCE_TOO_SHORT.contains("reference = { first = N }"));
        assert!(
            finding
                .notes()
                .iter()
                .all(|note| !note.contains("in the definition"))
        );
    }

    #[test]
    fn xmr_holds_a_lower_limit_below_0_at_0_and_says_so() {
        let values = [1.0, 10.0, 1.0, 10.0, 1.0, 10.0, 1.0, 10.0, 5.0];
        let finding = xmr_of(None, &values);
        assert_eq!(
            figure(&finding, "lower limit"),
            &Quantity::scalar(0.0, Unit::Amount)
        );
        assert!(finding.notes().iter().any(|note| note == LOWER_HELD));
    }

    #[test]
    fn xmr_on_the_log_scale_counts_the_values_left_out_at_0() {
        let values = [1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 1.0, 2.0, 0.0, 1.5];
        let finding = xmr_of(Some("log"), &values);
        assert_eq!(figure(&finding, "scale"), &Quantity::Text("log".to_owned()));
        assert_eq!(figure(&finding, "left out at 0"), &Quantity::Count(1));
        let Quantity::Scalar { value: centre, .. } = figure(&finding, "centre") else {
            panic!("a number");
        };
        // The geometric mean of 1 and 2.
        assert!((centre - 2.0_f64.sqrt()).abs() < 1e-9);
        // The ranges are factors on the log scale, and named so; every
        // moving range of the logarithms is ln 2, so the mean range is 2.
        let Quantity::Scalar { value: factor, .. } = figure(&finding, "mean range (factor)") else {
            panic!("a number");
        };
        assert!((factor - 2.0).abs() < 1e-9);
        assert!(matches!(
            figure(&finding, "limit of the range (factor)"),
            Quantity::Scalar { .. }
        ));
        assert!(
            finding
                .figures()
                .iter()
                .all(|figure| figure.label != "range limit")
        );
        assert!(matches!(
            build(
                "xmr",
                BTreeMap::from([
                    (
                        "reference".to_owned(),
                        Param::Table(BTreeMap::from([("first".to_owned(), Param::Number(8.0))])),
                    ),
                    ("scale".to_owned(), Param::Text("square".to_owned())),
                ])
            ),
            Err(ParamError::Invalid { ref key, .. }) if key == "scale"
        ));
    }

    #[test]
    fn cusum_counts_the_signals_after_the_first() {
        let declared = BTreeMap::from([
            ("p0".to_owned(), Param::Number(0.2)),
            ("p1".to_owned(), Param::Number(0.4)),
        ]);
        let mut verdicts = vec![true; 20];
        verdicts.extend(vec![false; 40]);
        verdicts.extend(vec![true; 40]);
        let finding = rate_finding("cusum", declared, &verdicts);
        let Quantity::Count(signals) = figure(&finding, "signals") else {
            panic!("a count");
        };
        assert!(*signals >= 2);
        assert!(matches!(
            figure(&finding, "latest signal"),
            Quantity::Point { .. }
        ));
        assert_eq!(
            figure(&finding, "at the end"),
            &Quantity::Text("in control".to_owned())
        );
        // The forty successes at the end bring the statistic back to 0.
        assert_eq!(
            figure(&finding, "statistic at the end"),
            &Quantity::scalar(0.0, Unit::Number)
        );
        assert_eq!(finding.conclusion().unwrap().code, "signal");
        assert_eq!(
            finding.conclusion().unwrap().words,
            "a signal: the CUSUM statistic rose above its limit"
        );
    }

    #[test]
    fn summary_gives_the_sum_the_mean_the_p90_and_the_share_of_the_largest_tenth() {
        let Analysis::Value(analysis) = build("summary", BTreeMap::new()).unwrap() else {
            panic!("a value analysis");
        };
        let values: Vec<f64> = (1..=10).map(f64::from).collect();
        let series = cost_series(&values);
        let finding = analysis.analyse(&ValueInput {
            series: &series,
            conditions: &BTreeMap::new(),
        });
        let labels: Vec<&str> = finding.figures().iter().map(|f| f.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "count",
                "median",
                "max",
                "sum",
                "mean",
                "p90",
                "share of the largest tenth"
            ]
        );
        assert_eq!(
            figure(&finding, "sum"),
            &Quantity::scalar(55.0, Unit::Amount)
        );
        let short = cost_series(&values[..3]);
        let finding = analysis.analyse(&ValueInput {
            series: &short,
            conditions: &BTreeMap::new(),
        });
        assert!(
            finding
                .figures()
                .iter()
                .all(|figure| figure.label != "share of the largest tenth")
        );
    }

    #[test]
    fn cusum_and_xmr_list_their_signals_and_episodes_when_asked() {
        let mut given = BTreeMap::from([
            ("p0".to_owned(), Param::Number(0.2)),
            ("p1".to_owned(), Param::Number(0.4)),
        ]);
        let mut verdicts = vec![true; 20];
        verdicts.extend(vec![false; 40]);
        verdicts.extend(vec![true; 40]);
        let plain = rate_finding("cusum", given.clone(), &verdicts);
        assert!(plain.parts().is_empty());
        given.insert("list".to_owned(), Param::Flag(true));
        let listed = rate_finding("cusum", given.clone(), &verdicts);
        let Quantity::Count(signals) = figure(&listed, "signals") else {
            panic!("a count");
        };
        let signal_parts = listed
            .parts()
            .iter()
            .filter(|part| part.heading.starts_with("signal "))
            .count();
        assert_eq!(signal_parts as u64, *signals);
        // The signals of the forty failures lie close together: one episode
        // at the default gap of 20, holding them all.
        let episodes: Vec<&Part> = listed
            .parts()
            .iter()
            .filter(|part| part.heading.starts_with("episode "))
            .collect();
        assert_eq!(episodes.len(), 1);
        assert_eq!(
            episodes[0].figures[2],
            labelled("signals", Quantity::Count(*signals))
        );
        assert_eq!(figure(&listed, "episode gap"), &Quantity::Count(20));
        // A gap without the list is refused.
        given.remove("list");
        given.insert("episode_gap".to_owned(), Param::Number(5.0));
        assert!(matches!(
            build("cusum", given),
            Err(ParamError::Invalid { ref key, .. }) if key == "episode_gap"
        ));
        // A value chart names its parts a point to look at, never a signal.
        let mut xmr = BTreeMap::from([
            (
                "reference".to_owned(),
                Param::Table(BTreeMap::from([("first".to_owned(), Param::Number(8.0))])),
            ),
            ("list".to_owned(), Param::Flag(true)),
        ]);
        xmr.insert("episode_gap".to_owned(), Param::Number(1.0));
        let Analysis::Value(analysis) = build("xmr", xmr).unwrap() else {
            panic!("a value analysis");
        };
        let mut values = vec![10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];
        values.extend([30.0, 11.0, 30.0, 11.0, 11.0]);
        let series = cost_series(&values);
        let finding = analysis.analyse(&ValueInput {
            series: &series,
            conditions: &BTreeMap::new(),
        });
        let headings: Vec<&str> = finding.parts().iter().map(|p| p.heading.as_str()).collect();
        // Points 1 and 3, one point between: two episodes at a gap of 1.
        assert_eq!(
            headings,
            [
                "point to look at 1",
                "point to look at 2",
                "episode 1",
                "episode 2"
            ]
        );
        assert!(
            finding
                .parts()
                .iter()
                .flat_map(|part| &part.figures)
                .all(|figure| !figure.label.contains("signal"))
        );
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
            reference: ComparedGroup {
                name: "control",
                rate: &reference,
                values: BTreeMap::new(),
                latest: BTreeMap::new(),
            },
            other: ComparedGroup {
                name: "treatment",
                rate: &other,
                values: BTreeMap::new(),
                latest: BTreeMap::new(),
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
