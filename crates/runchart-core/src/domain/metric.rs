//! Metric definitions, and the series a definition gives from the records.
//!
//! ```text
//! records ──(selection of the metric, and a slice)──► trials, grouped by unit
//!                                                        │
//!          rate:  the standing judgement of the lens     │  value: the sum over
//!                 for each unit                          │  the unit's trials
//!                                                        ▼
//!                                  series: one point a unit, in order of time,
//!                                          with the counts it rests on
//!
//! rate metric ──(factor_units)──► one FactorUnit a counted unit: its verdict
//!                                 and reason, the conditions of its latest
//!                                 trial, and the sums of its values
//! ```
//!
//! Which trials and units a metric reads over a slice is decided by
//! [`Slice::units`]: a unit is in or out whole by the period and the group of
//! the slice, at its latest trial. The conditions a metric gives for a unit
//! (of a [`FactorUnit`], and beside a value's series) are read at that same
//! trial, so a unit is in the same group for a breakdown, for `report --by`
//! and for a derived key of `--where`, even when the metric's own selection
//! leaves that trial out.
//!
//! A value metric reads the cost, the time, or any named value of a trial
//! ([`ValueOf`]); all three are summed over the unit's trials the same way.
//! It can also count, for each unit, its trials (`@trials`) or the
//! judgements of a lens on it (`@judgements`): a count is a number for every
//! unit and is never absent.
//!
//! ```text
//! judgements of the lens on a unit and on its trials (judgements_by_unit)
//!   ├─► the rule of the metric (Which) ──► the standing judgement
//!   ├─► in order of time, then of input ──► the rounds to the first good one
//!   └─► how many ──────────────────────────► the value @judgements
//! ```
//!
//! Invariants:
//!
//! - a rate counts units of work, one observation each; the trials and the
//!   items inside one unit are never counted as observations;
//! - which judgements of a lens belong to a unit is decided in one function,
//!   for the standing judgement, the rounds ([`Rounds`]) and the count of
//!   judgements alike;
//! - which judgement stands when a unit has several from the lens is the
//!   definition's rule ([`Which`]) and is decided nowhere else; a slice
//!   selecting by judgement reads it with the default rule through the same
//!   function, and so does [`judged_by_both`], the one place the units two
//!   lenses both judged are told from those only one judged;
//! - the same definition and the same records give the same series;
//! - a series cannot be taken apart from its [`Counts`]: the units left out
//!   are counted by reason, and the counts add up to the units selected;
//! - a value absent in one trial of a unit, or not carried by it, leaves the
//!   unit out as an absent value: it is never read as 0. A count is not a
//!   measured value: a unit the lens never judged has 0 judgements.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::analysis::FactorUnit;
use super::estimate::{Baseline, RateEstimate, Standing, ValueSummary};
use super::fact::{
    Amount, Cell, Conditions, Judgement, Lens, Measure, Records, Subject, TextError, Timestamp,
    Trial, TrialId, UnitId, ValueName, Verdict, checked_text,
};
use super::slice::{Slice, SlicedUnit, SlicedUnits, latest_trial};

checked_text!(
    /// The id of a metric.
    MetricId,
    "a metric id"
);

/// The version of a definition. A changed definition gets a new version, so
/// that a changed definition is never taken for a changed process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(u32);

impl Version {
    /// A version; the first is 1.
    #[must_use]
    pub fn new(number: u32) -> Option<Self> {
        (number >= 1).then_some(Self(number))
    }

    /// The number.
    #[must_use]
    pub fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "v{}", self.0)
    }
}

/// Which judgement stands when a unit has several from the lens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Which {
    /// The latest one.
    #[default]
    Last,
    /// The earliest one.
    First,
}

impl Which {
    fn pick<'a>(self, judgements: &[&'a Judgement]) -> Option<&'a Judgement> {
        match self {
            // `max_by_key` keeps the last of equal moments, `min_by_key` the
            // first, so the order of the input breaks a tie the same way.
            Self::Last => judgements.iter().copied().max_by_key(|j| j.at),
            Self::First => judgements.iter().copied().min_by_key(|j| j.at),
        }
    }
}

/// The measured value a value metric reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueOf {
    /// The cost of the unit: the sum over its trials.
    Cost,
    /// The time the unit took: the sum over its trials, in seconds.
    Duration,
    /// A named value of the trials: the sum over the unit's trials.
    Named(ValueName),
    /// The count of the unit's trials the metric and the slice select: a
    /// number for every unit, never absent.
    Trials,
    /// The count of the judgements of a lens on the unit and on its trials:
    /// a number for every unit (0 for a unit the lens never judged), never
    /// absent.
    Judgements(Lens),
}

/// The name of a value refused by [`ValueOf::from_name`]. Fix it in the
/// definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValueOfError {
    /// The name is not a valid value name.
    Text(TextError),
    /// `@judgements` was given without the lens whose judgements it counts.
    NeedsLens,
    /// A lens was given with a value that reads none.
    LensNotRead {
        /// The name of the value.
        name: String,
    },
}

impl fmt::Display for ValueOfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Text(error) => write!(f, "{error}"),
            Self::NeedsLens => f.write_str(
                "\"@judgements\" counts the judgements of one lens: give the lens (\"lens\")",
            ),
            Self::LensNotRead { name } => write!(
                f,
                "a lens is given only with \"@judgements\", and the value is {name:?}"
            ),
        }
    }
}

impl std::error::Error for ValueOfError {}

impl ValueOf {
    /// The name of the value: `cost`, `duration`, `@trials`, `@judgements`
    /// (the lens is not part of the name), or the name of a named value.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Cost => "cost",
            Self::Duration => "duration",
            Self::Named(name) => name.as_str(),
            Self::Trials => "@trials",
            Self::Judgements(_) => "@judgements",
        }
    }

    /// The value of a name, with the lens a count of judgements needs:
    /// `cost` and `duration` are the trial's own values, `@trials` counts the
    /// trials of a unit, `@judgements` with a lens counts that lens's
    /// judgements of it, and any other name is a named value (one starting
    /// with `@` too: only the two exact names of the counts are reserved).
    /// This and [`ValueOf::name`] are the one place the reserved names are
    /// written.
    ///
    /// # Errors
    ///
    /// The name is not a valid value name, is `@judgements` without a lens,
    /// or is another value with a lens.
    pub fn from_name(name: &str, lens: Option<Lens>) -> Result<Self, ValueOfError> {
        let value = match name {
            "cost" => Self::Cost,
            "duration" => Self::Duration,
            "@trials" => Self::Trials,
            "@judgements" => return lens.map(Self::Judgements).ok_or(ValueOfError::NeedsLens),
            other => Self::Named(ValueName::new(other).map_err(ValueOfError::Text)?),
        };
        match lens {
            None => Ok(value),
            Some(_) => Err(ValueOfError::LensNotRead {
                name: name.to_owned(),
            }),
        }
    }

    /// The measure of this value in a trial; `None` when the trial does not
    /// carry it, and for a count, which is of a unit and not of a trial.
    fn measure<'a>(&self, trial: &'a Trial) -> Option<&'a Measure<Amount>> {
        match self {
            Self::Cost => Some(&trial.cost),
            Self::Duration => Some(&trial.duration),
            Self::Named(name) => trial.values.get(name),
            Self::Trials | Self::Judgements(_) => None,
        }
    }
}

