//! Comparing two groups, and experiments.
//!
//! ```text
//! experiment (declared before the work: groups, metric, count needed)
//!      │
//!      ▼
//! two series of one definition ──► comparison: the difference with its interval
//!      │
//!      ▼
//! count reached in both groups?  no  ──► collecting: how many are still needed
//!                                yes ──► an effect / no effect / the other way
//! ```
//!
//! The interval of the difference of two rates is built from the Wilson
//! interval of each group (Newcombe 1998, Statistics in Medicine 17(8):
//! 873-890), a closed formula:
//!
//! ```text
//! lower = (p1 - p2) - sqrt((p1 - l1)^2 + (u2 - p2)^2)
//! upper = (p1 - p2) + sqrt((p2 - l2)^2 + (u1 - p1)^2)
//! ```
//!
//! Invariants:
//!
//! - two series are compared only when they are of the same metric, version
//!   and lens; otherwise no [`Comparison`] can be built;
//! - an experiment gives no verdict until both groups have reached the count
//!   declared beforehand; the figures are available at any time;
//! - groups assigned by an experiment and groups split after the fact are
//!   told apart by who builds the comparison: an [`Experiment`] judges its
//!   own groups, and nothing else gives a verdict. Only groups assigned by an
//!   experiment support a claim about cause;
//! - the change of a value between the groups belongs to the comparison: it
//!   is of the two groups' series of one value metric, named by whoever
//!   declares the groups. It is given two ways, each named, because a skewed
//!   value can read as cheaper by one and dearer by the other: the ratio of
//!   the medians and the change of the mean, in percent. Both are computed
//!   by `ValueChange::of`, internal to the crate, and nowhere else; the
//!   analyses that show the change of a value call it too.
//!
//! ```text
//! values of the reference group ─┐
//!                                ├─► ValueChange: median other / median reference
//! values of the other group ─────┘                (mean other / mean reference - 1) x 100
//! ```

use std::fmt;

use super::estimate::{RateEstimate, median};
use super::fact::{Amount, ConditionKey, Verdict, checked_text};
use super::metric::{MetricId, Series, SeriesKey};

/// The two series are of different definitions and cannot be compared.
/// Compare series of one metric, version and lens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DifferentDefinitions {
    /// What the reference series is of.
    pub reference: Box<SeriesKey>,
    /// What the other series is of.
    pub other: Box<SeriesKey>,
}

impl fmt::Display for DifferentDefinitions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a series of {} cannot be compared with a series of {}",
            self.reference, self.other
        )
    }
}

impl std::error::Error for DifferentDefinitions {}

/// The difference of two rates, the other group minus the reference group,
/// with its interval at 95%.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Difference {
    /// The difference of the two rates.
    pub value: f64,
    /// The lower end of its interval.
    pub lower: f64,
    /// The upper end of its interval.
    pub upper: f64,
}

/// The change of a value from the reference group to the other, given two
/// ways: a skewed value can read as cheaper by its medians and dearer by its
/// means, so a reader sees both, each named.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ValueChange {
    /// The median of the other group over the median of the reference
    /// group; `None` while a group has no value, or when the reference
    /// median is 0.
    pub(crate) ratio_of_medians: Option<f64>,
    /// The change of the mean, in percent: the mean of the other group over
    /// the mean of the reference group, less 1, times 100; `None` while a
    /// group has no value, or when the reference mean is 0.
    pub(crate) change_of_mean: Option<f64>,
}

impl ValueChange {
    /// The change between the values of the two groups. The one place both
    /// figures are computed.
    #[must_use]
    pub(crate) fn of(reference: &[f64], other: &[f64]) -> Self {
        let ratio_of_medians = match (median(reference), median(other)) {
            (Some(below), Some(above)) if below > 0.0 => Some(above / below),
            _ => None,
        };
        let change_of_mean = match (mean(reference), mean(other)) {
            (Some(below), Some(above)) if below > 0.0 => Some((above / below - 1.0) * 100.0),
            _ => None,
        };
        Self {
            ratio_of_medians,
            change_of_mean,
        }
    }
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// Two groups of one definition, side by side.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    key: SeriesKey,
    reference: RateEstimate,
    other: RateEstimate,
    difference: Option<Difference>,
    cost: Option<ValueChange>,
}

