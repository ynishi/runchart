//! Comparisons of two groups by drawing: the posterior difference of two
//! rates, and the bootstrap change of the mean of a value.
//!
//! ```text
//! rates:   each draw i: reference ~ Beta(1 + good, 1 + total - good), then
//!          other ~ Beta(..) of the other group; difference_i = (other - reference) x 100
//! values:  each draw i: the reference group's units resampled with
//!          replacement (n_r indices), then the other group's (n_o indices);
//!          change_i = (mean_other / mean_reference - 1) x 100
//! summary: median and 95% interval (2.5% and 97.5% quantiles, linear
//!          interpolation) of the draws that are finite
//! ```
//!
//! The draws are reproducible: a method makes one [`Generator`] from its
//! seed and draws in the order above, draw by draw. The seed is printed with
//! the figures. The functions that draw are visible to the other methods of
//! this directory, so that another method (the utility of
//! [`super::decision`]) pairs the same draws.
//!
//! Method `posterior-difference`, for two groups. Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `draws` | 10000 | the number of draws, from 100 to 1000000 |
//! | `seed` | 0 | the seed of the generator, a whole number |
//!
//! Figures: `median difference` and `difference interval` (points),
//! `difference of posterior means` (points), `probability other above
//! reference`, `draws`, `seed`. Parts, one for each group (headed
//! `reference: <name>` and `other: <name>`): `units judged`, `good`,
//! `posterior mean`.
//!
//! Method `bootstrap-change`, for two groups and a value metric. Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `value_metric` | required | the id of the value metric |
//! | `draws` | 10000 | the number of draws, from 100 to 1000000 |
//! | `seed` | 0 | the seed of the generator, a whole number |
//! | `left_out_margin` | 0.05 | the margin of the rule of the units left out, a proportion from 0 to below 1 |
//!
//! Figures: `value`, `observed change` (the change of the mean, percent),
//! `ratio of medians`, `change of the mean` (percent; the same number as
//! `observed change`, named as `compare` and `utility` name it), `median
//! change` and `change interval` (percent), `draws`, `draws used`, `seed`,
//! `left-out margin` (proportion). Parts, one for each group: `units
//! judged`, `units carrying the value`, `units with both`, `units left out
//! for the value` (units judged that carry no value), `bad among them`,
//! `mean`.
//!
//! The value is read over the units of each group that have both a verdict
//! of the rate and the value, the points of the two series matched by their
//! unit: every figure of the change (the means, the medians, the draws)
//! rests on the units with both, and the counts of a part say how many
//! units of the group were left out and how many of those were bad. When
//! the rule of the units left out
//! ([`LeftOutRule`]) finds a problem in
//! a group (every bad unit left out, or a rate moved past the margin), the
//! evidence is not representative, with the reason.
//! `posterior-difference` reads no value and counts every unit judged.
//!
//! Invariants:
//!
//! - a group with no unit carrying the value gives no change: the figure is
//!   missing with the reason, never 0;
//! - a draw that is not finite (a resampled reference mean of 0) is left out
//!   of the summary and counted by `draws used`;
//! - neither method concludes: they estimate.

use std::sync::Arc;

use super::random::Generator;
use super::{
    AFTER_THE_FACT, Analysis, ComparedGroup, Evidence, Finding, GroupAnalysis, GroupInput,
    Labelled, Method, ParamError, Params, Part, Quantity, Shape, Unit, labelled,
};
use crate::domain::compare::{
    Coverage, DEFAULT_LEFT_OUT_MARGIN, LeftOutRule, ValueChange, WithBoth,
};
use crate::domain::estimate::quantile;
use crate::domain::fact::{Amount, Verdict};
use crate::domain::metric::{MetricId, Series};

/// The number of draws when the definitions give none.
pub(super) const DEFAULT_DRAWS: u64 = 10_000;

/// The fewest draws a method takes.
pub(super) const MIN_DRAWS: u64 = 100;

/// The most draws a method takes, so that a mistyped number cannot exhaust
/// the memory.
pub(super) const MAX_DRAWS: u64 = 1_000_000;

/// The posterior difference of two rates.
pub const POSTERIOR_DIFFERENCE: Method = Method::new(
    "posterior-difference",
    "the difference of two rates from their posteriors, in points, with a 95% interval",
    Shape::Groups,
    build_difference,
);

/// The bootstrap change of the mean of a value between two groups.
pub const BOOTSTRAP_CHANGE: Method = Method::new(
    "bootstrap-change",
    "the change of the mean of a value between two groups, in percent, by the bootstrap",
    Shape::Groups,
    build_change,
);

