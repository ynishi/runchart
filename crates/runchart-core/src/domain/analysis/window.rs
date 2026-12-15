//! Windows: the latest N units against the N before them, and a rule on the
//! latest N.
//!
//! A chart says whether a process is in control; a window answers the plainer
//! questions first: is the rate of the latest 10 below the baseline, did it
//! move against the 10 before, is the median of the latest 10 over a limit.
//!
//! ```text
//! series, in its order (the moment of the point, then the unit):
//!   ... │ the N before │ the latest N │
//!             │               │
//!             └──── compare ──┤        rate: difference in points
//!                             │        value: ratio of the medians
//!                             └─ rule  rate: below the baseline, or none bad
//!                                      value: median above the limit
//! ```
//!
//! The two methods that compare take a moment in place of the count, for a
//! before/after question, which has a date and not a count:
//!
//! ```text
//! split = 2026-12-01
//!   ... every unit before the moment │ every unit from the moment on ...
//!                  │                                │
//!                  └──────────── compare ───────────┘
//! ```
//!
//! Invariants:
//!
//! - the windows are taken in the order of the series;
//! - a split is on the moment of the point, the moment the series is ordered
//!   by ([`Point::at`]): a point before the moment is on the side before,
//!   a point at it or after is on the side from it on, as `--until` and
//!   `--since` read a moment. So a split gives the figures of the count
//!   that puts the same points in each window. The moment of a point of a
//!   rate is that of the standing judgement, not of the trial: a unit tried
//!   before the moment and judged after it is on the side from it on, while
//!   `--until` at the same moment, which selects by the time of the trial,
//!   keeps it;
//! - a method takes `n` or `split`, never both;
//! - fewer points than the windows need is too few, and gives no conclusion;
//!   a split with no point on one side is too few, counted as the points of
//!   the smaller side (0) of the 1 needed;
//! - the median of an even count is the mean of the two in the middle
//!   ([`median`]).
//!
//! # Parameters
//!
//! | method | keys |
//! |---|---|
//! | `window-compare` | `n` (default 10): the size of a window; or `split`: a moment |
//! | `window-rule` | `n` (default 10); `rule`: `"baseline"` (default) or `"none-bad"` |
//! | `value-window-compare` | `n` (default 10); or `split`: a moment |
//! | `value-window-rule` | `n` (default 10); `limit` (required): the line for the median |
//!
//! `split` is a date (`2026-12-01`: the start of that day at the offset the
//! records are read at, `--utc-offset`) or a moment with an offset
//! (`2026-12-01T09:00:00+09:00`), written without quotes
//! ([`Moment`]).
//!
//! # Labels and conclusions
//!
//! - `window-compare`: a part `latest N` and a part `N before`, each with
//!   `good`, `rate`, `interval`; `latest minus before` in points once both
//!   windows are full. No conclusion. With `split` the parts are
//!   `from MOMENT` and `before MOMENT` (the moment at the offset of the slice), the two sides
//!   need not be as large as each other, and `latest minus before` is the
//!   side from the moment on minus the side before it, once neither side is
//!   empty.
//! - `window-rule`, rule `baseline`: `good`, `rate`, `interval`, `baseline`;
//!   `beyond` when the rate of the latest N is below the baseline, `within`
//!   otherwise. Rule `none-bad`: `bad` (bad out of N); `none_bad` or
//!   `some_bad`.
//!
//!   Rule `baseline` compares the point rate of the window with the
//!   baseline, not its interval: a window whose rate is below the baseline
//!   is `beyond` even when its interval holds the baseline. So it can differ
//!   from `wilson`, which says `cannot_tell` while the interval holds the
//!   baseline.
//! - `value-window-compare`: a part `latest N` and a part `N before`, each
//!   with `count` and `median`; `latest over before`, the ratio of the
//!   medians, once both windows are full. No conclusion. With `split`, as
//!   for `window-compare`.
//! - `value-window-rule`: `median`, `limit`; `beyond` when the median of the
//!   latest N is above the limit, `within` otherwise. When the median and the
//!   limit differ and would print alike at the decimals a view gives a
//!   value of a metric ([`Unit::decimals_of`]), a note gives both with the fewest decimals that tell them apart,
//!   so the conclusion is never read against two numbers that look equal.
//!
//! With too few points every window method gives `units` (the points there
//! are) and no conclusion; a split with an empty side says in a note which
//! side holds no unit.