/// How many judgements of a lens a unit took to its first good verdict,
/// the judgements in order of their time, then of the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rounds {
    /// The first good verdict is the judgement of this round, counted from 1.
    PassedAt(u64),
    /// No judgement of the lens is good; the unit has had this many.
    NotYet(u64),
}

/// What a metric measures.
#[derive(Debug, Clone, PartialEq)]
pub enum MetricKind {
    /// The proportion of units a lens judged good.
    Rate {
        /// The lens whose judgements are used.
        lens: Lens,
        /// Which judgement stands for a unit.
        standing: Which,
        /// The line the rate is read against.
        baseline: Baseline,
    },
    /// A measured value of each unit.
    Value {
        /// Which value.
        of: ValueOf,
    },
}

/// A metric: a definition with an id and a version.
#[derive(Debug, Clone, PartialEq)]
pub struct Metric {
    /// The id.
    pub id: MetricId,
    /// The version of this definition.
    pub version: Version,
    /// The trials the metric looks at.
    pub selection: Slice,
    /// What it measures.
    pub kind: MetricKind,
}

/// What the points of a series are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Measured {
    /// The verdicts of this lens.
    Rate(Lens),
    /// This value.
    Value(ValueOf),
}

/// What a series is of. Two series are comparable only when this is equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeriesKey {
    /// The metric.
    pub metric: MetricId,
    /// The version of its definition.
    pub version: Version,
    /// What its points are.
    pub measured: Measured,
}

impl fmt::Display for SeriesKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.metric, self.version)
    }
}

/// How many units a series rests on, and how many were left out and why.
/// `counted + no_judgement + absent_value == selected`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    /// Units with a trial the metric and the slice select.
    pub selected: u64,
    /// Units that gave a point.
    pub counted: u64,
    /// Units left out: the lens gave no judgement.
    pub no_judgement: u64,
    /// Units left out: a value of one of its trials is absent.
    pub absent_value: u64,
}

/// The counts of two sets of units that share no unit, such as two groups
/// of a key: each count added, so the sum keeps
/// `counted + no_judgement + absent_value == selected`.
impl std::ops::Add for Counts {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            selected: self.selected + other.selected,
            counted: self.counted + other.counted,
            no_judgement: self.no_judgement + other.no_judgement,
            absent_value: self.absent_value + other.absent_value,
        }
    }
}

/// One point of a series: one unit of work.
#[derive(Debug, Clone, PartialEq)]
pub struct Point<T> {
    /// The unit.
    pub unit: UnitId,
    /// The moment the point is placed at: the standing judgement for a rate,
    /// the unit's last trial for a value.
    pub at: Timestamp,
    /// The value.
    pub value: T,
}

/// A metric applied to the records: one point a unit, in order of time.
#[derive(Debug, Clone, PartialEq)]
pub struct Series<T> {
    key: SeriesKey,
    slice: Slice,
    points: Vec<Point<T>>,
    counts: Counts,
}

impl<T> Series<T> {
    /// What the series is of.
    #[must_use]
    pub fn key(&self) -> &SeriesKey {
        &self.key
    }

    /// The slice it was computed over.
    #[must_use]
    pub fn slice(&self) -> &Slice {
        &self.slice
    }

    /// The points, in order of time.
    #[must_use]
    pub fn points(&self) -> &[Point<T>] {
        &self.points
    }

    /// The counts the series rests on.
    #[must_use]
    pub fn counts(&self) -> Counts {
        self.counts
    }
}

/// A series of either kind.
#[derive(Debug, Clone, PartialEq)]
pub enum MetricSeries {
    /// The series of a rate.
    Rate(Series<Verdict>),
    /// The series of a value.
    Value(Series<Amount>),
}

impl MetricSeries {
    /// What the series is of.
    #[must_use]
    pub fn key(&self) -> &SeriesKey {
        match self {
            Self::Rate(series) => series.key(),
            Self::Value(series) => series.key(),
        }
    }

    /// The counts the series rests on.
    #[must_use]
    pub fn counts(&self) -> Counts {
        match self {
            Self::Rate(series) => series.counts(),
            Self::Value(series) => series.counts(),
        }
    }
}

/// The figure of a metric over a slice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Figure {
    /// A rate with its interval and its standing against the baseline.
    Rate {
        /// The rate and its interval.
        estimate: RateEstimate,
        /// The baseline of the definition.
        baseline: Baseline,
        /// Where the rate stands against it.
        standing: Standing,
    },
    /// A summary of a value.
    Value(ValueSummary),
}

/// A metric's figure with what it is of and the counts it rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Measurement {
    /// What the figure is of.
    pub key: SeriesKey,
    /// The counts it rests on.
    pub counts: Counts,
    /// The figure.
    pub figure: Figure,
}

/// The trials a metric and a slice select, grouped by unit of work.
type Units<'a> = SlicedUnits<'a>;

impl Metric {
    /// Applies the definition to the records, over a slice.
    #[must_use]
    pub fn series(&self, records: &Records, slice: &Slice) -> MetricSeries {
        match &self.kind {
            MetricKind::Rate { lens, standing, .. } => {
                MetricSeries::Rate(self.rate(lens, *standing, records, slice))
            }
            MetricKind::Value { of } => MetricSeries::Value(self.value(of, records, slice)),
        }
    }

    /// The series of a rate; `None` when the metric is a value.
    #[must_use]
    pub fn rate_series(&self, records: &Records, slice: &Slice) -> Option<Series<Verdict>> {
        match &self.kind {
            MetricKind::Rate { lens, standing, .. } => {
                Some(self.rate(lens, *standing, records, slice))
            }
            MetricKind::Value { .. } => None,
        }
    }

    /// The series of a value; `None` when the metric is a rate.
    #[must_use]
    pub fn value_series(&self, records: &Records, slice: &Slice) -> Option<Series<Amount>> {
        match &self.kind {
            MetricKind::Rate { .. } => None,
            MetricKind::Value { of } => Some(self.value(of, records, slice)),
        }
    }

    /// The units of the slices together in a cell where the lens of a rate
    /// judges no unit ([`NeverJudged`]), over the units the series of the
    /// rate reads in each; empty for a value, which reads no lens. One slice
    /// for a series, or the slices of the two groups of a split, which share
    /// no unit: their cells are read together.
    #[must_use]
    pub fn never_judged(&self, records: &Records, slices: &[&Slice]) -> NeverJudged {
        match &self.kind {
            MetricKind::Rate { lens, .. } => {
                let groups: Vec<Units<'_>> = slices
                    .iter()
                    .map(|slice| self.units(records, slice))
                    .collect();
                let groups: Vec<&Units<'_>> = groups.iter().collect();
                never_judged(records, &groups, &[lens])
            }
            MetricKind::Value { .. } => NeverJudged::default(),
        }
    }