// ------------------------------------------------------------- the draws

/// The verdicts of one group: units judged good out of units judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RateCount {
    /// Units judged good.
    pub(super) good: u64,
    /// Units judged.
    pub(super) total: u64,
}

impl RateCount {
    /// The count of a series of verdicts.
    #[must_use]
    pub(super) fn of(series: &Series<Verdict>) -> Self {
        let points = series.points();
        let good = points
            .iter()
            .filter(|point| point.value == Verdict::Good)
            .count();
        Self {
            good: good as u64,
            total: points.len() as u64,
        }
    }

    /// The parameters of the posterior under the uniform prior:
    /// `(1 + good, 1 + total - good)`.
    #[must_use]
    pub(super) fn posterior(self) -> (f64, f64) {
        (
            1.0 + self.good as f64,
            1.0 + self.total.saturating_sub(self.good) as f64,
        )
    }

    /// The mean of the posterior under the uniform prior.
    #[must_use]
    pub(super) fn posterior_mean(self) -> f64 {
        let (a, b) = self.posterior();
        a / (a + b)
    }
}

/// Draws of the difference of two rates, in points: for each draw, the
/// reference group's rate from its posterior, then the other group's, and
/// the other minus the reference times 100. A draw the generator refuses is
/// not a number, and is left out by [`summarise`].
pub(super) fn rate_difference_draws(
    generator: &mut Generator,
    reference: RateCount,
    other: RateCount,
    draws: usize,
) -> Vec<f64> {
    let (reference_a, reference_b) = reference.posterior();
    let (other_a, other_b) = other.posterior();
    (0..draws)
        .map(|_| {
            let reference = generator.beta(reference_a, reference_b);
            let other = generator.beta(other_a, other_b);
            match (reference, other) {
                (Some(reference), Some(other)) => (other - reference) * 100.0,
                _ => f64::NAN,
            }
        })
        .collect()
}

/// The mean of the values, or `None` when there are none.
#[must_use]
pub(super) fn mean(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    Some(values.iter().sum::<f64>() / values.len() as f64)
}

/// The mean of `values.len()` values drawn from `values` with replacement.
fn resampled_mean(generator: &mut Generator, values: &[f64]) -> Option<f64> {
    let mut sum = 0.0;
    for _ in 0..values.len() {
        sum += values.get(generator.index(values.len())?)?;
    }
    mean(values).map(|_| sum / values.len() as f64)
}

/// Draws of the change of the mean of a value, in percent, by the
/// bootstrap: for each draw, the reference group resampled with
/// replacement, then the other group, and `(mean_other / mean_reference -
/// 1) x 100`. A draw whose reference mean is 0 is not finite, and is left
/// out by [`summarise`]. `None` when a group has no value.
#[must_use]
pub(super) fn change_draws(
    generator: &mut Generator,
    reference: &[f64],
    other: &[f64],
    draws: usize,
) -> Option<Vec<f64>> {
    if reference.is_empty() || other.is_empty() {
        return None;
    }
    let changes = (0..draws)
        .map(|_| {
            let reference = resampled_mean(generator, reference);
            let other = resampled_mean(generator, other);
            match (reference, other) {
                (Some(reference), Some(other)) => (other / reference - 1.0) * 100.0,
                _ => f64::NAN,
            }
        })
        .collect();
    Some(changes)
}

/// A group read over the units that have both a verdict and a value: the
/// two halves of a figure that sets a rate beside a value rest on the same
/// units. The units left out are told by the three counts.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Both {
    /// Units judged.
    pub(super) judged: u64,
    /// Units carrying the value.
    pub(super) carrying: u64,
    /// The verdicts of the units with both.
    pub(super) rate: RateCount,
    /// The values of the units with both, in the order of the value's series.
    pub(super) values: Vec<f64>,
    /// What the units with both cover of the units judged: the counts the
    /// rule of the units left out reads.
    pub(super) coverage: Coverage,
}

/// Reads a group over the units with both its verdict and the value of a
/// metric, the points of the two series matched by their unit. Why not when
/// the value was not given for the group.
///
/// The matching is `WithBoth::of` of [`crate::domain::compare`], the one
/// place a rate and a value are matched by their unit; `compare` reads its
/// cost through it too.
pub(super) fn both(group: &ComparedGroup<'_>, metric: &MetricId) -> Result<Both, String> {
    let series: &Series<Amount> = group.values.get(metric).ok_or_else(|| {
        format!(
            "the value {metric} was not given for the group {}",
            group.name
        )
    })?;
    let matched = WithBoth::of(group.rate, series);
    Ok(Both {
        judged: matched.judged,
        carrying: matched.carrying,
        rate: RateCount {
            good: matched.good,
            total: matched.with_both,
        },
        values: matched.values,
        coverage: matched.coverage,
    })
}

