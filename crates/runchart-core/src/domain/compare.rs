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
//!   analyses that show the change of a value call it too;
//! - the change of a value is read over the units of each group that have
//!   both a verdict of the rate and the value ([`CostUnits`] says how many);
//!   the units are matched by `WithBoth::of`, internal to the crate, which
//!   the analyses `utility` and `bootstrap-change` call too, so the same two
//!   groups give the same change in `compare` and in those analyses.
//!
//! ```text
//! values of the reference group ─┐
//!                                ├─► ValueChange: median other / median reference
//! values of the other group ─────┘                (mean other / mean reference - 1) x 100
//! ```
//!
//! # Units left out for want of the value
//!
//! A reading over the units with both leaves out the units judged that do
//! not carry the value. When those are the bad ones (a call that was refused
//! never ran, so nothing was spent on it), the group reads all good over the
//! units with both, and a comparison over them answers a question nobody
//! asked. [`LeftOutRule`] is the one rule that says when the units left out
//! change what a group reads; `compare` (its cost lines) and the analyses
//! `utility` and `bootstrap-change` all ask it. For each group:
//!
//! ```text
//! left out       units judged that carry no value      (Coverage::left_out)
//! bad among them                                       (Coverage::left_out_bad)
//! EveryBadLeftOut  the group has a bad unit judged, and every one was left out
//! RateShifted      |rate over the units with both - rate over every unit judged| > margin
//! ```
//!
//! The margin is in proportion (0.05 is five points), [`DEFAULT_LEFT_OUT_MARGIN`]
//! unless declared, and read to a millionth; `utility` and
//! `bootstrap-change` take it as the parameter `left_out_margin`, `compare`
//! reads its cost with the default. "More than the margin" is decided on
//! the counts, in whole numbers ([`LeftOutRule`]), so a shift of exactly the
//! margin is not a problem. The counts are a [`Coverage`], which holds
//! together by construction.
//! A group with a problem makes the evidence of a method not enough: the
//! figures are given with the reason, and there is no conclusion. In
//! `compare` the cost lines carry the reason.
//!
//! # Groups that came one after the other
//!
//! An experiment supports a claim about cause because its groups were
//! assigned. Groups whose units do not overlap in time at all were not: one
//! came after the other, and whatever else changed between the two periods
//! is in the difference. [`Experiment::assignment`] reads the time range of
//! each group (the moments of the units' latest trials, the moment a slice
//! reads) and gives [`Assignment::ApartInTime`] when the ranges are
//! disjoint; such an experiment is reported with its figures and without a
//! verdict, as groups split after the fact are. A condition that is itself a
//! period of time (a derived key) is refused at reading the definitions
//! ([`crate::domain::definitions`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::estimate::{RateEstimate, median};
use super::fact::{Amount, ConditionKey, UnitId, Verdict, checked_text};
use super::metric::{MetricId, Series, SeriesKey};
use super::period::TimeRange;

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

/// A group read over its units that have both a verdict of the rate and the
/// value: the points of the two series matched by their unit.
///
/// Matching by the id of the unit is exact: a [`Series`] holds one point a
/// unit by construction. Its points are private and are made only by the
/// metric that computes it, from a map keyed by the unit, with at most one
/// point for each key ([`Metric::series`](crate::domain::metric::Metric::series)).
/// So no unit is counted twice on either side, and a verdict and a value
/// that share a unit id are of the same unit.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WithBoth {
    /// Units judged.
    pub(crate) judged: u64,
    /// Units carrying the value.
    pub(crate) carrying: u64,
    /// Units with both.
    pub(crate) with_both: u64,
    /// Units with both judged good.
    pub(crate) good: u64,
    /// The values of the units with both, in the order of the value's series.
    pub(crate) values: Vec<f64>,
    /// What the units with both cover of the units judged.
    pub(crate) coverage: Coverage,
}