    /// The counted units of a rate over a slice, in the order of its series,
    /// with what may explain each verdict, and the counts they rest on;
    /// `None` when the metric is a value.
    ///
    /// For each unit: the verdict and the reason of the standing judgement,
    /// the conditions of the unit's latest trial as the slice decides it
    /// ([`SlicedUnit::latest`](super::slice::SlicedUnit::latest), the trial
    /// its group and period are read at) with the keys derived from its time
    /// (read at the slice's offset), and the sum over
    /// its selected trials of each named value and of the cost and the time
    /// (under the names `cost` and `duration`). A value absent in one of its
    /// trials, or not carried by one, is left out of the unit's values.
    #[must_use]
    pub fn factor_units(
        &self,
        records: &Records,
        slice: &Slice,
    ) -> Option<(Vec<FactorUnit>, Counts)> {
        let MetricKind::Rate { lens, standing, .. } = &self.kind else {
            return None;
        };
        let units = self.units(records, slice);
        let stands = standing_judgements(records, &units, lens, *standing);
        let mut counts = Counts {
            selected: units.len() as u64,
            ..Counts::default()
        };
        let mut factor_units = Vec::new();
        for (unit, sliced) in &units {
            let Some(judgement) = stands.get(unit) else {
                counts.no_judgement += 1;
                continue;
            };
            counts.counted += 1;
            factor_units.push(FactorUnit {
                unit: (*unit).clone(),
                at: judgement.at,
                verdict: judgement.verdict,
                reason: match judgement.verdict {
                    Verdict::Bad => judgement.reason.clone(),
                    Verdict::Good => None,
                },
                conditions: sliced.latest.conditions_with_derived(slice.offset()),
                values: unit_values(&sliced.trials),
            });
        }
        // The order of the series: the moment of the point, then the unit.
        factor_units.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.unit.cmp(&b.unit)));
        Some((factor_units, counts))
    }

    /// For each unit of a rate over a slice that the lens judged, how many
    /// of its judgements it took to the first good one ([`Rounds`]); `None`
    /// when the metric is a value. The judgements are those the standing
    /// judgement is chosen from (of the unit and of every one of its
    /// trials), in order of their time, then of the input; the rule of the
    /// metric (`last`, `first`) does not enter.
    #[must_use]
    pub fn rate_rounds(
        &self,
        records: &Records,
        slice: &Slice,
    ) -> Option<BTreeMap<UnitId, Rounds>> {
        let MetricKind::Rate { lens, .. } = &self.kind else {
            return None;
        };
        let units = self.units(records, slice);
        Some(
            judgements_by_unit(records, &units, lens)
                .into_iter()
                .map(|(unit, judgements)| (unit.clone(), rounds_of(judgements)))
                .collect(),
        )
    }

    /// The latest trial of each unit the metric and the slice select, as the
    /// slice decides it
    /// ([`SlicedUnit::latest`](super::slice::SlicedUnit::latest)): the trial
    /// a unit's group, period and case are read at.
    #[must_use]
    pub fn latest_trials<'a>(
        &self,
        records: &'a Records,
        slice: &Slice,
    ) -> BTreeMap<&'a UnitId, &'a Trial> {
        self.units(records, slice)
            .into_iter()
            .map(|(unit, sliced)| (unit, sliced.latest))
            .collect()
    }

    /// What a series of the metric is of: the key its series carry.
    #[must_use]
    pub fn key(&self) -> SeriesKey {
        SeriesKey {
            metric: self.id.clone(),
            version: self.version,
            measured: match &self.kind {
                MetricKind::Rate { lens, .. } => Measured::Rate(lens.clone()),
                MetricKind::Value { of } => Measured::Value(of.clone()),
            },
        }
    }

    /// The baseline of a rate; `None` when the metric is a value.
    #[must_use]
    pub fn baseline(&self) -> Option<Baseline> {
        match &self.kind {
            MetricKind::Rate { baseline, .. } => Some(*baseline),
            MetricKind::Value { .. } => None,
        }
    }

    /// The figure of the metric over a slice: a rate with its interval and
    /// its standing against the definition's baseline, or the summary of a
    /// value.
    #[must_use]
    pub fn figure(&self, records: &Records, slice: &Slice) -> Measurement {
        match &self.kind {
            MetricKind::Rate {
                lens,
                standing,
                baseline,
            } => {
                let series = self.rate(lens, *standing, records, slice);
                let estimate = RateEstimate::of(&series);
                Measurement {
                    key: series.key,
                    counts: series.counts,
                    figure: Figure::Rate {
                        estimate,
                        baseline: *baseline,
                        standing: estimate.standing(*baseline),
                    },
                }
            }
            MetricKind::Value { of } => {
                let series = self.value(of, records, slice);
                let summary = ValueSummary::of(&series);
                Measurement {
                    key: series.key,
                    counts: series.counts,
                    figure: Figure::Value(summary),
                }
            }
        }
    }

    /// The series of a value with the conditions of each unit the metric and
    /// the slice select, both from one selection of the units; `None` when
    /// the metric is a rate. A unit's conditions are those of its latest
    /// trial as the slice decides it
    /// ([`SlicedUnit::latest`](super::slice::SlicedUnit::latest)), with the
    /// keys derived from its time (read at the slice's offset): what a value
    /// analysis splits its units by.
    #[must_use]
    pub fn value_series_with_conditions(
        &self,
        records: &Records,
        slice: &Slice,
    ) -> Option<(Series<Amount>, BTreeMap<UnitId, Conditions>)> {
        let MetricKind::Value { of } = &self.kind else {
            return None;
        };
        let units = self.units(records, slice);
        let conditions = unit_conditions(&units, slice);
        Some((self.value_of_units(of, records, &units, slice), conditions))
    }

    fn units<'a>(&self, records: &'a Records, slice: &Slice) -> Units<'a> {
        slice.units(records, &self.selection)
    }

    fn rate(
        &self,
        lens: &Lens,
        standing: Which,
        records: &Records,
        slice: &Slice,
    ) -> Series<Verdict> {
        let units = self.units(records, slice);
        let mut counts = Counts {
            selected: units.len() as u64,
            ..Counts::default()
        };
        let points = rate_points(records, &units, lens, standing, &mut counts);
        self.finish(Measured::Rate(lens.clone()), slice, points, counts)
    }

    fn value(&self, of: &ValueOf, records: &Records, slice: &Slice) -> Series<Amount> {
        self.value_of_units(of, records, &self.units(records, slice), slice)
    }

    fn value_of_units(
        &self,
        of: &ValueOf,
        records: &Records,
        units: &Units<'_>,
        slice: &Slice,
    ) -> Series<Amount> {
        let mut counts = Counts {
            selected: units.len() as u64,
            ..Counts::default()
        };
        let points = value_points(records, units, of, &mut counts);
        self.finish(Measured::Value(of.clone()), slice, points, counts)
    }

    fn finish<T>(
        &self,
        measured: Measured,
        slice: &Slice,
        mut points: Vec<Point<T>>,
        counts: Counts,
    ) -> Series<T> {
        points.sort_by(|a, b| a.at.cmp(&b.at).then_with(|| a.unit.cmp(&b.unit)));
        Series {
            key: SeriesKey {
                metric: self.id.clone(),
                version: self.version,
                measured,
            },
            slice: slice.clone(),
            points,
            counts,
        }
    }
}

/// Two lenses set side by side over the units of a slice
/// ([`judged_by_both`]): the verdicts of the units both judged, and how many
/// units only one judged.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct JudgedByBoth {
    /// For each unit both lenses judged, the verdict of the first lens and
    /// of the second.
    pub both: BTreeMap<UnitId, (Verdict, Verdict)>,
    /// How many units only the first lens judged.
    pub first_only: u64,
    /// How many units only the second lens judged.
    pub second_only: u64,
    /// How many units the slice selects, judged or not.
    pub selected: u64,
}