/// Takes `left_out_margin`: the margin of the rule of the units left out,
/// [`DEFAULT_LEFT_OUT_MARGIN`] when it is not given.
pub(super) fn left_out_param(params: &mut Params) -> Result<LeftOutRule, ParamError> {
    let margin = params.number_or("left_out_margin", DEFAULT_LEFT_OUT_MARGIN)?;
    LeftOutRule::new(margin)
        .map_err(|_| params.invalid("left_out_margin", "a proportion from 0 to below 1"))
}

/// The evidence the units left out leave: not representative, with the
/// reason, when the rule finds a problem in either group (the reference
/// group first); `None` when it finds none, or a group was not read.
pub(super) fn left_out_evidence(
    rule: LeftOutRule,
    groups: [(&ComparedGroup<'_>, &Result<Both, String>); 2],
) -> Option<Evidence> {
    groups.into_iter().find_map(|(group, read)| {
        let both = read.as_ref().ok()?;
        let problem = rule.judge(&both.coverage)?;
        Some(Evidence::Unrepresentative(problem.words(group.name)))
    })
}

/// The values of the units with both, or why there are none.
pub(super) fn usable<'a>(
    group: &ComparedGroup<'_>,
    metric: &MetricId,
    read: &'a Result<Both, String>,
) -> Result<&'a [f64], String> {
    let both = read.as_ref().map_err(Clone::clone)?;
    if both.carrying == 0 {
        Err(format!(
            "no unit of the group {} carries the value {metric}",
            group.name
        ))
    } else if both.values.is_empty() {
        Err(format!(
            "no unit of the group {} is both judged and carries the value {metric}",
            group.name
        ))
    } else {
        Ok(&both.values)
    }
}

/// The figures of the units of a group with both: `units judged`, `units
/// carrying the value`, `units with both`, `units left out for the value`
/// (units judged that carry no value) and `bad among them`; for a value not
/// given, the units judged and 0 for the rest.
pub(super) fn unit_counts(read: &Result<Both, String>, group: &ComparedGroup<'_>) -> [Labelled; 5] {
    let (judged, carrying, with_both, left_out, left_out_bad) = match read {
        Ok(both) => (
            both.judged,
            both.carrying,
            both.rate.total,
            both.coverage.left_out(),
            both.coverage.left_out_bad(),
        ),
        Err(_) => (group.rate.points().len() as u64, 0, 0, 0, 0),
    };
    [
        labelled("units judged", Quantity::Count(judged)),
        labelled("units carrying the value", Quantity::Count(carrying)),
        labelled("units with both", Quantity::Count(with_both)),
        labelled("units left out for the value", Quantity::Count(left_out)),
        labelled("bad among them", Quantity::Count(left_out_bad)),
    ]
}

/// The figures of the change of a value between two groups, each named:
/// `ratio of medians` and `change of the mean` (percent), from
/// `ValueChange::of`, or missing with the reason.
pub(super) fn change_figures(
    reference: &Result<&[f64], String>,
    other: &Result<&[f64], String>,
) -> [Labelled; 2] {
    let (ratio, mean_change) = match (reference, other) {
        (Ok(reference), Ok(other)) => {
            let change = ValueChange::of(reference, other);
            let zero = "the reference group's figure is 0";
            (
                scalar_or(change.ratio_of_medians, Unit::Ratio, zero),
                scalar_or(change.change_of_mean, Unit::Percent, zero),
            )
        }
        (Err(reason), _) | (_, Err(reason)) => (
            Quantity::Missing(reason.clone()),
            Quantity::Missing(reason.clone()),
        ),
    };
    [
        labelled("ratio of medians", ratio),
        labelled("change of the mean", mean_change),
    ]
}

/// The median and the 95% interval of draws.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct DrawSummary {
    /// The median.
    pub(super) median: f64,
    /// The 2.5% quantile.
    pub(super) lower: f64,
    /// The 97.5% quantile.
    pub(super) upper: f64,
    /// The draws that were finite and entered the summary.
    pub(super) used: usize,
}