impl WithBoth {
    /// Matches a series of verdicts and a series of values by their unit:
    /// the one place this is done, for `compare` and for the analyses that
    /// set a rate beside a value.
    #[must_use]
    pub(crate) fn of(rate: &Series<Verdict>, value: &Series<Amount>) -> Self {
        let verdicts: BTreeMap<&UnitId, Verdict> = rate
            .points()
            .iter()
            .map(|point| (&point.unit, point.value))
            .collect();
        let mut matched = Self {
            judged: rate.points().len() as u64,
            carrying: value.points().len() as u64,
            with_both: 0,
            good: 0,
            values: Vec::new(),
            coverage: Coverage::default(),
        };
        let mut carrying: BTreeSet<&UnitId> = BTreeSet::new();
        for point in value.points() {
            if let Some(verdict) = verdicts.get(&point.unit) {
                matched.with_both += 1;
                if *verdict == Verdict::Good {
                    matched.good += 1;
                }
                matched.values.push(point.value.get());
                carrying.insert(&point.unit);
            }
        }
        let bad = verdicts.values().filter(|v| **v == Verdict::Bad).count() as u64;
        let left_out_bad = verdicts
            .iter()
            .filter(|(unit, verdict)| **verdict == Verdict::Bad && !carrying.contains(*unit))
            .count() as u64;
        // Counted from one map of verdicts: every count below holds.
        matched.coverage = Coverage {
            judged: matched.judged,
            bad,
            with_both: matched.with_both,
            good_with_both: matched.good,
            left_out_bad,
        };
        matched
    }
}

/// What the units with both a verdict and a value cover of the units a group
/// judged: the counts [`LeftOutRule`] reads.
///
/// The counts hold together: the units bad, with both, and left out are
/// among the units judged, the good ones with both among the units with
/// both, the bad ones left out among the bad ones and among the units left
/// out, and the units with both are their good ones and the bad ones not
/// left out. Made only by `WithBoth::of`, which counts the units, and by
/// [`Coverage::new`], which checks the counts, so no difference of two of
/// them can go below 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Coverage {
    judged: u64,
    bad: u64,
    with_both: u64,
    good_with_both: u64,
    left_out_bad: u64,
}

/// Counts of a [`Coverage`] that do not hold together; see [`Coverage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverageError;

impl fmt::Display for CoverageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "the counts of the units with both do not hold together: the units bad, with both and left out are among the units judged, and the units with both are their good ones and the bad ones not left out",
        )
    }
}

impl std::error::Error for CoverageError {}

impl Coverage {
    /// The coverage of counts given: units judged, of them bad, units with
    /// both, of them good, and bad units left out.
    ///
    /// # Errors
    ///
    /// The counts do not hold together ([`CoverageError`]).
    pub fn new(
        judged: u64,
        bad: u64,
        with_both: u64,
        good_with_both: u64,
        left_out_bad: u64,
    ) -> Result<Self, CoverageError> {
        let holds = bad <= judged
            && with_both <= judged
            && good_with_both <= with_both
            && left_out_bad <= bad
            && left_out_bad <= judged - with_both
            && good_with_both.checked_add(bad - left_out_bad) == Some(with_both);
        if holds {
            Ok(Self {
                judged,
                bad,
                with_both,
                good_with_both,
                left_out_bad,
            })
        } else {
            Err(CoverageError)
        }
    }

    /// Units judged.
    #[must_use]
    pub fn judged(&self) -> u64 {
        self.judged
    }

    /// Of them, units judged bad.
    #[must_use]
    pub fn bad(&self) -> u64 {
        self.bad
    }

    /// Units with both a verdict and the value.
    #[must_use]
    pub fn with_both(&self) -> u64 {
        self.with_both
    }

    /// Of them, units judged good.
    #[must_use]
    pub fn good_with_both(&self) -> u64 {
        self.good_with_both
    }

    /// Units judged bad that carry no value: left out of every figure read
    /// over the units with both.
    #[must_use]
    pub fn left_out_bad(&self) -> u64 {
        self.left_out_bad
    }

    /// Units judged that carry no value: left out of every figure read over
    /// the units with both.
    #[must_use]
    pub fn left_out(&self) -> u64 {
        self.judged.saturating_sub(self.with_both)
    }

    /// Units judged good: never below 0, the bad ones being among them.
    fn good(&self) -> u64 {
        self.judged.saturating_sub(self.bad)
    }
}

/// The margin of [`LeftOutRule`] when none is declared: five points.
pub const DEFAULT_LEFT_OUT_MARGIN: f64 = 0.05;

/// The parts a margin is counted in: a margin is read to a millionth, so
/// that the rule compares whole numbers.
const MARGIN_PARTS: u64 = 1_000_000;

/// A margin refused: not a number from 0 to below 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarginError {
    /// The margin given.
    pub margin: f64,
}

impl fmt::Display for MarginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the margin of the units left out is a proportion from 0 to below 1, not {}",
            self.margin
        )
    }
}

impl std::error::Error for MarginError {}