use std::sync::Arc;

use super::classic::{conclude, rate_figures};
use super::{
    Analysis, Evidence, Finding, Method, Moment, ParamError, Params, Part, Quantity, RateAnalysis,
    RateInput, Shape, Unit, ValueAnalysis, ValueInput,
};
use crate::domain::estimate::{RateEstimate, median};
use crate::domain::fact::{Amount, Verdict};
use crate::domain::metric::Point;
use crate::domain::period::UtcOffset;

/// The size of a window when `n` is not given.
pub const DEFAULT_N: u64 = 10;

/// The rate of the latest N against the rate of the N before.
pub const WINDOW_COMPARE: Method = Method::new(
    "window-compare",
    "the rate of the latest N units against the N before them, or of the units from a moment on against those before it, in points",
    Shape::Rate,
    build_window_compare,
);

/// A rule on the latest N verdicts.
pub const WINDOW_RULE: Method = Method::new(
    "window-rule",
    "whether the rate of the latest N is below the baseline, or whether none of them is bad",
    Shape::Rate,
    build_window_rule,
);

/// The median of the latest N values against the median of the N before.
pub const VALUE_WINDOW_COMPARE: Method = Method::new(
    "value-window-compare",
    "the median of the latest N values against the N before them, or of the values from a moment on against those before it, as a ratio",
    Shape::Value,
    build_value_window_compare,
);

/// The median of the latest N values against a limit.
pub const VALUE_WINDOW_RULE: Method = Method::new(
    "value-window-rule",
    "whether the median of the latest N values is above a limit",
    Shape::Value,
    build_value_window_rule,
);

/// Takes `n`, a whole number of at least 1.
fn window(params: &mut Params) -> Result<usize, ParamError> {
    let n = params.whole_or("n", 1, DEFAULT_N)?;
    usize::try_from(n).map_err(|_| params.invalid("n", "a smaller whole number"))
}

/// The latest `n` points and the `n` before them; either is shorter when the
/// series is.
fn windows<T>(points: &[T], n: usize) -> (&[T], &[T]) {
    let (rest, latest) = points.split_at(points.len().saturating_sub(n));
    let (_, before) = rest.split_at(rest.len().saturating_sub(n));
    (latest, before)
}

/// Where the two sides of a comparison part: at a count from the end, or at
/// a moment.
#[derive(Debug, Clone, Copy)]
enum Cut {
    /// The latest `n` against the `n` before.
    Latest(usize),
    /// The points from the moment on against the points before it.
    At(Moment),
}

/// Takes `split`, or `n` when there is none; both together are refused.
fn cut(params: &mut Params) -> Result<Cut, ParamError> {
    match params.moment("split")? {
        Some(_) if params.has("n") => {
            Err(params.invalid("split", "a moment with no \"n\" beside it"))
        }
        Some(moment) => Ok(Cut::At(moment)),
        None => window(params).map(Cut::Latest),
    }
}

/// The two sides of a comparison, with their headings.
struct Sides<'a, T> {
    latest: &'a [Point<T>],
    before: &'a [Point<T>],
    latest_heading: String,
    before_heading: String,
    /// What there is and what is needed, when the sides are too few to
    /// compare.
    short: Option<(usize, usize)>,
    /// Which side is empty, for a split that leaves one so.
    note: Option<String>,
}

impl Cut {
    /// The two sides of the points, which are in order of their moment.
    fn sides<T>(self, points: &[Point<T>], offset: UtcOffset) -> Sides<'_, T> {
        match self {
            Self::Latest(n) => {
                let (latest, before) = windows(points, n);
                let need = n.saturating_mul(2);
                Sides {
                    latest,
                    before,
                    latest_heading: format!("latest {n}"),
                    before_heading: format!("{n} before"),
                    short: (points.len() < need).then_some((points.len(), need)),
                    note: None,
                }
            }
            Self::At(moment) => {
                let at = moment.at(offset);
                let (before, latest) = points.split_at(points.partition_point(|p| p.at < at));
                // The moment as the one who gave it at this offset wrote it.
                let at = at.at_offset(offset);
                let note = match (before.is_empty(), latest.is_empty()) {
                    (true, false) => Some(format!("no unit before {at}")),
                    (false, true) => Some(format!("no unit from {at} on")),
                    (true, true) | (false, false) => None,
                };
                Sides {
                    latest,
                    before,
                    latest_heading: format!("from {at}"),
                    before_heading: format!("before {at}"),
                    short: (before.is_empty() || latest.is_empty())
                        .then_some((before.len().min(latest.len()), 1)),
                    note,
                }
            }
        }
    }
}