/// The median and the 95% interval of the finite draws, each by
/// [`quantile`]; the others are left out. `None` when no draw is finite.
#[must_use]
pub(super) fn summarise(draws: &[f64]) -> Option<DrawSummary> {
    let mut finite: Vec<f64> = draws.iter().copied().filter(|d| d.is_finite()).collect();
    finite.sort_by(f64::total_cmp);
    Some(DrawSummary {
        median: quantile(&finite, 0.5)?,
        lower: quantile(&finite, 0.025)?,
        upper: quantile(&finite, 0.975)?,
        used: finite.len(),
    })
}

/// The share of the finite draws that are above 0. `None` when no draw is
/// finite.
#[must_use]
pub(super) fn probability_above_zero(draws: &[f64]) -> Option<f64> {
    let finite = draws.iter().filter(|d| d.is_finite()).count();
    let above = draws.iter().filter(|d| d.is_finite() && **d > 0.0).count();
    (finite > 0).then(|| above as f64 / finite as f64)
}

// ---------------------------------------------- shared by the group methods

/// Takes the number of draws.
pub(super) fn draws_param(params: &mut Params) -> Result<usize, ParamError> {
    let draws = params.whole_or("draws", MIN_DRAWS, DEFAULT_DRAWS)?;
    let refused = |params: &Params| {
        params.invalid(
            "draws",
            format!("a whole number from {MIN_DRAWS} to {MAX_DRAWS}"),
        )
    };
    if draws > MAX_DRAWS {
        return Err(refused(params));
    }
    usize::try_from(draws).map_err(|_| refused(params))
}

/// Takes the seed.
pub(super) fn seed_param(params: &mut Params) -> Result<u64, ParamError> {
    params.whole_or("seed", 0, 0)
}

/// Takes the id of a metric, which must be given.
pub(super) fn metric_param(params: &mut Params, key: &str) -> Result<MetricId, ParamError> {
    let text = params.text(key)?.ok_or_else(|| params.missing(key))?;
    MetricId::new(text).map_err(|_| params.invalid(key, "a metric id"))
}

/// The heading of the part of a group: its role and its name.
pub(super) fn heading(role: &str, group: &ComparedGroup<'_>) -> String {
    format!("{role}: {}", group.name)
}

/// The figure of a number, or missing with the reason.
pub(super) fn scalar_or(value: Option<f64>, unit: Unit, reason: &str) -> Quantity {
    value.map_or_else(
        || Quantity::Missing(reason.to_owned()),
        |value| Quantity::scalar(value, unit),
    )
}

/// The median and the interval of a summary, or both missing with the reason.
pub(super) fn summary_figures(
    summary: Option<DrawSummary>,
    unit: Unit,
    reason: &str,
) -> [Quantity; 2] {
    match summary {
        Some(summary) => [
            Quantity::scalar(summary.median, unit),
            Quantity::interval95(summary.lower, summary.upper, unit),
        ],
        None => [
            Quantity::Missing(reason.to_owned()),
            Quantity::Missing(reason.to_owned()),
        ],
    }
}

/// The part of a group's verdicts.
fn rate_part(role: &str, group: &ComparedGroup<'_>, count: RateCount) -> Part {
    Part {
        heading: heading(role, group),
        figures: vec![
            labelled("units judged", Quantity::Count(count.total)),
            labelled(
                "good",
                Quantity::Fraction {
                    part: count.good,
                    whole: count.total,
                },
            ),
            labelled(
                "posterior mean",
                Quantity::scalar(count.posterior_mean(), Unit::Proportion),
            ),
        ],
    }
}

/// The part of a group's values: its units and the mean over the units with
/// both.
fn value_part(
    role: &str,
    group: &ComparedGroup<'_>,
    read: &Result<Both, String>,
    values: &Result<&[f64], String>,
) -> Part {
    let mean = match values {
        Ok(values) => scalar_or(mean(values), Unit::Amount, "no value"),
        Err(reason) => Quantity::Missing(reason.clone()),
    };
    let mut figures = unit_counts(read, group).to_vec();
    figures.push(labelled("mean", mean));
    Part {
        heading: heading(role, group),
        figures,
    }
}

// ------------------------------------------------- posterior-difference

/// The posterior difference of two rates, with its parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PosteriorDifference {
    draws: usize,
    seed: u64,
}

fn build_difference(params: &mut Params) -> Result<Analysis, ParamError> {
    let draws = draws_param(params)?;
    let seed = seed_param(params)?;
    Ok(Analysis::Groups(Arc::new(PosteriorDifference {
        draws,
        seed,
    })))
}