impl Comparison {
    /// Compares two series of a rate.
    ///
    /// # Errors
    ///
    /// The series are not of the same metric, version and lens.
    pub fn new(
        reference: &Series<Verdict>,
        other: &Series<Verdict>,
    ) -> Result<Self, DifferentDefinitions> {
        if reference.key() != other.key() {
            return Err(DifferentDefinitions {
                reference: Box::new(reference.key().clone()),
                other: Box::new(other.key().clone()),
            });
        }
        let reference_estimate = RateEstimate::of(reference);
        let other_estimate = RateEstimate::of(other);
        Ok(Self {
            key: reference.key().clone(),
            difference: difference(&reference_estimate, &other_estimate),
            reference: reference_estimate,
            other: other_estimate,
            cost: None,
        })
    }

    /// This comparison, with the change of the two groups' values of one
    /// value metric: the ratio of the medians ([`Comparison::cost_ratio`])
    /// and the change of the mean ([`Comparison::cost_mean_change`]). Series
    /// of different definitions give no change.
    #[must_use]
    pub fn with_costs(mut self, reference: &Series<Amount>, other: &Series<Amount>) -> Self {
        self.cost = (reference.key() == other.key())
            .then(|| ValueChange::of(&values_of(reference), &values_of(other)));
        self
    }

    /// The ratio of the median costs, the other group over the reference
    /// group; `None` when no costs were given, while a group has none
    /// counted, or when the reference median is 0.
    #[must_use]
    pub fn cost_ratio(&self) -> Option<f64> {
        self.cost.and_then(|change| change.ratio_of_medians)
    }

    /// The change of the mean cost, in percent, from the reference group to
    /// the other; `None` when no costs were given, while a group has none
    /// counted, or when the reference mean is 0.
    #[must_use]
    pub fn cost_mean_change(&self) -> Option<f64> {
        self.cost.and_then(|change| change.change_of_mean)
    }

    /// What both series are of.
    #[must_use]
    pub fn key(&self) -> &SeriesKey {
        &self.key
    }

    /// The estimate of the reference group.
    #[must_use]
    pub fn reference(&self) -> &RateEstimate {
        &self.reference
    }

    /// The estimate of the other group.
    #[must_use]
    pub fn other(&self) -> &RateEstimate {
        &self.other
    }

    /// The difference, the other group minus the reference group; `None`
    /// while a group has nothing counted.
    #[must_use]
    pub fn difference(&self) -> Option<Difference> {
        self.difference
    }
}

fn difference(reference: &RateEstimate, other: &RateEstimate) -> Option<Difference> {
    let (p1, i1) = (other.rate?, other.interval?);
    let (p2, i2) = (reference.rate?, reference.interval?);
    let value = p1 - p2;
    Some(Difference {
        value,
        lower: value - ((p1 - i1.lower).powi(2) + (i2.upper - p2).powi(2)).sqrt(),
        upper: value + ((p2 - i2.lower).powi(2) + (i1.upper - p1).powi(2)).sqrt(),
    })
}

/// The values of a series of a value, in its order.
fn values_of(series: &Series<Amount>) -> Vec<f64> {
    series
        .points()
        .iter()
        .map(|point| point.value.get())
        .collect()
}

checked_text!(
    /// The name of an experiment.
    ExperimentName,
    "an experiment name"
);

/// What is wrong with the declaration of an experiment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentError {
    /// The two groups have the same value of the condition.
    SameGroups,
    /// The count needed is 0.
    NoCount,
    /// The comparison to judge is of another metric than the experiment's.
    OtherMetric,
}

impl fmt::Display for ExperimentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SameGroups => "the two groups of an experiment must differ",
            Self::NoCount => "the count an experiment needs must be at least 1",
            Self::OtherMetric => "an experiment judges a comparison of its own metric only",
        })
    }
}

impl std::error::Error for ExperimentError {}

/// A hypothesis declared before the work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Experiment {
    name: ExperimentName,
    condition: ConditionKey,
    reference: String,
    other: String,
    metric: MetricId,
    needed: u64,
    cost: Option<MetricId>,
}

impl Experiment {
    /// Declares an experiment: the condition that splits the groups, the
    /// value of the reference group and of the other group, the metric, and
    /// the count each group needs.
    ///
    /// # Errors
    ///
    /// The two groups are the same, or the count is 0.
    pub fn new(
        name: ExperimentName,
        condition: ConditionKey,
        reference: impl Into<String>,
        other: impl Into<String>,
        metric: MetricId,
        needed: u64,
    ) -> Result<Self, ExperimentError> {
        let (reference, other) = (reference.into(), other.into());
        if reference == other {
            return Err(ExperimentError::SameGroups);
        }
        if needed == 0 {
            return Err(ExperimentError::NoCount);
        }
        Ok(Self {
            name,
            condition,
            reference,
            other,
            metric,
            needed,
            cost: None,
        })
    }