/// What the units left out for want of the value do to a group.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LeftOutProblem {
    /// The group has bad units judged and every one of them carries no
    /// value: over the units with both it reads all good.
    EveryBadLeftOut {
        /// The bad units judged, all left out.
        bad: u64,
    },
    /// The rate over the units with both is more than the margin from the
    /// rate over every unit judged.
    RateShifted {
        /// The rate over every unit judged.
        judged_rate: f64,
        /// The rate over the units with both.
        with_both_rate: f64,
        /// The margin it passed.
        margin: f64,
    },
}

impl LeftOutProblem {
    /// The problem in words, for the group named.
    #[must_use]
    pub fn words(&self, group: &str) -> String {
        match self {
            Self::EveryBadLeftOut { bad } => format!(
                "every bad unit of the group {group} ({bad}) carries no value and is left out, so the group reads all good over the units with both"
            ),
            Self::RateShifted {
                judged_rate,
                with_both_rate,
                margin,
            } => format!(
                "the units left out of the group {group} move its rate from {judged_rate:.3} over every unit judged to {with_both_rate:.3} over the units with both, more than the margin {margin}"
            ),
        }
    }
}

/// The rule that says whether the units a reading over the units with both
/// leaves out change what a group reads: the one place it is decided, for
/// `compare` and for the analyses that read a rate beside a value.
///
/// "More than the margin" is decided in whole numbers, not in floating
/// point, so a shift of exactly the margin is not a problem: with `J` units
/// judged of which `B` bad, `W` units with both of which `G` good, and the
/// margin read to a millionth as `M / 1 000 000`,
///
/// ```text
/// |G/W - (J-B)/J| > M/1e6   <=>   |G J - (J-B) W| x 1e6 > M x W x J
/// ```
///
/// (0.75 - 0.7 is `0.05000000000000004` in floating point, past a margin
/// of 0.05; counted, 15/20 against 7/10 is `|7 x 20 - 15 x 10| x 1e6 = 1e7`
/// against `50 000 x 10 x 20 = 1e7`: not past it.)
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LeftOutRule {
    margin: f64,
    /// The margin in millionths: `round(margin x 1 000 000)`.
    parts: u64,
}

impl Default for LeftOutRule {
    fn default() -> Self {
        Self::of_margin(DEFAULT_LEFT_OUT_MARGIN)
    }
}

impl LeftOutRule {
    /// The rule with a margin, in proportion, read to a millionth.
    ///
    /// # Errors
    ///
    /// The margin is not a number from 0 to below 1.
    pub fn new(margin: f64) -> Result<Self, MarginError> {
        if (0.0..1.0).contains(&margin) {
            Ok(Self::of_margin(margin))
        } else {
            Err(MarginError { margin })
        }
    }

    /// The rule of a margin from 0 to below 1.
    fn of_margin(margin: f64) -> Self {
        Self {
            margin,
            parts: (margin * MARGIN_PARTS as f64).round() as u64,
        }
    }

    /// The margin.
    #[must_use]
    pub fn margin(self) -> f64 {
        self.margin
    }

    /// What the units left out do to a group; `None` when they change
    /// nothing the rule watches, or when no unit has both (a reading with
    /// no value is refused on its own).
    #[must_use]
    pub fn judge(self, coverage: &Coverage) -> Option<LeftOutProblem> {
        if coverage.with_both == 0 || coverage.judged == 0 {
            return None;
        }
        if coverage.bad > 0 && coverage.left_out_bad == coverage.bad {
            return Some(LeftOutProblem::EveryBadLeftOut { bad: coverage.bad });
        }
        let (judged, with_both) = (u128::from(coverage.judged), u128::from(coverage.with_both));
        let good = u128::from(coverage.good());
        let good_with_both = u128::from(coverage.good_with_both);
        // |G J - (J-B) W|, with no subtraction that can go below 0.
        let (one, other) = (good_with_both * judged, good * with_both);
        let apart = one.max(other) - one.min(other);
        let allowed = u128::from(self.parts)
            .saturating_mul(with_both)
            .saturating_mul(judged);
        let past = apart.saturating_mul(u128::from(MARGIN_PARTS)) > allowed;
        past.then_some(LeftOutProblem::RateShifted {
            judged_rate: good as f64 / judged as f64,
            with_both_rate: good_with_both as f64 / with_both as f64,
            margin: self.margin,
        })
    }
}