impl GroupAnalysis for PosteriorDifference {
    fn analyse(&self, input: &GroupInput<'_>) -> Finding {
        let name = POSTERIOR_DIFFERENCE.name;
        let reference = RateCount::of(input.reference.rate);
        let other = RateCount::of(input.other.rate);
        for (group, count) in [(&input.reference, reference), (&input.other, other)] {
            if count.total == 0 {
                return Finding::unavailable(
                    name,
                    format!("the group {} has no unit judged yet", group.name),
                );
            }
        }
        let mut generator = Generator::new(self.seed);
        let draws = rate_difference_draws(&mut generator, reference, other, self.draws);
        let [median, interval] =
            summary_figures(summarise(&draws), Unit::Points, "no draw could be made");
        let means = (other.posterior_mean() - reference.posterior_mean()) * 100.0;
        let mut finding = Finding::new(name, Evidence::Enough)
            .part(rate_part("reference", &input.reference, reference))
            .part(rate_part("other", &input.other, other))
            .figure("median difference", median)
            .figure("difference interval", interval)
            .figure(
                "difference of posterior means",
                Quantity::scalar(means, Unit::Points),
            )
            .figure(
                "probability other above reference",
                scalar_or(
                    probability_above_zero(&draws),
                    Unit::Probability,
                    "no draw could be made",
                ),
            )
            .figure("draws", Quantity::Count(self.draws as u64))
            .figure("seed", Quantity::Count(self.seed))
            .note("each rate is drawn from its posterior under the uniform prior Beta(1, 1)");
        if !input.assigned {
            finding = finding.note(AFTER_THE_FACT);
        }
        finding
    }
}

// ----------------------------------------------------- bootstrap-change

/// The bootstrap change of the mean of a value, with its parameters.
#[derive(Debug, Clone, PartialEq)]
struct BootstrapChange {
    value: MetricId,
    draws: usize,
    seed: u64,
    left_out: LeftOutRule,
}

fn build_change(params: &mut Params) -> Result<Analysis, ParamError> {
    let value = metric_param(params, "value_metric")?;
    let draws = draws_param(params)?;
    let seed = seed_param(params)?;
    let left_out = left_out_param(params)?;
    Ok(Analysis::Groups(Arc::new(BootstrapChange {
        value,
        draws,
        seed,
        left_out,
    })))
}

impl GroupAnalysis for BootstrapChange {
    fn values(&self) -> Vec<MetricId> {
        vec![self.value.clone()]
    }