impl<T> Sides<'_, T> {
    /// The finding the sides start: with enough evidence, or too few with
    /// the points there are and the note of an empty side.
    fn finding(&self, method: &'static str) -> Finding {
        let units = self.latest.len() + self.before.len();
        let finding = match self.short {
            Some((have, need)) => Finding::new(
                method,
                Evidence::TooFew {
                    have: have as u64,
                    need: need as u64,
                },
            )
            .figure("units", Quantity::Count(units as u64)),
            None => Finding::new(method, Evidence::Enough),
        };
        match &self.note {
            Some(note) => finding.note(note.clone()),
            None => finding,
        }
    }
}

fn estimate(points: &[Point<Verdict>]) -> RateEstimate {
    let good = points
        .iter()
        .filter(|point| point.value == Verdict::Good)
        .count();
    RateEstimate::new(good as u64, points.len() as u64)
}

fn values(points: &[Point<Amount>]) -> Vec<f64> {
    points.iter().map(|point| point.value.get()).collect()
}

/// A finding with too few points: the points there are, and no conclusion.
fn too_few(method: &'static str, have: usize, need: usize) -> Finding {
    Finding::new(
        method,
        Evidence::TooFew {
            have: have as u64,
            need: need as u64,
        },
    )
    .figure("units", Quantity::Count(have as u64))
}

fn rate_part(heading: String, points: &[Point<Verdict>]) -> Part {
    Part {
        heading,
        figures: rate_figures(&estimate(points)),
    }
}

// ------------------------------------------------------------ window-compare

#[derive(Debug)]
struct WindowCompare {
    cut: Cut,
}

fn build_window_compare(params: &mut Params) -> Result<Analysis, ParamError> {
    Ok(Analysis::Rate(Arc::new(WindowCompare {
        cut: cut(params)?,
    })))
}

impl RateAnalysis for WindowCompare {
    fn analyse(&self, input: &RateInput<'_>) -> Finding {
        let sides = self
            .cut
            .sides(input.series.points(), input.series.slice().offset());
        let finding = sides
            .finding(WINDOW_COMPARE.name)
            .part(rate_part(sides.latest_heading.clone(), sides.latest))
            .part(rate_part(sides.before_heading.clone(), sides.before));
        match (
            estimate(sides.latest).rate,
            estimate(sides.before).rate,
            sides.short.is_some(),
        ) {
            (Some(now), Some(then), false) => finding.figure(
                "latest minus before",
                Quantity::scalar((now - then) * 100.0, Unit::Points),
            ),
            _ => finding,
        }
    }
}

// --------------------------------------------------------------- window-rule

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    Baseline,
    NoneBad,
}

#[derive(Debug)]
struct WindowRule {
    n: usize,
    rule: Rule,
}

fn build_window_rule(params: &mut Params) -> Result<Analysis, ParamError> {
    let n = window(params)?;
    let rule = match params.text("rule")?.as_deref() {
        None | Some("baseline") => Rule::Baseline,
        Some("none-bad") => Rule::NoneBad,
        Some(_) => return Err(params.invalid("rule", "\"baseline\" or \"none-bad\"")),
    };
    Ok(Analysis::Rate(Arc::new(WindowRule { n, rule })))
}