/// How many units of a group the change of the cost rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CostUnits {
    /// Units of the group judged by the rate.
    pub judged: u64,
    /// Units of the group carrying the cost.
    pub carrying: u64,
    /// Units with both a verdict and the cost: the units the change rests on.
    pub with_both: u64,
    /// Units judged that carry no cost: left out of the change.
    pub left_out: u64,
    /// Of the units left out, those judged bad.
    pub left_out_bad: u64,
}

impl CostUnits {
    fn of(matched: &WithBoth) -> Self {
        Self {
            judged: matched.judged,
            carrying: matched.carrying,
            with_both: matched.with_both,
            left_out: matched.coverage.left_out(),
            left_out_bad: matched.coverage.left_out_bad(),
        }
    }
}

/// The change of the cost between two groups, with the units of each it
/// rests on and what the rule of the units left out says of each.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CostChange {
    change: ValueChange,
    reference: CostUnits,
    other: CostUnits,
    reference_problem: Option<LeftOutProblem>,
    other_problem: Option<LeftOutProblem>,
}

/// Two groups of one definition, side by side.
#[derive(Debug, Clone, PartialEq)]
pub struct Comparison {
    key: SeriesKey,
    reference: RateEstimate,
    other: RateEstimate,
    difference: Option<Difference>,
    cost: Option<CostChange>,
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
    /// and the change of the mean ([`Comparison::cost_mean_change`]), read
    /// over the units of each group that have both a verdict of the rate and
    /// the value, as the analyses `utility` and `bootstrap-change` read them;
    /// how many units that is, is [`Comparison::cost_units`].
    ///
    /// `rates` are the two series of the rate the comparison was made of, and
    /// `costs` the two series of the value, each `(reference, other)`; the
    /// comparison keeps none of them, only the figures. Two value series of
    /// different definitions, or a rate series of another definition than
    /// the comparison's, give no change.
    #[must_use]
    pub fn with_costs(
        mut self,
        rates: (&Series<Verdict>, &Series<Verdict>),
        costs: (&Series<Amount>, &Series<Amount>),
    ) -> Self {
        let (reference_rate, other_rate) = rates;
        let (reference, other) = costs;
        let same = reference.key() == other.key()
            && *reference_rate.key() == self.key
            && *other_rate.key() == self.key;
        let rule = LeftOutRule::default();
        self.cost = same.then(|| {
            let reference = WithBoth::of(reference_rate, reference);
            let other = WithBoth::of(other_rate, other);
            CostChange {
                change: ValueChange::of(&reference.values, &other.values),
                reference: CostUnits::of(&reference),
                other: CostUnits::of(&other),
                reference_problem: rule.judge(&reference.coverage),
                other_problem: rule.judge(&other.coverage),
            }
        });
        self
    }

    /// What the rule of the units left out ([`LeftOutRule`], with its
    /// default margin) says of the reference group and of the other group
    /// over the units with both a verdict and the cost; `None` when no costs
    /// were given. A group with a problem makes the change of the cost
    /// answer another question than the one asked: the view prints the
    /// reason with the cost lines.
    #[must_use]
    pub fn cost_problems(&self) -> Option<(Option<LeftOutProblem>, Option<LeftOutProblem>)> {
        self.cost
            .map(|cost| (cost.reference_problem, cost.other_problem))
    }

    /// The ratio of the median costs, the other group over the reference
    /// group, over the units with both; `None` when no costs were given,
    /// while a group has no unit with both, or when the reference median is
    /// 0.
    #[must_use]
    pub fn cost_ratio(&self) -> Option<f64> {
        self.cost.and_then(|cost| cost.change.ratio_of_medians)
    }

    /// The change of the mean cost, in percent, from the reference group to
    /// the other, over the units with both; `None` when no costs were given,
    /// while a group has no unit with both, or when the reference mean is 0.
    #[must_use]
    pub fn cost_mean_change(&self) -> Option<f64> {
        self.cost.and_then(|cost| cost.change.change_of_mean)
    }