impl JudgedByBoth {
    /// The counts two lenses are compared on: the units the slice selects,
    /// those both lenses judged (counted), and the others (no judgement of
    /// one of the lenses or of both).
    #[must_use]
    pub fn counts(&self) -> Counts {
        let both = self.both.len() as u64;
        Counts {
            selected: self.selected,
            counted: both,
            no_judgement: self.selected.saturating_sub(both),
            absent_value: 0,
        }
    }
}

/// The standing verdicts of two lenses over the units a slice selects, set
/// side by side. The verdict of a lens for a unit is its standing judgement
/// by the default rule, the last stands, as a slice selects by it
/// (`--judged`, `--reason`), whatever rule a metric of the lens gives. The
/// one place it is decided which units both lenses judged and which only
/// one: the table of a lens method and the counts of its report both come
/// from here.
#[must_use]
pub fn judged_by_both(
    records: &Records,
    slice: &Slice,
    first: &Lens,
    second: &Lens,
) -> JudgedByBoth {
    let units = slice.units(records, &Slice::whole());
    let first = standing_judgements(records, &units, first, Which::default());
    let second = standing_judgements(records, &units, second, Which::default());
    let mut judged = JudgedByBoth {
        selected: units.len() as u64,
        ..JudgedByBoth::default()
    };
    for (unit, one) in &first {
        match second.get(unit) {
            Some(other) => {
                let verdicts = (one.verdict, other.verdict);
                judged.both.insert((*unit).clone(), verdicts);
            }
            None => judged.first_only += 1,
        }
    }
    judged.second_only = second
        .keys()
        .filter(|unit| !first.contains_key(*unit))
        .count() as u64;
    judged
}

/// The units of a slice that lie in a cell where a lens judges no unit.
///
/// A records file often holds the units of several cells, and a lens is
/// judged on the units of one of them. Read over all of them, the units of
/// the other cells count as `no judgement` of the lens, though the lens was
/// never applied there: this tells them from the units of a judged cell that
/// have no judgement. The cell of a unit is the cell of the latest of its
/// trials that the slice and the metric select
/// ([`SlicedUnit::trials`](super::slice::SlicedUnit::trials)), so a slice or
/// a metric narrowed to a cell reads one cell.
///
/// It is empty when the units lie in one cell, and when the lens judges no
/// unit in any cell: narrowing to a cell would then change nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NeverJudged {
    cells: BTreeMap<Cell, u64>,
}

impl NeverJudged {
    /// Each cell where the lens judges no unit, with the count of its units,
    /// in the order of the cells.
    pub fn cells(&self) -> impl Iterator<Item = (&Cell, u64)> {
        self.cells.iter().map(|(cell, units)| (cell, *units))
    }

    /// How many units lie in those cells. Each of them is a unit with no
    /// judgement of the lens.
    #[must_use]
    pub fn units(&self) -> u64 {
        self.cells.values().sum()
    }

    /// Whether there is no such cell.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// Whether more than half of `selected` units lie in those cells: the
    /// reading is then mostly of cells the lens is not applied to.
    #[must_use]
    pub fn most_of(&self, selected: u64) -> bool {
        self.units().saturating_mul(2) > selected
    }
}

/// The cell a unit is read in: that of the latest of its selected trials.
fn cell_of<'a>(unit: &SlicedUnit<'a>) -> &'a Cell {
    &latest_trial(&unit.trials).unwrap_or(unit.latest).cell
}

/// The cells of the units of `groups` together where one of `lenses` judges
/// no unit, with their units. The groups share no unit (one slice, or the
/// two groups of a split), and the cells are read over all of them at once:
/// a group of one cell beside a group of another is two cells. With two
/// lenses a cell counts when either judges none of its units, as no unit of
/// it can be judged by both.
fn never_judged(records: &Records, groups: &[&Units<'_>], lenses: &[&Lens]) -> NeverJudged {
    let mut by_cell: BTreeMap<&Cell, u64> = BTreeMap::new();
    for unit in groups.iter().flat_map(|units| units.values()) {
        *by_cell.entry(cell_of(unit)).or_default() += 1;
    }
    if by_cell.len() < 2 {
        return NeverJudged::default();
    }
    let mut unjudged: BTreeSet<&Cell> = BTreeSet::new();
    for lens in lenses {
        let judged: BTreeSet<&Cell> = groups
            .iter()
            .flat_map(|units| {
                judgements_by_unit(records, units, lens)
                    .into_keys()
                    .filter_map(move |unit| units.get(unit))
                    .map(cell_of)
            })
            .collect();
        unjudged.extend(
            by_cell
                .keys()
                .copied()
                .filter(|cell| !judged.contains(cell)),
        );
    }
    if unjudged.len() == by_cell.len() {
        return NeverJudged::default();
    }
    NeverJudged {
        cells: by_cell
            .into_iter()
            .filter(|(cell, _)| unjudged.contains(cell))
            .map(|(cell, units)| (cell.clone(), units))
            .collect(),
    }
}

/// The units of the slice in a cell where one of two lenses judges no unit
/// ([`NeverJudged`]), over the units [`judged_by_both`] reads.
#[must_use]
pub fn never_judged_by_either(
    records: &Records,
    slice: &Slice,
    first: &Lens,
    second: &Lens,
) -> NeverJudged {
    let units = slice.units(records, &Slice::whole());
    never_judged(records, &[&units], &[first, second])
}

/// The standing judgement of the lens for each selected unit that has one.
/// A slice selecting by judgement reads it here too
/// ([`Slice::units`]), so the rule is written once.
pub(super) fn standing_judgements<'a>(
    records: &'a Records,
    units: &Units<'a>,
    lens: &Lens,
    standing: Which,
) -> BTreeMap<&'a UnitId, &'a Judgement> {
    judgements_by_unit(records, units, lens)
        .into_iter()
        .filter_map(|(unit, judgements)| standing.pick(&judgements).map(|stands| (unit, stands)))
        .collect()
}

/// The judgements of the lens on each selected unit that has one, in the
/// order of the input: those of the unit and those of its trials. The one
/// place a judgement is assigned to a unit, for the standing judgement, the
/// rounds and the count of judgements.
fn judgements_by_unit<'a>(
    records: &'a Records,
    units: &Units<'a>,
    lens: &Lens,
) -> BTreeMap<&'a UnitId, Vec<&'a Judgement>> {
    // A judgement of a trial counts for the trial's unit, whether or not the
    // metric and the slice select that trial: every trial of a selected unit
    // is looked up.
    let unit_of_trial: BTreeMap<&'a TrialId, &'a UnitId> = records
        .trials()
        .iter()
        .filter_map(|trial| {
            units
                .get_key_value(&trial.unit)
                .map(|(unit, _)| (&trial.id, *unit))
        })
        .collect();
    let mut by_unit: BTreeMap<&'a UnitId, Vec<&'a Judgement>> = BTreeMap::new();
    for judgement in records.judgements() {
        if judgement.lens != *lens {
            continue;
        }
        let unit = match &judgement.subject {
            Subject::Unit(unit) => units.get_key_value(unit).map(|(unit, _)| *unit),
            Subject::Trial(trial) => unit_of_trial.get(trial).copied(),
        };
        if let Some(unit) = unit {
            by_unit.entry(unit).or_default().push(judgement);
        }
    }
    by_unit
}