impl RateAnalysis for WindowRule {
    fn analyse(&self, input: &RateInput<'_>) -> Finding {
        let points = input.series.points();
        if points.len() < self.n {
            return too_few(WINDOW_RULE.name, points.len(), self.n);
        }
        let (latest, _) = windows(points, self.n);
        let estimate = estimate(latest);
        let finding = Finding::new(WINDOW_RULE.name, Evidence::Enough);
        match self.rule {
            Rule::Baseline => {
                let mut finding = finding;
                for figure in rate_figures(&estimate) {
                    finding = finding.figure(figure.label, figure.quantity);
                }
                let baseline = input.baseline.get();
                let finding =
                    finding.figure("baseline", Quantity::scalar(baseline, Unit::Proportion));
                match estimate.rate {
                    Some(rate) if rate < baseline => conclude(
                        finding,
                        "beyond",
                        format!("the rate of the latest {} is below the baseline", self.n),
                    ),
                    _ => conclude(
                        finding,
                        "within",
                        format!(
                            "the rate of the latest {} is at or above the baseline",
                            self.n
                        ),
                    ),
                }
            }
            Rule::NoneBad => {
                let bad = estimate.total - estimate.good;
                let finding = finding.figure(
                    "bad",
                    Quantity::Fraction {
                        part: bad,
                        whole: estimate.total,
                    },
                );
                if bad == 0 {
                    conclude(
                        finding,
                        "none_bad",
                        format!("none of the latest {} is bad", self.n),
                    )
                } else {
                    conclude(
                        finding,
                        "some_bad",
                        format!("{bad} of the latest {} are bad", self.n),
                    )
                }
            }
        }
    }
}

// ------------------------------------------------------ value-window-compare

#[derive(Debug)]
struct ValueWindowCompare {
    cut: Cut,
}

fn build_value_window_compare(params: &mut Params) -> Result<Analysis, ParamError> {
    Ok(Analysis::Value(Arc::new(ValueWindowCompare {
        cut: cut(params)?,
    })))
}

fn value_part(heading: String, values: &[f64]) -> Part {
    let mut figures = vec![super::Labelled {
        label: "count".to_owned(),
        quantity: Quantity::Count(values.len() as u64),
    }];
    figures.push(super::Labelled {
        label: "median".to_owned(),
        quantity: median(values).map_or_else(
            || Quantity::Missing("nothing counted".to_owned()),
            |median| Quantity::scalar(median, Unit::Amount),
        ),
    });
    Part { heading, figures }
}

impl ValueAnalysis for ValueWindowCompare {
    fn analyse(&self, input: &ValueInput<'_>) -> Finding {
        let sides = self
            .cut
            .sides(input.series.points(), input.series.slice().offset());
        let (latest, before) = (values(sides.latest), values(sides.before));
        let finding = sides
            .finding(VALUE_WINDOW_COMPARE.name)
            .part(value_part(sides.latest_heading.clone(), &latest))
            .part(value_part(sides.before_heading.clone(), &before));
        if sides.short.is_some() {
            return finding;
        }
        match (median(&latest), median(&before)) {
            (Some(now), Some(then)) if then > 0.0 => finding.figure(
                "latest over before",
                Quantity::scalar(now / then, Unit::Ratio),
            ),
            _ => finding.figure(
                "latest over before",
                Quantity::Missing("the median before is 0".to_owned()),
            ),
        }
    }
}

// --------------------------------------------------------- value-window-rule

/// The most decimals the note of [`told_apart`] gives a number with.
const MAX_DECIMALS: usize = 17;

/// The note that tells the median from the limit, when the two would print
/// alike as a view prints an amount ([`Unit::decimals_of`]: three decimals,
/// more for a small value) and are not equal: both with the fewest decimals
/// that tell them apart (as they are past [`MAX_DECIMALS`]). `None` when
/// they print apart, or are equal.
fn told_apart(median: f64, limit: f64) -> Option<String> {
    let alike = |decimals: usize| format!("{median:.decimals$}") == format!("{limit:.decimals$}");
    // Two amounts print alike only with the same decimals: with other
    // decimals their texts differ in length.
    let printed = Unit::Amount.decimals_of(median);
    if median == limit || printed != Unit::Amount.decimals_of(limit) || !alike(printed) {
        return None;
    }
    let (median_text, limit_text) =
        match (printed + 1..=MAX_DECIMALS).find(|decimals| !alike(*decimals)) {
            Some(decimals) => (
                format!("{median:.decimals$}"),
                format!("{limit:.decimals$}"),
            ),
            None => (format!("{median}"), format!("{limit}")),
        };
    let side = if median > limit { "above" } else { "below" };
    Some(format!(
        "the median is {median_text}, {side} the limit {limit_text}: the two print alike at {printed} decimals"
    ))
}

#[derive(Debug)]
struct ValueWindowRule {
    n: usize,
    limit: f64,
}