    /// The units of the reference group and of the other group the change
    /// of the cost rests on; `None` when no costs were given.
    #[must_use]
    pub fn cost_units(&self) -> Option<(CostUnits, CostUnits)> {
        self.cost.map(|cost| (cost.reference, cost.other))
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

    /// Whether the groups can be read as assigned, from the time range of
    /// each (the moments of its units' latest trials): two ranges that do
    /// not overlap at all are of groups that came one after the other. A
    /// group with no unit has no range and changes nothing: such a
    /// comparison is still collecting.
    #[must_use]
    pub fn assignment(&self, reference: Option<TimeRange>, other: Option<TimeRange>) -> Assignment {
        match (reference, other) {
            (Some(reference), Some(other)) if !reference.overlaps(other) => {
                Assignment::ApartInTime { reference, other }
            }
            _ => Assignment::Assigned,
        }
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

/// How the groups of an experiment can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assignment {
    /// As assigned by the experiment: the groups overlap in time, or a group
    /// has no unit yet.
    Assigned,
    /// The groups do not overlap in time at all: one came after the other,
    /// and the experiment is read as groups split after the fact, with
    /// figures and no verdict.
    ApartInTime {
        /// The time range of the reference group.
        reference: TimeRange,
        /// The time range of the other group.
        other: TimeRange,
    },
}

/// The note of an experiment whose groups do not overlap in time.
pub const APART_IN_TIME: &str = "the two groups do not overlap in time: one came after the other, so everything else that changed between the two periods is in the difference; the figures are given without a verdict, as for groups split after the fact";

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
    fn the_cost_is_read_over_the_units_with_both_a_verdict_and_the_cost() {
        // Two units judged in each group (u0000, u0001). The reference group
        // has three more units with a cost and no verdict (u0002 to u0004),
        // costing 100 each: over every unit with a cost its median would be
        // 100 and its mean 60.4; over the units with both, 1 and 1.
        let rate = group(1, 2);
        let comparison = Comparison::new(&rate, &rate).unwrap().with_costs(
            (&rate, &rate),
            (
                &cost_series(&[1.0, 1.0, 100.0, 100.0, 100.0]),
                &cost_series(&[2.0, 2.0]),
            ),
        );
        assert_eq!(comparison.cost_ratio(), Some(2.0));
        assert!((comparison.cost_mean_change().unwrap() - 100.0).abs() < 1e-9);
        let (reference, other) = comparison.cost_units().unwrap();
        assert_eq!(
            reference,
            CostUnits {
                judged: 2,
                carrying: 5,
                with_both: 2,
                left_out: 0,
                left_out_bad: 0,
            }
        );
        assert_eq!((other.judged, other.carrying, other.with_both), (2, 2, 2));
        assert_eq!(
            Comparison::new(&group(1, 2), &group(1, 2))
                .unwrap()
                .cost_units(),
            None
        );
    }

    #[test]
    fn the_ratio_of_two_values_is_of_their_medians() {
        let rate = group(1, 3);
        let comparison = Comparison::new(&rate, &rate).unwrap();
        let ratio = comparison
            .clone()
            .with_costs(
                (&rate, &rate),
                (
                    &cost_series(&[1.0, 2.0, 3.0]),
                    &cost_series(&[3.0, 4.0, 5.0]),
                ),
            )
            .cost_ratio();
        assert_eq!(ratio, Some(2.0));
        let none = comparison
            .clone()
            .with_costs((&rate, &rate), (&cost_series(&[]), &cost_series(&[1.0])));
        assert_eq!((none.cost_ratio(), none.cost_mean_change()), (None, None));
        assert_eq!(comparison.cost_mean_change(), None);
    }

    #[test]
    fn the_units_left_out_are_counted_and_every_bad_one_left_out_is_a_problem() {
        // Ten units judged, the first eight good; only the eight good ones
        // carry a cost: both bad units are left out.
        let rate = group(8, 10);
        let costs = cost_series(&[1.0; 8]);
        let matched = WithBoth::of(&rate, &costs);
        let coverage = matched.coverage;
        assert_eq!(
            (coverage.left_out(), coverage.left_out_bad(), coverage.bad()),
            (2, 2, 2)
        );
        assert_eq!(
            LeftOutRule::default().judge(&coverage),
            Some(LeftOutProblem::EveryBadLeftOut { bad: 2 })
        );
        let comparison = Comparison::new(&rate, &rate)
            .unwrap()
            .with_costs((&rate, &rate), (&costs, &costs));
        let (reference, _) = comparison.cost_units().unwrap();
        assert_eq!((reference.left_out, reference.left_out_bad), (2, 2));
        let (problem, _) = comparison.cost_problems().unwrap();
        assert!(matches!(
            problem,
            Some(LeftOutProblem::EveryBadLeftOut { bad: 2 })
        ));
    }

    #[test]
    fn units_left_out_evenly_change_nothing_and_a_shift_past_the_margin_is_a_problem() {
        // 100 units judged, 20 bad; half of them carry the value, and the
        // half left out holds as many bad units as the half kept (10 each).
        let coverage = Coverage::new(100, 20, 50, 40, 10).unwrap();
        // 0.8 over every unit and 0.8 over the units with both.
        assert_eq!(LeftOutRule::default().judge(&coverage), None);
        let shifted = Coverage::new(100, 20, 50, 46, 16).unwrap();
        // 0.8 against 0.92: 0.12 points apart, past 0.05.
        let Some(LeftOutProblem::RateShifted {
            judged_rate,
            with_both_rate,
            margin,
        }) = LeftOutRule::default().judge(&shifted)
        else {
            panic!("a shift");
        };
        assert!((judged_rate - 0.8).abs() < 1e-12 && (with_both_rate - 0.92).abs() < 1e-12);
        assert_eq!(margin, DEFAULT_LEFT_OUT_MARGIN);
        // A wider margin lets it pass.
        assert_eq!(LeftOutRule::new(0.2).unwrap().judge(&shifted), None);
        assert!(LeftOutRule::new(1.0).is_err());
        assert!(LeftOutRule::new(-0.1).is_err());
        // No unit with both: refused elsewhere, not here.
        let none = Coverage::new(100, 20, 0, 0, 20).unwrap();
        assert_eq!(LeftOutRule::default().judge(&none), None);
    }

    #[test]
    fn a_shift_of_exactly_the_margin_is_not_a_problem() {
        // 20 units judged, 5 bad: 15/20 = 0.75. 10 with both, 7 good: 0.7
        // (the 3 bad with both and the 2 left out make the 5). In floating
        // point 0.75 - 0.7 is 0.05000000000000004, past 0.05; counted it is
        // exactly the margin, and not more.
        let coverage = Coverage::new(20, 5, 10, 7, 2).unwrap();
        assert_eq!(LeftOutRule::default().judge(&coverage), None);
        // 0.8 against 0.75 is exactly the margin again; 0.9 is past it.
        let at = Coverage::new(20, 5, 10, 8, 3).unwrap();
        assert_eq!(LeftOutRule::default().judge(&at), None);
        let past = Coverage::new(20, 5, 10, 9, 4).unwrap();
        assert!(matches!(
            LeftOutRule::default().judge(&past),
            Some(LeftOutProblem::RateShifted { .. })
        ));
    }

    #[test]
    fn counts_that_do_not_hold_together_are_no_coverage() {
        // More bad units than units judged: judged - bad would go below 0.
        assert_eq!(Coverage::new(1, 2, 1, 0, 0), Err(CoverageError));
        // More bad units left out than bad units.
        assert_eq!(Coverage::new(10, 2, 5, 5, 3), Err(CoverageError));
        // More units with both than units judged.
        assert_eq!(Coverage::new(10, 2, 11, 9, 0), Err(CoverageError));
        // Units with both that are not their good ones and the bad ones kept.
        assert_eq!(Coverage::new(10, 2, 5, 5, 0), Err(CoverageError));
        // More bad units left out than units left out.
        assert_eq!(Coverage::new(10, 5, 8, 5, 3), Err(CoverageError));
        assert!(Coverage::new(10, 2, 8, 7, 1).is_ok());
    }

    #[test]
    fn groups_that_do_not_overlap_in_time_are_apart_and_overlapping_ones_assigned() {
        let at = crate::domain::fact::Timestamp::from_millis;
        let range = |from: i64, to: i64| TimeRange::of([at(from), at(to)]);
        let declared = experiment(10);
        assert!(matches!(
            declared.assignment(range(0, 10), range(11, 20)),
            Assignment::ApartInTime { .. }
        ));
        assert_eq!(
            declared.assignment(range(0, 10), range(5, 20)),
            Assignment::Assigned
        );
        assert_eq!(
            declared.assignment(None, range(5, 20)),
            Assignment::Assigned
        );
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
        let (reference, other) = (group(1, 3), group(1, 4));
        let comparison = Comparison::new(&reference, &other).unwrap().with_costs(
            (&reference, &other),
            (
                &cost_series(&[1.0, 2.0, 3.0]),
                &cost_series(&[1.0, 1.0, 2.0, 10.0]),
            ),
        );
        assert_eq!(comparison.cost_ratio(), Some(0.75));
        assert!((comparison.cost_mean_change().unwrap() - 75.0).abs() < 1e-9);
    }
}