/// The rounds of a unit from its judgements of one lens in the order of the
/// input: ordered by their time, a tie kept in the order of the input, the
/// round of the first good one, or how many there are when none is good.
fn rounds_of(mut judgements: Vec<&Judgement>) -> Rounds {
    // A stable sort: judgements of one moment keep the order of the input.
    judgements.sort_by_key(|judgement| judgement.at);
    match judgements
        .iter()
        .position(|judgement| judgement.verdict == Verdict::Good)
    {
        Some(place) => Rounds::PassedAt(place as u64 + 1),
        None => Rounds::NotYet(judgements.len() as u64),
    }
}

fn rate_points<'a>(
    records: &'a Records,
    units: &Units<'a>,
    lens: &Lens,
    standing: Which,
    counts: &mut Counts,
) -> Vec<Point<Verdict>> {
    let stands = standing_judgements(records, units, lens, standing);
    let mut points = Vec::new();
    for unit in units.keys() {
        match stands.get(unit) {
            Some(judgement) => {
                counts.counted += 1;
                points.push(Point {
                    unit: (*unit).clone(),
                    at: judgement.at,
                    value: judgement.verdict,
                });
            }
            None => counts.no_judgement += 1,
        }
    }
    points
}

/// The sum of a value over trials; `None` when it is absent in one of them,
/// not carried by one of them, or the sum is not a finite number.
fn sum_of(trials: &[&Trial], of: &ValueOf) -> Option<f64> {
    let mut sum = 0.0;
    for trial in trials {
        match of.measure(trial) {
            Some(Measure::Present(amount)) => sum += amount.get(),
            Some(Measure::Absent(_)) | None => return None,
            // Its value is in the sum through the trial that carries it.
            Some(Measure::Carried(_)) => {}
        }
    }
    sum.is_finite().then_some(sum)
}

/// The sums of a unit's values, by name: the cost, the time and every named
/// value a trial of the unit carries, each left out when `sum_of` gives none.
fn unit_values(trials: &[&Trial]) -> BTreeMap<ValueName, f64> {
    let named: BTreeSet<&ValueName> = trials
        .iter()
        .copied()
        .flat_map(|trial| trial.values.keys())
        .collect();
    let mut of = vec![ValueOf::Cost, ValueOf::Duration];
    of.extend(named.into_iter().cloned().map(ValueOf::Named));
    let mut values = BTreeMap::new();
    for one in &of {
        if let (Ok(name), Some(sum)) = (ValueName::new(one.name()), sum_of(trials, one)) {
            // The cost and the time keep their names over a named value of
            // the same name.
            values.entry(name).or_insert(sum);
        }
    }
    values
}

/// The conditions of each unit, read at its latest trial as the slice
/// decides it, with the keys derived from its time at the slice's offset.
fn unit_conditions(units: &Units<'_>, slice: &Slice) -> BTreeMap<UnitId, Conditions> {
    units
        .iter()
        .map(|(unit, sliced)| {
            let conditions = sliced.latest.conditions_with_derived(slice.offset());
            ((*unit).clone(), conditions)
        })
        .collect()
}

/// The value of each unit that has one, as a value metric of `of` reads it
/// over these units: the sum over the unit's trials, a count for a count,
/// and no entry for a unit whose value is absent. A slice that selects
/// units by a value reads it here ([`Slice::units`]), so the rule is
/// written once.
pub(super) fn values_by_unit(
    records: &Records,
    units: &Units<'_>,
    of: &ValueOf,
) -> BTreeMap<UnitId, f64> {
    value_points(records, units, of, &mut Counts::default())
        .into_iter()
        .map(|point| (point.unit, point.value.get()))
        .collect()
}