fn build_value_window_rule(params: &mut Params) -> Result<Analysis, ParamError> {
    let n = window(params)?;
    let limit = params
        .number("limit")?
        .ok_or_else(|| params.missing("limit"))?;
    Ok(Analysis::Value(Arc::new(ValueWindowRule { n, limit })))
}

impl ValueAnalysis for ValueWindowRule {
    fn analyse(&self, input: &ValueInput<'_>) -> Finding {
        let all = values(input.series.points());
        if all.len() < self.n {
            return too_few(VALUE_WINDOW_RULE.name, all.len(), self.n);
        }
        let (latest, _) = windows(&all, self.n);
        let Some(median) = median(latest) else {
            return too_few(VALUE_WINDOW_RULE.name, all.len(), self.n);
        };
        let mut finding = Finding::new(VALUE_WINDOW_RULE.name, Evidence::Enough)
            .figure("median", Quantity::scalar(median, Unit::Amount))
            .figure("limit", Quantity::scalar(self.limit, Unit::Amount));
        if let Some(note) = told_apart(median, self.limit) {
            finding = finding.note(note);
        }
        if median > self.limit {
            conclude(
                finding,
                "beyond",
                format!("the median of the latest {} is above the limit", self.n),
            )
        } else {
            conclude(
                finding,
                "within",
                format!(
                    "the median of the latest {} is at or below the limit",
                    self.n
                ),
            )
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::{Param, build};
    use super::*;
    use crate::domain::estimate::Baseline;
    use crate::domain::fact::Timestamp;
    use crate::domain::metric::tests::{cost_series, rate_series};

    fn given(pairs: &[(&str, Param)]) -> BTreeMap<String, Param> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect()
    }

    fn on_rate(name: &str, params: &[(&str, Param)], verdicts: &[bool]) -> Finding {
        let Analysis::Rate(analysis) = build(name, given(params)).unwrap() else {
            panic!("a rate analysis");
        };
        let series = rate_series(verdicts);
        analysis.analyse(&RateInput {
            series: &series,
            baseline: Baseline::default(),
            rounds: &BTreeMap::new(),
        })
    }

    fn on_value(name: &str, params: &[(&str, Param)], values: &[f64]) -> Finding {
        let Analysis::Value(analysis) = build(name, given(params)).unwrap() else {
            panic!("a value analysis");
        };
        let series = cost_series(values);
        analysis.analyse(&ValueInput {
            series: &series,
            conditions: &BTreeMap::new(),
        })
    }

    fn code(finding: &Finding) -> Option<&'static str> {
        finding.conclusion().map(|conclusion| conclusion.code)
    }

    #[test]
    fn the_windows_are_the_latest_n_and_the_n_before() {
        let points = [1, 2, 3, 4, 5, 6, 7];
        assert_eq!(windows(&points, 3), (&[5, 6, 7][..], &[2, 3, 4][..]));
        assert_eq!(windows(&points, 5), (&[3, 4, 5, 6, 7][..], &[1, 2][..]));
    }

    #[test]
    fn a_window_rule_needs_n_points_before_it_concludes() {
        let n = [("n", Param::Number(5.0))];
        let few = on_rate("window-rule", &n, &[true; 4]);
        assert_eq!(few.evidence(), &Evidence::TooFew { have: 4, need: 5 });
        assert_eq!(code(&few), None);
        // The latest five: one bad of five is 0.8, at the baseline.
        let mut verdicts = vec![false; 10];
        verdicts.extend([true, true, false, true, true]);
        assert_eq!(code(&on_rate("window-rule", &n, &verdicts)), Some("within"));
        verdicts.push(false);
        assert_eq!(code(&on_rate("window-rule", &n, &verdicts)), Some("beyond"));
    }

    #[test]
    fn the_none_bad_rule_looks_at_the_latest_n_only() {
        let params = [
            ("n", Param::Number(3.0)),
            ("rule", Param::Text("none-bad".to_owned())),
        ];
        assert_eq!(
            code(&on_rate("window-rule", &params, &[false, true, true, true])),
            Some("none_bad")
        );
        assert_eq!(
            code(&on_rate("window-rule", &params, &[true, true, false, true])),
            Some("some_bad")
        );
        let unknown = given(&[("rule", Param::Text("all".to_owned()))]);
        assert!(build("window-rule", unknown).is_err());
    }