    /// This experiment, with the value metric whose ratio between the groups
    /// is shown beside the difference.
    #[must_use]
    pub fn with_cost(mut self, cost: MetricId) -> Self {
        self.cost = Some(cost);
        self
    }

    /// The value metric whose ratio is shown beside the difference, when the
    /// experiment names one.
    #[must_use]
    pub fn cost(&self) -> Option<&MetricId> {
        self.cost.as_ref()
    }

    /// The name.
    #[must_use]
    pub fn name(&self) -> &ExperimentName {
        &self.name
    }

    /// The condition that splits the groups.
    #[must_use]
    pub fn condition(&self) -> &ConditionKey {
        &self.condition
    }

    /// The value of the condition in the reference group.
    #[must_use]
    pub fn reference(&self) -> &str {
        &self.reference
    }

    /// The value of the condition in the other group.
    #[must_use]
    pub fn other(&self) -> &str {
        &self.other
    }

    /// The metric the hypothesis is about.
    #[must_use]
    pub fn metric(&self) -> &MetricId {
        &self.metric
    }

    /// The count each group needs before a verdict.
    #[must_use]
    pub fn needed(&self) -> u64 {
        self.needed
    }

    /// Judges a comparison of this experiment's groups: no verdict until both
    /// groups have reached the count declared.
    ///
    /// # Errors
    ///
    /// The comparison is of another metric than the experiment's.
    pub fn judge(&self, comparison: &Comparison) -> Result<ExperimentState, ExperimentError> {
        if comparison.key().metric != self.metric {
            return Err(ExperimentError::OtherMetric);
        }
        let missing_reference = self.needed.saturating_sub(comparison.reference().total);
        let missing_other = self.needed.saturating_sub(comparison.other().total);
        if missing_reference > 0 || missing_other > 0 {
            return Ok(ExperimentState::Collecting {
                missing_reference,
                missing_other,
            });
        }
        Ok(ExperimentState::Judged(match comparison.difference() {
            Some(difference) if difference.lower > 0.0 => Outcome::Effect,
            Some(difference) if difference.upper < 0.0 => Outcome::Opposite,
            _ => Outcome::NoEffect,
        }))
    }
}

/// The verdict of an experiment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The rate of the other group is above the reference group's: the whole
    /// interval of the difference is above 0.
    Effect,
    /// The interval of the difference holds 0.
    NoEffect,
    /// The rate of the other group is below the reference group's: the whole
    /// interval of the difference is below 0.
    Opposite,
}