fn value_points(
    records: &Records,
    units: &Units<'_>,
    of: &ValueOf,
    counts: &mut Counts,
) -> Vec<Point<Amount>> {
    // The judgements of the lens of a count of judgements, by unit.
    let judged = match of {
        ValueOf::Judgements(lens) => judgements_by_unit(records, units, lens),
        ValueOf::Cost | ValueOf::Duration | ValueOf::Named(_) | ValueOf::Trials => BTreeMap::new(),
    };
    let mut points = Vec::new();
    for (unit, sliced) in units {
        let trials = &sliced.trials;
        // The point is placed at the unit's last selected trial.
        let at = trials.iter().map(|trial| trial.at).max();
        // A count is a number for every unit. A sum of amounts is an amount
        // unless it overflowed; an overflow is counted with the absent values
        // rather than shown as a number.
        let value = match of {
            ValueOf::Trials => Some(trials.len() as f64),
            ValueOf::Judgements(_) => Some(judged.get(unit).map_or(0, Vec::len) as f64),
            ValueOf::Cost | ValueOf::Duration | ValueOf::Named(_) => sum_of(trials, of),
        };
        match (value.map(Amount::new), at) {
            (Some(Ok(value)), Some(at)) => {
                counts.counted += 1;
                points.push(Point {
                    unit: (*unit).clone(),
                    at,
                    value,
                });
            }
            _ => counts.absent_value += 1,
        }
    }
    points
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;
    use crate::domain::fact::tests::{judgement, trial};
    use crate::domain::fact::{AbsentReason, Cell};

    /// A rate metric of the lens `review` for tests.
    pub(crate) fn rate_metric(id: &str) -> Metric {
        Metric {
            id: MetricId::new(id).unwrap(),
            version: Version::new(1).unwrap(),
            selection: Slice::whole(),
            kind: MetricKind::Rate {
                lens: Lens::new("review").unwrap(),
                standing: Which::Last,
                baseline: Baseline::default(),
            },
        }
    }

    /// A value metric of the cost for tests.
    pub(crate) fn cost_metric() -> Metric {
        Metric {
            id: MetricId::new("cost").unwrap(),
            version: Version::new(1).unwrap(),
            selection: Slice::whole(),
            kind: MetricKind::Value { of: ValueOf::Cost },
        }
    }

    /// Records of one trial and one judgement a unit, in order, for tests.
    pub(crate) fn records_of(verdicts: &[bool]) -> Records {
        let mut trials = Vec::new();
        let mut judgements = Vec::new();
        for (index, good) in verdicts.iter().enumerate() {
            let at = index as i64 * 1000;
            let unit = format!("u{index:04}");
            trials.push(trial(&format!("t{index:04}"), &unit, "implement", at));
            judgements.push(judgement("review", &unit, *good, at + 1));
        }
        Records::new(trials, judgements).unwrap()
    }

    /// The rate series of [`records_of`] for tests.
    pub(crate) fn rate_series(verdicts: &[bool]) -> Series<Verdict> {
        match rate_metric("pass").series(&records_of(verdicts), &Slice::whole()) {
            MetricSeries::Rate(series) => series,
            MetricSeries::Value(_) => unreachable!("a rate metric gives a rate series"),
        }
    }

    /// A cost series with one unit a value, in order, for tests.
    pub(crate) fn cost_series(values: &[f64]) -> Series<Amount> {
        let mut trials = Vec::new();
        for (index, value) in values.iter().enumerate() {
            let mut one = trial(
                &format!("t{index:04}"),
                &format!("u{index:04}"),
                "implement",
                index as i64 * 1000,
            );
            one.cost = Measure::Present(Amount::new(*value).unwrap());
            trials.push(one);
        }
        let records = Records::new(trials, Vec::new()).unwrap();
        match cost_metric().series(&records, &Slice::whole()) {
            MetricSeries::Value(series) => series,
            MetricSeries::Rate(_) => unreachable!("a value metric gives a value series"),
        }
    }

    #[test]
    fn a_rate_counts_units_not_trials() {
        let trials = vec![
            trial("t1", "u1", "implement", 1),
            trial("t2", "u1", "implement", 2),
            trial("t3", "u2", "implement", 3),
        ];
        let judgements = vec![
            judgement("review", "u1", true, 5),
            judgement("review", "u2", false, 6),
        ];
        let records = Records::new(trials, judgements).unwrap();
        let series = rate_metric("pass").series(&records, &Slice::whole());
        assert_eq!(
            series.counts(),
            Counts {
                selected: 2,
                counted: 2,
                no_judgement: 0,
                absent_value: 0
            }
        );
    }

    #[test]
    fn the_last_judgement_stands_by_default_and_the_first_when_defined() {
        let trials = vec![trial("t1", "u1", "implement", 1)];
        let judgements = vec![
            judgement("review", "u1", false, 5),
            judgement("review", "u1", true, 9),
            judgement("tests", "u1", false, 20),
        ];
        let records = Records::new(trials, judgements).unwrap();
        let MetricSeries::Rate(last) = rate_metric("pass").series(&records, &Slice::whole()) else {
            panic!("a rate series");
        };
        assert_eq!(last.points()[0].value, Verdict::Good);
        let mut first_stands = rate_metric("pass");
        first_stands.kind = MetricKind::Rate {
            lens: Lens::new("review").unwrap(),
            standing: Which::First,
            baseline: Baseline::default(),
        };
        let MetricSeries::Rate(first) = first_stands.series(&records, &Slice::whole()) else {
            panic!("a rate series");
        };
        assert_eq!(first.points()[0].value, Verdict::Bad);
    }

    #[test]
    fn a_judgement_of_a_trial_counts_for_its_unit() {
        let trials = vec![trial("t1", "u1", "implement", 1)];
        let judgements = vec![Judgement {
            lens: Lens::new("review").unwrap(),
            subject: Subject::Trial(TrialId::new("t1").unwrap()),
            verdict: Verdict::Good,
            at: Timestamp::from_millis(3),
            reason: None,
        }];
        let records = Records::new(trials, judgements).unwrap();
        assert_eq!(
            rate_metric("pass")
                .series(&records, &Slice::whole())
                .counts()
                .counted,
            1
        );
    }

    #[test]
    fn units_left_out_are_counted_by_reason_and_add_up() {
        let mut no_cost = trial("t3", "u3", "implement", 3);
        no_cost.cost = Measure::Absent(AbsentReason::new("not reported").unwrap());
        let trials = vec![
            trial("t1", "u1", "implement", 1),
            trial("t2", "u2", "implement", 2),
            no_cost,
        ];
        let judgements = vec![judgement("review", "u1", true, 5)];
        let records = Records::new(trials, judgements).unwrap();
        let rate = rate_metric("pass")
            .series(&records, &Slice::whole())
            .counts();
        assert_eq!((rate.selected, rate.counted, rate.no_judgement), (3, 1, 2));
        let cost = cost_metric().series(&records, &Slice::whole()).counts();
        assert_eq!((cost.selected, cost.counted, cost.absent_value), (3, 2, 1));
    }

    #[test]
    fn a_slice_that_selects_nothing_gives_an_empty_series_with_its_counts() {
        let records = records_of(&[true, false]);
        let slice = Slice::whole().with_cell(Cell::new("design").unwrap());
        let series = rate_metric("pass").series(&records, &slice);
        assert_eq!(series.counts(), Counts::default());
    }

    #[test]
    fn the_points_are_in_order_of_time() {
        let series = rate_series(&[true, false, true]);
        let moments: Vec<i64> = series.points().iter().map(|p| p.at.millis()).collect();
        assert_eq!(moments, vec![1, 1001, 2001]);
    }

    #[test]
    fn the_value_of_a_unit_is_the_sum_over_its_trials() {
        let trials = vec![
            trial("t1", "u1", "implement", 1),
            trial("t2", "u1", "implement", 2),
        ];
        let records = Records::new(trials, Vec::new()).unwrap();
        let MetricSeries::Value(series) = cost_metric().series(&records, &Slice::whole()) else {
            panic!("a value series");
        };
        assert!((series.points()[0].value.get() - 2.0).abs() < 1e-12);
        assert_eq!(series.points()[0].at.millis(), 2);
    }

    fn named(name: &str) -> ValueName {
        ValueName::new(name).unwrap()
    }

    fn with_value(mut one: Trial, name: &str, measure: Measure<Amount>) -> Trial {
        one.values.insert(named(name), measure);
        one
    }

    fn present(value: f64) -> Measure<Amount> {
        Measure::Present(Amount::new(value).unwrap())
    }

    #[test]
    fn a_named_value_is_summed_and_a_unit_without_it_is_absent() {
        let trials = vec![
            with_value(trial("t1", "u1", "implement", 1), "wait", present(2.0)),
            with_value(trial("t2", "u1", "implement", 2), "wait", present(3.0)),
            // u2 does not carry the value at all.
            trial("t3", "u2", "implement", 3),
            with_value(
                trial("t4", "u3", "implement", 4),
                "wait",
                Measure::Absent(AbsentReason::new("lost").unwrap()),
            ),
        ];
        let records = Records::new(trials, Vec::new()).unwrap();
        let metric = Metric {
            id: MetricId::new("wait").unwrap(),
            version: Version::new(1).unwrap(),
            selection: Slice::whole(),
            kind: MetricKind::Value {
                of: ValueOf::Named(named("wait")),
            },
        };
        let series = metric.value_series(&records, &Slice::whole()).unwrap();
        assert_eq!(
            (series.counts().counted, series.counts().absent_value),
            (1, 2)
        );
        assert!((series.points()[0].value.get() - 5.0).abs() < 1e-12);
        assert_eq!(
            series.key().measured,
            Measured::Value(ValueOf::Named(named("wait")))
        );
    }

    #[test]
    fn the_factor_units_carry_verdict_reason_conditions_and_values() {
        let key = crate::domain::fact::ConditionKey::new("model").unwrap();
        let mut early = with_value(trial("t1", "u1", "implement", 1), "wait", present(2.0));
        early.conditions.insert(key.clone(), "old".to_owned());
        let mut late = trial("t2", "u1", "implement", 2);
        late.conditions.insert(key.clone(), "new".to_owned());
        let trials = vec![early, late, trial("t3", "u2", "implement", 3)];
        let mut bad = judgement("review", "u1", false, 10);
        bad.reason = Some(crate::domain::analysis::Reason::new("spec").unwrap());
        let records = Records::new(trials, vec![bad]).unwrap();
        let (units, counts) = rate_metric("pass")
            .factor_units(&records, &Slice::whole())
            .unwrap();
        assert_eq!(
            (counts.selected, counts.counted, counts.no_judgement),
            (2, 1, 1)
        );
        let unit = &units[0];
        assert_eq!(unit.verdict, Verdict::Bad);
        assert_eq!(unit.reason.as_ref().map(|r| r.as_str()), Some("spec"));
        assert_eq!(unit.conditions.get(&key).map(String::as_str), Some("new"));
        assert_eq!(unit.values.get(&named("cost")), Some(&2.0));
        assert_eq!(unit.values.get(&named("duration")), Some(&20.0));
        // The second trial does not carry the value: it is left out.
        assert_eq!(unit.values.get(&named("wait")), None);
        assert!(
            cost_metric()
                .factor_units(&records, &Slice::whole())
                .is_none()
        );
    }

    #[test]
    fn a_unit_is_in_one_group_whatever_the_metric_selects() {
        use crate::domain::fact::ConditionKey;
        use crate::domain::group::Group;
        // 2026-11-30T20:00:00Z, and a day later.
        const NOV_30_20H: i64 = 1_796_068_800_000;
        const DAY: i64 = 86_400_000;
        let model = ConditionKey::new("model").unwrap();
        let month = ConditionKey::new("@month").unwrap();
        // u1 ran in the cell implement on 11-30 with model a, then in the
        // cell review on 12-01 with model b: its latest trial is the review
        // one. The metric selects the cell implement only, so its series
        // rests on the first trial.
        let mut early = trial("t1", "u1", "implement", NOV_30_20H);
        early.conditions.insert(model.clone(), "a".to_owned());
        let mut late = trial("t2", "u1", "review", NOV_30_20H + DAY);
        late.conditions.insert(model.clone(), "b".to_owned());
        let records = Records::new(
            vec![early, late],
            vec![judgement("review", "u1", true, NOV_30_20H + 2 * DAY)],
        )
        .unwrap();
        let selection = Slice::whole().with_cell(Cell::new("implement").unwrap());
        let mut metric = rate_metric("pass");
        metric.selection = selection.clone();
        // by-factor: the conditions of the latest trial of the slice.
        let (units, _) = metric.factor_units(&records, &Slice::whole()).unwrap();
        assert_eq!(units.len(), 1);
        let condition = |key: &ConditionKey| units[0].conditions.get(key).cloned();
        assert_eq!(condition(&model).as_deref(), Some("b"));
        assert_eq!(condition(&month).as_deref(), Some("2026-12"));
        // report --by model: the unit is in the group b, and only there.
        let (counts, not_recorded) = Slice::whole().count_by(&records, &model);
        assert_eq!(counts, BTreeMap::from([("b".to_owned(), 1)]));
        assert_eq!(not_recorded, 0);
        let in_group = |value: &str| {
            let group = Group::Value(value.to_owned());
            let part = Slice::whole().with_group(model.clone(), group);
            metric.figure(&records, &part).counts.counted
        };
        assert_eq!((in_group("a"), in_group("b")), (0, 1));
        // --where @month=…: in December, the month of its latest trial.
        let in_month = |value: &str| {
            let part = Slice::whole().with_condition(month.clone(), value);
            metric.series(&records, &part).counts().counted
        };
        assert_eq!((in_month("2026-11"), in_month("2026-12")), (0, 1));
        // The conditions beside a value's series are read at the same trial.
        let mut cost = cost_metric();
        cost.selection = selection;
        let (series, conditions) = cost
            .value_series_with_conditions(&records, &Slice::whole())
            .unwrap();
        assert_eq!(series.counts().counted, 1);
        let of_unit = conditions.values().next().unwrap();
        assert_eq!(of_unit.get(&model).map(String::as_str), Some("b"));
        assert_eq!(of_unit.get(&month).map(String::as_str), Some("2026-12"));
        assert!(
            rate_metric("pass")
                .value_series_with_conditions(&records, &Slice::whole())
                .is_none()
        );
    }

    fn count_metric(of: ValueOf) -> Metric {
        Metric {
            id: MetricId::new("count").unwrap(),
            version: Version::new(1).unwrap(),
            selection: Slice::whole(),
            kind: MetricKind::Value { of },
        }
    }

    #[test]
    fn a_count_of_trials_or_of_judgements_is_a_number_for_every_unit() {
        let mut no_cost = trial("t3", "u2", "implement", 3);
        no_cost.cost = Measure::Absent(AbsentReason::new("lost").unwrap());
        let trials = vec![
            trial("t1", "u1", "implement", 1),
            trial("t2", "u1", "implement", 2),
            no_cost,
        ];
        let of_trial = Judgement {
            lens: Lens::new("review").unwrap(),
            subject: Subject::Trial(TrialId::new("t2").unwrap()),
            verdict: Verdict::Bad,
            at: Timestamp::from_millis(4),
            reason: None,
        };
        let judgements = vec![
            judgement("review", "u1", false, 5),
            of_trial,
            judgement("tests", "u1", true, 6),
        ];
        let records = Records::new(trials, judgements).unwrap();
        let value = |of: ValueOf| {
            let series = count_metric(of)
                .value_series(&records, &Slice::whole())
                .unwrap();
            let values: Vec<(String, f64)> = series
                .points()
                .iter()
                .map(|p| (p.unit.to_string(), p.value.get()))
                .collect();
            (values, series.counts())
        };
        let (trials, counts) = value(ValueOf::Trials);
        assert_eq!(trials, [("u1".to_owned(), 2.0), ("u2".to_owned(), 1.0)]);
        // The absent cost of u2 does not make its count absent.
        assert_eq!((counts.counted, counts.absent_value), (2, 0));
        let review = ValueOf::Judgements(Lens::new("review").unwrap());
        let (judged, counts) = value(review);
        // u1: one judgement of the unit and one of its trial; u2: none, 0.
        assert_eq!(judged, [("u1".to_owned(), 2.0), ("u2".to_owned(), 0.0)]);
        assert_eq!(counts.counted, 2);
    }

    #[test]
    fn the_names_of_the_counts_are_read_in_one_place() {
        let lens = || Some(Lens::new("review").unwrap());
        assert_eq!(ValueOf::from_name("@trials", None), Ok(ValueOf::Trials));
        assert_eq!(
            ValueOf::from_name("@judgements", lens()),
            Ok(ValueOf::Judgements(Lens::new("review").unwrap()))
        );
        assert_eq!(
            ValueOf::from_name("@judgements", None),
            Err(ValueOfError::NeedsLens)
        );
        assert!(matches!(
            ValueOf::from_name("cost", lens()),
            Err(ValueOfError::LensNotRead { .. })
        ));
        // Only the two exact names are reserved: another name starting with
        // `@` is a named value.
        assert_eq!(
            ValueOf::from_name("@runs", None),
            Ok(ValueOf::Named(ValueName::new("@runs").unwrap()))
        );
        assert_eq!(ValueOf::from_name("cost", None), Ok(ValueOf::Cost));
        assert_eq!(ValueOf::Trials.name(), "@trials");
        assert_eq!(
            ValueOf::Judgements(Lens::new("review").unwrap()).name(),
            "@judgements"
        );
    }

    #[test]
    fn the_rounds_count_the_judgements_to_the_first_good_one_in_order_of_time() {
        let trials = vec![
            trial("t1", "u1", "implement", 1),
            trial("t2", "u2", "implement", 2),
            trial("t3", "u3", "implement", 3),
            trial("t4", "u4", "implement", 4),
            trial("t5", "u5", "implement", 5),
        ];
        // u5: bad on the unit, then good on its trial t5: a judgement of a
        // trial is a round of the trial's unit, so round 2.
        let of_trial = Judgement {
            lens: Lens::new("review").unwrap(),
            subject: Subject::Trial(TrialId::new("t5").unwrap()),
            verdict: Verdict::Good,
            at: Timestamp::from_millis(15),
            reason: None,
        };
        let judgements = vec![
            // u1: bad, bad, then good: round 3, though the good one is read
            // second.
            judgement("review", "u1", false, 10),
            judgement("review", "u1", true, 30),
            judgement("review", "u1", false, 20),
            // u2: good at once, then bad: round 1, whatever came after.
            judgement("review", "u2", true, 10),
            judgement("review", "u2", false, 20),
            // u3: bad twice, never good: 2 so far.
            judgement("review", "u3", false, 10),
            judgement("review", "u3", false, 11),
            // u4: two at one moment, the bad one read first: round 2.
            judgement("review", "u4", false, 10),
            judgement("review", "u4", true, 10),
            // Another lens does not count.
            judgement("tests", "u3", true, 12),
            judgement("review", "u5", false, 10),
            of_trial,
        ];
        let records = Records::new(trials, judgements).unwrap();
        let rounds = rate_metric("pass")
            .rate_rounds(&records, &Slice::whole())
            .unwrap();
        let of = |unit: &str| rounds.get(&UnitId::new(unit).unwrap()).copied();
        assert_eq!(of("u1"), Some(Rounds::PassedAt(3)));
        assert_eq!(of("u2"), Some(Rounds::PassedAt(1)));
        assert_eq!(of("u3"), Some(Rounds::NotYet(2)));
        assert_eq!(of("u4"), Some(Rounds::PassedAt(2)));
        assert_eq!(of("u5"), Some(Rounds::PassedAt(2)));
        assert!(
            cost_metric()
                .rate_rounds(&records, &Slice::whole())
                .is_none()
        );
    }

    #[test]
    fn two_lenses_are_set_side_by_side_with_the_default_rule() {
        let records = Records::new(
            vec![
                trial("t1", "u1", "implement", 1),
                trial("t2", "u2", "implement", 2),
                trial("t3", "u3", "implement", 3),
                trial("t4", "u4", "implement", 4),
            ],
            vec![
                // u1: review bad then good (the last stands: good), tests bad.
                judgement("review", "u1", false, 5),
                judgement("review", "u1", true, 9),
                judgement("tests", "u1", false, 6),
                // u2: review only; u3: tests only; u4: neither.
                judgement("review", "u2", true, 7),
                judgement("tests", "u3", true, 8),
            ],
        )
        .unwrap();
        let (review, tests) = (Lens::new("review").unwrap(), Lens::new("tests").unwrap());
        let judged = judged_by_both(&records, &Slice::whole(), &review, &tests);
        let u1 = UnitId::new("u1").unwrap();
        assert_eq!(
            judged.both,
            BTreeMap::from([(u1, (Verdict::Good, Verdict::Bad))])
        );
        assert_eq!((judged.first_only, judged.second_only), (1, 1));
        let counts = judged.counts();
        assert_eq!(
            (counts.selected, counts.counted, counts.no_judgement),
            (4, 1, 3)
        );
        let latest = rate_metric("pass").latest_trials(&records, &Slice::whole());
        assert_eq!(latest.len(), 4);
        assert_eq!(
            latest
                .get(&UnitId::new("u2").unwrap())
                .map(|t| t.id.as_str()),
            Some("t2")
        );
    }

    /// Calls (never judged by `review`), tasks (two of three judged) and
    /// runs (judged by `tests` alone).
    fn cells_records() -> Records {
        Records::new(
            vec![
                trial("c1", "call-1", "call", 1),
                trial("c2", "call-2", "call", 2),
                trial("k1", "task-1", "task", 3),
                trial("k2", "task-2", "task", 4),
                trial("k3", "task-3", "task", 5),
                trial("r1", "run-1", "run", 6),
            ],
            vec![
                judgement("review", "task-1", true, 7),
                judgement("review", "task-2", false, 8),
                judgement("tests", "task-1", true, 9),
                judgement("tests", "run-1", true, 10),
            ],
        )
        .unwrap()
    }

    fn cells_of(never: &NeverJudged) -> Vec<(String, u64)> {
        never
            .cells()
            .map(|(cell, units)| (cell.to_string(), units))
            .collect()
    }

    #[test]
    fn the_units_of_a_cell_a_lens_never_judges_are_told_from_those_it_left_unjudged() {
        let records = cells_records();
        let metric = rate_metric("pass");
        let counts = metric.series(&records, &Slice::whole()).counts();
        assert_eq!(
            (counts.selected, counts.counted, counts.no_judgement),
            (6, 2, 4)
        );
        // Of the 4 with no judgement, 3 lie in cells review never judges;
        // task-3 lies in a judged cell and is the one left unjudged.
        let whole = Slice::whole();
        let never = metric.never_judged(&records, &[&whole]);
        assert_eq!(
            cells_of(&never),
            [("call".to_owned(), 2), ("run".to_owned(), 1)]
        );
        assert_eq!(never.units(), 3);
        assert!(!never.most_of(counts.selected));
        assert!(never.most_of(5));

        // Narrowed to a cell there is nothing to tell apart, whether the
        // lens judges it or not.
        let of = |cell: &str| Slice::whole().with_cell(Cell::new(cell).unwrap());
        for cell in ["task", "call"] {
            assert!(
                metric.never_judged(&records, &[&of(cell)]).is_empty(),
                "{cell}"
            );
        }
        // Two groups are read together: a group of calls beside a group of
        // tasks is two cells, and the calls are never judged.
        let apart = metric.never_judged(&records, &[&of("call"), &of("task")]);
        assert_eq!(cells_of(&apart), [("call".to_owned(), 2)]);
        // A metric narrowed to a cell reads that cell, also for a unit whose
        // latest trial lies in another.
        let mut tasks = rate_metric("pass");
        tasks.selection = of("task");
        let mut trials = vec![trial("late", "task-3", "call", 99)];
        trials.extend(records.trials().iter().cloned());
        let moved = Records::new(trials, records.judgements().to_vec()).unwrap();
        assert!(tasks.never_judged(&moved, &[&whole]).is_empty());
        // A lens that judges no unit anywhere: a cell would not help.
        let mut unused = rate_metric("pass");
        unused.kind = MetricKind::Rate {
            lens: Lens::new("audit").unwrap(),
            standing: Which::Last,
            baseline: Baseline::default(),
        };
        assert!(unused.never_judged(&records, &[&whole]).is_empty());
        // A value reads no lens.
        assert!(cost_metric().never_judged(&records, &[&whole]).is_empty());
    }

    #[test]
    fn with_two_lenses_a_cell_counts_when_either_judges_none_of_its_units() {
        let records = cells_records();
        let (review, tests) = (Lens::new("review").unwrap(), Lens::new("tests").unwrap());
        // call: neither; run: tests alone; task: both.
        let never = never_judged_by_either(&records, &Slice::whole(), &review, &tests);
        assert_eq!(
            cells_of(&never),
            [("call".to_owned(), 2), ("run".to_owned(), 1)]
        );
        let judged = judged_by_both(&records, &Slice::whole(), &review, &tests);
        assert!(never.units() <= judged.counts().no_judgement);
    }
}