    #[test]
    fn a_window_compare_gives_the_difference_once_both_windows_are_full() {
        let n = [("n", Param::Number(2.0))];
        let full = on_rate("window-compare", &n, &[true, false, true, true]);
        let difference = full
            .figures()
            .iter()
            .find(|figure| figure.label == "latest minus before")
            .unwrap();
        assert_eq!(difference.quantity, Quantity::scalar(50.0, Unit::Points));
        let short = on_rate("window-compare", &n, &[true, false, true]);
        assert!(matches!(
            short.evidence(),
            Evidence::TooFew { have: 3, need: 4 }
        ));
        assert!(
            short
                .figures()
                .iter()
                .all(|figure| figure.label != "latest minus before")
        );
    }

    fn split_at(millis: i64) -> Param {
        Param::Moment(Moment::At(Timestamp::from_millis(millis)))
    }

    fn figure<'a>(finding: &'a Finding, label: &str) -> Option<&'a Quantity> {
        finding
            .figures()
            .iter()
            .find(|figure| figure.label == label)
            .map(|figure| &figure.quantity)
    }

    #[test]
    fn a_split_gives_the_figures_of_the_count_that_puts_the_same_points_in_each_window() {
        // The points are at 1, 1001, 2001, 3001: a split at 2001 puts the
        // latest two against the two before, as n = 2 does.
        let verdicts = [true, false, true, true];
        let by_count = on_rate("window-compare", &[("n", Param::Number(2.0))], &verdicts);
        let by_moment = on_rate("window-compare", &[("split", split_at(2001))], &verdicts);
        assert_eq!(by_moment.evidence(), &Evidence::Enough);
        assert_eq!(by_moment.figures(), by_count.figures());
        let figures = |finding: &Finding| -> Vec<_> {
            finding
                .parts()
                .iter()
                .map(|part| part.figures.clone())
                .collect()
        };
        assert_eq!(figures(&by_moment), figures(&by_count));
        let headings: Vec<_> = by_moment
            .parts()
            .iter()
            .map(|part| part.heading.as_str())
            .collect();
        assert_eq!(
            headings,
            [
                "from 1970-01-01T00:00:02.001Z",
                "before 1970-01-01T00:00:02.001Z"
            ]
        );
    }

    #[test]
    fn a_point_at_the_moment_of_a_split_is_on_the_side_from_it_on() {
        // A split at 1001 leaves one point before (good) and three from it
        // on (one good of three); the sides need not be as large.
        let verdicts = [true, false, true, false];
        let finding = on_rate("window-compare", &[("split", split_at(1001))], &verdicts);
        let good: Vec<_> = finding
            .parts()
            .iter()
            .map(|part| part.figures[0].quantity.clone())
            .collect();
        assert_eq!(
            good,
            [
                Quantity::Fraction { part: 1, whole: 3 },
                Quantity::Fraction { part: 1, whole: 1 }
            ]
        );
    }

    #[test]
    fn a_split_with_no_point_on_one_side_is_too_few_and_says_which() {
        let verdicts = [true, false];
        let early = on_rate("window-compare", &[("split", split_at(0))], &verdicts);
        assert_eq!(early.evidence(), &Evidence::TooFew { have: 0, need: 1 });
        assert_eq!(figure(&early, "units"), Some(&Quantity::Count(2)));
        assert_eq!(figure(&early, "latest minus before"), None);
        assert_eq!(early.notes(), ["no unit before 1970-01-01T00:00:00Z"]);
        let late = on_value("value-window-compare", &[("split", split_at(5000))], &[1.0]);
        assert_eq!(late.evidence(), &Evidence::TooFew { have: 0, need: 1 });
        assert_eq!(figure(&late, "latest over before"), None);
        assert_eq!(late.notes(), ["no unit from 1970-01-01T00:00:05Z on"]);
    }

    #[test]
    fn a_split_of_values_gives_the_ratio_of_the_medians_of_its_sides() {
        // The points are at 0, 1000, 2000: one before 1000 (2), two from it
        // on (3 and 5, the median 4).
        let finding = on_value(
            "value-window-compare",
            &[("split", split_at(1000))],
            &[2.0, 3.0, 5.0],
        );
        assert_eq!(
            figure(&finding, "latest over before"),
            Some(&Quantity::scalar(2.0, Unit::Ratio))
        );
    }

    #[test]
    fn a_date_of_a_split_is_the_start_of_that_day_at_the_offset() {
        let day = Moment::StartOf(1);
        assert_eq!(day.at(UtcOffset::UTC), Timestamp::from_millis(86_400_000));
        let tokyo = UtcOffset::from_minutes(540).unwrap();
        assert_eq!(
            day.at(tokyo),
            Timestamp::from_millis(86_400_000 - 32_400_000)
        );
        // The headings of the two sides name the moment as it was given:
        // the date at the offset, not the day before in UTC.
        let sides = Cut::At(day).sides::<f64>(&[], tokyo);
        assert_eq!(sides.latest_heading, "from 1970-01-02T00:00:00+09:00");
        assert_eq!(sides.before_heading, "before 1970-01-02T00:00:00+09:00");
        let sides = Cut::At(day).sides::<f64>(&[], UtcOffset::UTC);
        assert_eq!(sides.latest_heading, "from 1970-01-02T00:00:00Z");
    }

    #[test]
    fn a_split_is_refused_beside_a_count_in_quotes_and_by_a_rule() {
        let both = given(&[("split", split_at(0)), ("n", Param::Number(2.0))]);
        assert!(matches!(
            build("window-compare", both),
            Err(ParamError::Invalid { ref key, .. }) if key == "split"
        ));
        let quoted = given(&[("split", Param::Text("2026-12-01".to_owned()))]);
        assert!(matches!(
            build("value-window-compare", quoted),
            Err(ParamError::Invalid { ref key, .. }) if key == "split"
        ));
        // The rules are on the latest N only.
        assert!(matches!(
            build("window-rule", given(&[("split", split_at(0))])),
            Err(ParamError::UnknownKey { ref key, .. }) if key == "split"
        ));
    }

    #[test]
    fn a_value_window_rule_reads_the_median_of_an_even_window_as_a_mean() {
        let params = [("n", Param::Number(4.0)), ("limit", Param::Number(2.5))];
        // The latest four: 1, 2, 3, 4; the median is 2.5, not above the limit.
        let at = on_value("value-window-rule", &params, &[100.0, 1.0, 2.0, 3.0, 4.0]);
        assert_eq!(code(&at), Some("within"));
        // The median of 1, 2, 4, 5 is 3.
        let above = on_value("value-window-rule", &params, &[1.0, 2.0, 4.0, 5.0]);
        assert_eq!(code(&above), Some("beyond"));
        assert!(matches!(
            build("value-window-rule", BTreeMap::new()),
            Err(ParamError::Missing { ref key, .. }) if key == "limit"
        ));
    }

    #[test]
    fn a_median_that_prints_as_its_limit_is_told_apart_in_a_note() {
        let params = [("n", Param::Number(1.0)), ("limit", Param::Number(2.5))];
        let close = on_value("value-window-rule", &params, &[2.5004]);
        assert_eq!(code(&close), Some("beyond"));
        assert_eq!(
            close.notes(),
            ["the median is 2.5004, above the limit 2.5000: the two print alike at 3 decimals"]
        );
        // Apart at 3 decimals, or equal: no note.
        assert!(
            on_value("value-window-rule", &params, &[2.6])
                .notes()
                .is_empty()
        );
        assert!(
            on_value("value-window-rule", &params, &[2.5])
                .notes()
                .is_empty()
        );
        assert_eq!(
            told_apart(2.49996, 2.5).as_deref(),
            Some(
                "the median is 2.49996, below the limit 2.50000: the two print alike at 3 decimals"
            )
        );
        // Small values print with more decimals, and are told apart only
        // when they print alike at those: 0.0004 and 0.004 do not.
        assert_eq!(told_apart(0.0004, 0.004), None);
        assert_eq!(
            told_apart(0.000_400_4, 0.0004).as_deref(),
            Some(
                "the median is 0.0004004, above the limit 0.0004000: the two print alike at 6 decimals"
            )
        );
    }

    #[test]
    fn a_value_window_compare_gives_the_ratio_of_the_medians() {
        let n = [("n", Param::Number(2.0))];
        let finding = on_value("value-window-compare", &n, &[1.0, 3.0, 4.0, 4.0]);
        let ratio = finding
            .figures()
            .iter()
            .find(|figure| figure.label == "latest over before")
            .unwrap();
        assert_eq!(ratio.quantity, Quantity::scalar(2.0, Unit::Ratio));
    }
}