/// Where an experiment stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExperimentState {
    /// A group has not reached its count: no verdict.
    Collecting {
        /// Units the reference group still needs.
        missing_reference: u64,
        /// Units the other group still needs.
        missing_other: u64,
    },
    /// Both groups reached their count.
    Judged(Outcome),
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::metric::MetricSeries;
    use crate::domain::metric::tests::{cost_series, rate_metric, rate_series, records_of};
    use crate::domain::slice::Slice;

    fn group(good: usize, total: usize) -> Series<Verdict> {
        let verdicts: Vec<bool> = (0..total).map(|index| index < good).collect();
        rate_series(&verdicts)
    }

    fn experiment(needed: u64) -> Experiment {
        Experiment::new(
            ExperimentName::new("prompt").unwrap(),
            ConditionKey::new("group").unwrap(),
            "control",
            "treatment",
            MetricId::new("pass").unwrap(),
            needed,
        )
        .unwrap()
    }

    #[test]
    fn the_difference_matches_published_values() {
        // Newcombe (1998), 873-890: 56/70 against 48/80 gives 0.0524 to 0.3339.
        let comparison = Comparison::new(&group(48, 80), &group(56, 70)).unwrap();
        let difference = comparison.difference().unwrap();
        assert!((difference.value - 0.2).abs() < 1e-9);
        assert!(
            (difference.lower - 0.0524).abs() < 5e-4,
            "{}",
            difference.lower
        );
        assert!(
            (difference.upper - 0.3339).abs() < 5e-4,
            "{}",
            difference.upper
        );
    }

    #[test]
    fn series_of_different_definitions_cannot_be_compared() {
        let records = records_of(&[true, false]);
        let MetricSeries::Rate(one) = rate_metric("pass").series(&records, &Slice::whole()) else {
            panic!("a rate series");
        };
        let MetricSeries::Rate(other) = rate_metric("merged").series(&records, &Slice::whole())
        else {
            panic!("a rate series");
        };
        assert!(Comparison::new(&one, &other).is_err());
    }

    #[test]
    fn no_verdict_below_the_declared_count() {
        let comparison = Comparison::new(&group(48, 80), &group(56, 70)).unwrap();
        assert_eq!(
            experiment(75).judge(&comparison),
            Ok(ExperimentState::Collecting {
                missing_reference: 0,
                missing_other: 5
            })
        );
    }

    #[test]
    fn an_experiment_judges_a_comparison_of_its_own_metric_only() {
        let records = records_of(&[true, false]);
        let other = rate_metric("merged")
            .rate_series(&records, &Slice::whole())
            .unwrap();
        let comparison = Comparison::new(&other, &other).unwrap();
        assert_eq!(
            experiment(1).judge(&comparison),
            Err(ExperimentError::OtherMetric)
        );
    }

    #[test]
    fn the_verdict_is_read_from_the_interval_of_the_difference() {
        let better = Comparison::new(&group(48, 80), &group(56, 70)).unwrap();
        assert_eq!(
            experiment(70).judge(&better),
            Ok(ExperimentState::Judged(Outcome::Effect))
        );
        let worse = Comparison::new(&group(56, 70), &group(48, 80)).unwrap();
        assert_eq!(
            experiment(70).judge(&worse),
            Ok(ExperimentState::Judged(Outcome::Opposite))
        );
        let same = Comparison::new(&group(40, 80), &group(41, 80)).unwrap();
        assert_eq!(
            experiment(80).judge(&same),
            Ok(ExperimentState::Judged(Outcome::NoEffect))
        );
    }

    #[test]
    fn an_experiment_refuses_equal_groups_and_a_count_of_0() {
        let declare = |other: &str, needed| {
            Experiment::new(
                ExperimentName::new("prompt").unwrap(),
                ConditionKey::new("group").unwrap(),
                "control",
                other,
                MetricId::new("pass").unwrap(),
                needed,
            )
        };
        assert_eq!(declare("control", 10), Err(ExperimentError::SameGroups));
        assert_eq!(declare("treatment", 0), Err(ExperimentError::NoCount));
    }

    #[test]
    fn the_ratio_of_two_values_is_of_their_medians() {
        let comparison = Comparison::new(&group(1, 2), &group(1, 2)).unwrap();
        let ratio = comparison
            .clone()
            .with_costs(
                &cost_series(&[1.0, 2.0, 3.0]),
                &cost_series(&[3.0, 4.0, 5.0]),
            )
            .cost_ratio();
        assert_eq!(ratio, Some(2.0));
        let none = comparison
            .clone()
            .with_costs(&cost_series(&[]), &cost_series(&[1.0]));
        assert_eq!((none.cost_ratio(), none.cost_mean_change()), (None, None));
        assert_eq!(comparison.cost_mean_change(), None);
    }

    #[test]
    fn a_change_of_a_value_gives_the_ratio_of_medians_and_the_change_of_the_mean() {
        // The medians fall (2 to 1.5) while the mean rises (2 to 3.5): the
        // same two groups read as cheaper by one and dearer by the other.
        let change = ValueChange::of(&[1.0, 2.0, 3.0], &[1.0, 1.0, 2.0, 10.0]);
        assert_eq!(change.ratio_of_medians, Some(0.75));
        let mean = change.change_of_mean.unwrap();
        assert!((mean - 75.0).abs() < 1e-9, "{mean}");
        let zero = ValueChange::of(&[0.0, 0.0], &[1.0]);
        assert_eq!((zero.ratio_of_medians, zero.change_of_mean), (None, None));
        let comparison = Comparison::new(&group(1, 2), &group(1, 2))
            .unwrap()
            .with_costs(
                &cost_series(&[1.0, 2.0, 3.0]),
                &cost_series(&[1.0, 1.0, 2.0, 10.0]),
            );
        assert_eq!(comparison.cost_ratio(), Some(0.75));
        assert!((comparison.cost_mean_change().unwrap() - 75.0).abs() < 1e-9);
    }
}