    fn analyse(&self, input: &GroupInput<'_>) -> Finding {
        let name = BOOTSTRAP_CHANGE.name;
        let reference_read = both(&input.reference, &self.value);
        let other_read = both(&input.other, &self.value);
        let reference = usable(&input.reference, &self.value, &reference_read);
        let other = usable(&input.other, &self.value, &other_read);
        let parts = [
            value_part("reference", &input.reference, &reference_read, &reference),
            value_part("other", &input.other, &other_read, &other),
        ];
        let [ratio_of_medians, change_of_mean] = change_figures(&reference, &other);
        let (evidence, observed, summary, used, reason) = match (&reference, &other) {
            (Ok(reference), Ok(other)) => {
                let mut generator = Generator::new(self.seed);
                let draws =
                    change_draws(&mut generator, reference, other, self.draws).unwrap_or_default();
                let summary = summarise(&draws);
                let observed = ValueChange::of(reference, other).change_of_mean;
                let used = summary.map_or(0, |summary| summary.used);
                let reason = "the mean of the reference group is 0".to_owned();
                (Evidence::Enough, observed, summary, used, reason)
            }
            (Err(reason), _) | (_, Err(reason)) => (
                Evidence::Unavailable(reason.clone()),
                None,
                None,
                0,
                reason.clone(),
            ),
        };
        let [median, interval] = summary_figures(summary, Unit::Percent, &reason);
        let evidence = match evidence {
            Evidence::Enough => left_out_evidence(
                self.left_out,
                [
                    (&input.reference, &reference_read),
                    (&input.other, &other_read),
                ],
            )
            .unwrap_or(Evidence::Enough),
            other => other,
        };
        let mut finding = Finding::new(name, evidence);
        for part in parts {
            finding = finding.part(part);
        }
        finding = finding
            .figure("value", Quantity::Text(self.value.to_string()))
            .figure(
                "observed change",
                scalar_or(observed, Unit::Percent, &reason),
            )
            .figure(ratio_of_medians.label, ratio_of_medians.quantity)
            .figure(change_of_mean.label, change_of_mean.quantity)
            .figure("median change", median)
            .figure("change interval", interval)
            .figure("draws", Quantity::Count(self.draws as u64))
            .figure("draws used", Quantity::Count(used as u64))
            .figure("seed", Quantity::Count(self.seed))
            .figure(
                "left-out margin",
                Quantity::scalar(self.left_out.margin(), Unit::Proportion),
            );
        if !input.assigned {
            finding = finding.note(AFTER_THE_FACT);
        }
        finding
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::domain::analysis::{Param, build};
    use crate::domain::metric::tests::{cost_series, rate_series};

    fn verdicts(good: usize, total: usize) -> Vec<bool> {
        (0..total).map(|index| index < good).collect()
    }

    fn group_analysis(method: &str, given: BTreeMap<String, Param>) -> Arc<dyn GroupAnalysis> {
        match build(method, given).unwrap() {
            Analysis::Groups(analysis) => analysis,
            other => panic!("{other:?}"),
        }
    }

    fn figure<'a>(finding: &'a Finding, label: &str) -> &'a Quantity {
        let figure = finding.figures().iter().find(|f| f.label == label);
        &figure.unwrap().quantity
    }

    fn value(quantity: &Quantity) -> f64 {
        match quantity {
            Quantity::Scalar { value, .. } => *value,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_summary_of_draws_takes_its_quantiles_by_the_shared_rule() {
        // Position (5 - 1) x 0.025 = 0.1: 1 + 0.1 x (2 - 1).
        let summary = summarise(&[5.0, 1.0, 3.0, 2.0, 4.0]).unwrap();
        assert!((summary.lower - 1.1).abs() < 1e-12);
        assert_eq!(summary.median, 3.0);
    }

    #[test]
    fn a_summary_leaves_out_what_is_not_finite() {
        let draws = [f64::NAN, 3.0, f64::INFINITY, 1.0, 2.0];
        let summary = summarise(&draws).unwrap();
        assert_eq!((summary.median, summary.used), (2.0, 3));
        assert_eq!(summarise(&[f64::NAN]), None);
        assert_eq!(probability_above_zero(&[f64::NAN, -1.0, 1.0]), Some(0.5));
    }

    #[test]
    fn the_median_difference_agrees_with_the_difference_of_posterior_means() {
        // The Monte Carlo error of the median of 10000 draws is about 1% of
        // the spread of the difference, well under 0.5 points here.
        for (reference, other) in [
            ((40, 80), (50, 80)),
            ((30, 60), (20, 50)),
            ((70, 100), (70, 100)),
        ] {
            let reference = RateCount {
                good: reference.0,
                total: reference.1,
            };
            let other = RateCount {
                good: other.0,
                total: other.1,
            };
            let mut generator = Generator::new(11);
            let draws = rate_difference_draws(&mut generator, reference, other, 10_000);
            let summary = summarise(&draws).unwrap();
            let means = (other.posterior_mean() - reference.posterior_mean()) * 100.0;
            let median = summary.median;
            assert!((median - means).abs() < 0.5, "{median} {means}");
            assert!(summary.lower < means && means < summary.upper);
        }
    }

    #[test]
    fn the_posterior_difference_prints_its_seed_and_repeats_with_it() {
        let analysis = group_analysis(
            "posterior-difference",
            BTreeMap::from([
                ("draws".to_owned(), Param::Number(2000.0)),
                ("seed".to_owned(), Param::Number(5.0)),
            ]),
        );
        let reference = rate_series(&verdicts(30, 50));
        let other = rate_series(&verdicts(40, 50));
        let input = GroupInput {
            reference: ComparedGroup {
                name: "a",
                rate: &reference,
                values: BTreeMap::new(),
                latest: BTreeMap::new(),
            },
            other: ComparedGroup {
                name: "b",
                rate: &other,
                values: BTreeMap::new(),
                latest: BTreeMap::new(),
            },
            assigned: false,
        };
        let first = analysis.analyse(&input);
        assert_eq!(first, analysis.analyse(&input));
        assert_eq!(figure(&first, "seed"), &Quantity::Count(5));
        assert_eq!(figure(&first, "draws"), &Quantity::Count(2000));
        assert!(value(figure(&first, "median difference")) > 0.0);
        assert_eq!(first.conclusion(), None);
        assert!(first.notes().iter().any(|note| note == AFTER_THE_FACT));
    }

    #[test]
    fn a_group_with_no_unit_judged_gives_no_difference() {
        let analysis = group_analysis("posterior-difference", BTreeMap::new());
        let reference = rate_series(&[]);
        let other = rate_series(&verdicts(4, 5));
        let input = GroupInput {
            reference: ComparedGroup {
                name: "a",
                rate: &reference,
                values: BTreeMap::new(),
                latest: BTreeMap::new(),
            },
            other: ComparedGroup {
                name: "b",
                rate: &other,
                values: BTreeMap::new(),
                latest: BTreeMap::new(),
            },
            assigned: true,
        };
        assert!(matches!(
            analysis.analyse(&input).evidence(),
            Evidence::Unavailable(_)
        ));
    }

    fn change_params(draws: f64) -> BTreeMap<String, Param> {
        BTreeMap::from([
            ("value_metric".to_owned(), Param::Text("cost".to_owned())),
            ("draws".to_owned(), Param::Number(draws)),
        ])
    }

    #[test]
    fn the_bootstrap_change_of_constant_groups_is_exact() {
        let analysis = group_analysis("bootstrap-change", change_params(500.0));
        assert_eq!(analysis.values(), vec![MetricId::new("cost").unwrap()]);
        let id = MetricId::new("cost").unwrap();
        let rate = rate_series(&verdicts(3, 5));
        let reference_cost = cost_series(&[10.0; 8]);
        let other_cost = cost_series(&[5.0; 6]);
        let input = GroupInput {
            reference: ComparedGroup {
                name: "a",
                rate: &rate,
                values: BTreeMap::from([(&id, &reference_cost)]),
                latest: BTreeMap::new(),
            },
            other: ComparedGroup {
                name: "b",
                rate: &rate,
                values: BTreeMap::from([(&id, &other_cost)]),
                latest: BTreeMap::new(),
            },
            assigned: true,
        };
        let finding = analysis.analyse(&input);
        assert_eq!(finding.evidence(), &Evidence::Enough);
        let median = value(figure(&finding, "median change"));
        assert!((median + 50.0).abs() < 1e-9, "{median}");
        let observed = value(figure(&finding, "observed change"));
        assert!((observed + 50.0).abs() < 1e-9, "{observed}");
        match figure(&finding, "change interval") {
            Quantity::Interval { lower, upper, .. } => {
                assert!((lower + 50.0).abs() < 1e-9 && (upper + 50.0).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(figure(&finding, "draws used"), &Quantity::Count(500));
        assert_eq!(finding.conclusion(), None);
    }

    #[test]
    fn the_bootstrap_change_spreads_and_repeats_with_its_seed() {
        let analysis = group_analysis("bootstrap-change", change_params(1000.0));
        let id = MetricId::new("cost").unwrap();
        let rate = rate_series(&verdicts(3, 5));
        let reference_cost = cost_series(&[8.0, 10.0, 12.0, 9.0, 11.0, 10.0]);
        let other_cost = cost_series(&[12.0, 15.0, 18.0, 13.0, 17.0, 15.0]);
        let input = GroupInput {
            reference: ComparedGroup {
                name: "a",
                rate: &rate,
                values: BTreeMap::from([(&id, &reference_cost)]),
                latest: BTreeMap::new(),
            },
            other: ComparedGroup {
                name: "b",
                rate: &rate,
                values: BTreeMap::from([(&id, &other_cost)]),
                latest: BTreeMap::new(),
            },
            assigned: true,
        };
        let finding = analysis.analyse(&input);
        assert_eq!(finding, analysis.analyse(&input));
        // The observed means are 10 and 15: a change of +50%.
        let median = value(figure(&finding, "median change"));
        assert!((median - 50.0).abs() < 5.0, "{median}");
        match figure(&finding, "change interval") {
            Quantity::Interval { lower, upper, .. } => {
                assert!(*lower < 50.0 && 50.0 < *upper && lower < upper);
            }
            other => panic!("{other:?}"),
        }
    }

    fn part_figure<'a>(part: &'a Part, label: &str) -> &'a Quantity {
        &part
            .figures
            .iter()
            .find(|f| f.label == label)
            .unwrap()
            .quantity
    }

    #[test]
    fn the_change_is_read_over_the_units_with_both_a_verdict_and_the_value() {
        let analysis = group_analysis("bootstrap-change", change_params(200.0));
        let id = MetricId::new("cost").unwrap();
        // Five units judged in each group. The reference group's units u5 to
        // u7 carry a cost and no verdict: they are left out.
        let rate = rate_series(&verdicts(3, 5));
        let mut costs = vec![10.0; 5];
        costs.extend([100.0; 3]);
        let reference_cost = cost_series(&costs);
        // The other group: the first three of its units judged carry a cost.
        let other_cost = cost_series(&[5.0, 5.0, 20.0]);
        let input = GroupInput {
            reference: ComparedGroup {
                name: "a",
                rate: &rate,
                values: BTreeMap::from([(&id, &reference_cost)]),
                latest: BTreeMap::new(),
            },
            other: ComparedGroup {
                name: "b",
                rate: &rate,
                values: BTreeMap::from([(&id, &other_cost)]),
                latest: BTreeMap::new(),
            },
            assigned: true,
        };
        let finding = analysis.analyse(&input);
        let reference = &finding.parts()[0];
        assert_eq!(part_figure(reference, "units judged"), &Quantity::Count(5));
        assert_eq!(
            part_figure(reference, "units carrying the value"),
            &Quantity::Count(8)
        );
        assert_eq!(
            part_figure(reference, "units with both"),
            &Quantity::Count(5)
        );
        assert_eq!(
            part_figure(reference, "mean"),
            &Quantity::scalar(10.0, Unit::Amount)
        );
        let other = &finding.parts()[1];
        assert_eq!(part_figure(other, "units with both"), &Quantity::Count(3));
        // Means 10 and 10: no change of the mean; medians 10 and 5: half.
        let observed = value(figure(&finding, "observed change"));
        assert!(observed.abs() < 1e-9, "{observed}");
        assert_eq!(
            figure(&finding, "ratio of medians"),
            &Quantity::scalar(0.5, Unit::Ratio)
        );
        let mean_change = value(figure(&finding, "change of the mean"));
        assert!(mean_change.abs() < 1e-9, "{mean_change}");
    }

    #[test]
    fn a_group_whose_units_judged_carry_no_value_gives_no_change() {
        let analysis = group_analysis("bootstrap-change", change_params(100.0));
        let id = MetricId::new("cost").unwrap();
        let rate = rate_series(&verdicts(3, 5));
        let none_judged = rate_series(&[]);
        let cost = cost_series(&[10.0, 12.0]);
        let input = GroupInput {
            reference: ComparedGroup {
                name: "a",
                rate: &rate,
                values: BTreeMap::from([(&id, &cost)]),
                latest: BTreeMap::new(),
            },
            other: ComparedGroup {
                name: "b",
                rate: &none_judged,
                values: BTreeMap::from([(&id, &cost)]),
                latest: BTreeMap::new(),
            },
            assigned: true,
        };
        let finding = analysis.analyse(&input);
        assert!(matches!(
            finding.evidence(),
            Evidence::Unavailable(reason) if reason.contains("both judged and carries")
        ));
    }

    #[test]
    fn a_group_with_no_unit_carrying_the_value_gives_no_change_not_0() {
        let analysis = group_analysis("bootstrap-change", change_params(100.0));
        let id = MetricId::new("cost").unwrap();
        let rate = rate_series(&verdicts(3, 5));
        let reference_cost = cost_series(&[10.0, 12.0]);
        let none = cost_series(&[]);
        let input = GroupInput {
            reference: ComparedGroup {
                name: "a",
                rate: &rate,
                values: BTreeMap::from([(&id, &reference_cost)]),
                latest: BTreeMap::new(),
            },
            other: ComparedGroup {
                name: "b",
                rate: &rate,
                values: BTreeMap::from([(&id, &none)]),
                latest: BTreeMap::new(),
            },
            assigned: true,
        };
        let finding = analysis.analyse(&input);
        assert!(matches!(finding.evidence(), Evidence::Unavailable(_)));
        assert!(matches!(
            figure(&finding, "median change"),
            Quantity::Missing(reason) if reason.contains("no unit of the group b")
        ));
    }

    #[test]
    fn the_parameters_are_checked() {
        assert!(matches!(
            build("bootstrap-change", BTreeMap::new()),
            Err(ParamError::Missing { ref key, .. }) if key == "value_metric"
        ));
        assert!(matches!(
            build("posterior-difference", change_params(99.0)),
            Err(ParamError::Invalid { .. })
        ));
        let too_many = BTreeMap::from([("draws".to_owned(), Param::Number(2_000_000.0))]);
        assert!(matches!(
            build("posterior-difference", too_many),
            Err(ParamError::Invalid { ref key, .. }) if key == "draws"
        ));
        let half = BTreeMap::from([("seed".to_owned(), Param::Number(1.5))]);
        assert!(build("posterior-difference", half).is_err());
    }
}
