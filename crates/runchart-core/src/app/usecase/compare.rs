//! The use cases of `compare`: the defined experiments, two groups split by hand, two slices, and the units before and after a moment.

use super::*;

/// Two groups to compare: a condition and its value in each group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Split {
    /// The condition that splits the groups.
    pub condition: ConditionKey,
    /// Its value in the reference group.
    pub reference: String,
    /// Its value in the other group.
    pub other: String,
    /// The value metric whose ratio between the groups is shown, if any.
    pub cost: Option<MetricId>,
}

/// How the groups of a comparison came to be, with what follows from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompareKind {
    /// Groups assigned by an experiment declared beforehand.
    Experiment {
        /// The experiment's name.
        name: ExperimentName,
        /// Where the experiment stands.
        state: ExperimentState,
    },
    /// The groups of an experiment that do not overlap in time at all: one
    /// came after the other, so they are read as groups split after the
    /// fact, with figures and no verdict ([`Experiment::assignment`]).
    ApartInTime {
        /// The experiment's name.
        name: ExperimentName,
        /// The time range of the reference group's units.
        reference: TimeRange,
        /// The time range of the other group's units.
        other: TimeRange,
    },
    /// Groups split after the fact by a condition: figures, and no verdict,
    /// because such groups say nothing about cause.
    AfterTheFact,
}

/// One comparison of a compare report.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareRow {
    /// How the groups came to be.
    pub kind: CompareKind,
    /// The groups.
    pub split: Split,
    /// The two groups side by side.
    pub comparison: Comparison,
}

/// The result of `compare`.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareReport {
    /// The slice the comparisons are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// One row a comparison.
    pub rows: Vec<CompareRow>,
}

/// The defined experiments over the slice: all of them, or the one named.
///
/// # Errors
///
/// No experiment of the name is defined, or the slice already fixes the
/// condition of an experiment.
pub fn compare_experiments(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    name: Option<&str>,
) -> Result<CompareReport, UseCaseError> {
    let chosen: Vec<&Experiment> = definitions
        .experiments()
        .iter()
        .filter(|experiment| name.is_none_or(|name| experiment.name().as_str() == name))
        .collect();
    if let (Some(name), true) = (name, chosen.is_empty()) {
        return Err(UseCaseError::UnknownExperiment(name.to_owned()));
    }
    let mut rows = Vec::new();
    for experiment in chosen {
        let split = Split {
            condition: experiment.condition().clone(),
            reference: experiment.reference().to_owned(),
            other: experiment.other().to_owned(),
            cost: experiment.cost().cloned(),
        };
        let compared = compare_split(input, definitions, slice, &split, experiment.metric())?;
        let state = experiment.judge(&compared.comparison)?;
        let kind = match experiment.assignment(compared.reference_range, compared.other_range) {
            Assignment::Assigned => CompareKind::Experiment {
                name: experiment.name().clone(),
                state,
            },
            Assignment::ApartInTime { reference, other } => CompareKind::ApartInTime {
                name: experiment.name().clone(),
                reference,
                other,
            },
        };
        rows.push(CompareRow {
            kind,
            split,
            comparison: compared.comparison,
        });
    }
    Ok(CompareReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows,
    })
}

/// Two groups split after the fact by a condition, on one metric. The result
/// carries no verdict: such groups say nothing about cause.
///
/// # Errors
///
/// A metric named is not defined or of the wrong kind, or the slice already
/// fixes the condition.
pub fn compare_groups(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    split: &Split,
    metric: &MetricId,
) -> Result<CompareReport, UseCaseError> {
    Ok(CompareReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows: vec![CompareRow {
            kind: CompareKind::AfterTheFact,
            split: split.clone(),
            comparison: compare_split(input, definitions, slice, split, metric)?.comparison,
        }],
    })
}

/// A comparison with the time range of each group's units.
pub(super) struct Compared {
    pub(super) comparison: Comparison,
    pub(super) reference_range: Option<TimeRange>,
    pub(super) other_range: Option<TimeRange>,
}

pub(super) fn compare_split(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    split: &Split,
    metric: &MetricId,
) -> Result<Compared, UseCaseError> {
    if slice.fixes(&split.condition) {
        return Err(UseCaseError::SplitInSlice(split.condition.clone()));
    }
    let reference = slice
        .clone()
        .with_condition(split.condition.clone(), split.reference.clone());
    let other = slice
        .clone()
        .with_condition(split.condition.clone(), split.other.clone());
    compare_slices(
        input,
        definitions,
        (&reference, &other),
        metric,
        split.cost.as_ref(),
    )
}

/// The time range of the units of a series: the moments of their latest
/// trials in the slice, the moment the slice reads a unit at.
pub(super) fn range_of(
    metric: &Metric,
    records: &Records,
    slice: &Slice,
    series: &Series<Verdict>,
) -> Option<TimeRange> {
    let latest = metric.latest_trials(records, slice);
    TimeRange::of(
        series
            .points()
            .iter()
            .filter_map(|point| latest.get(&point.unit).map(|trial| trial.at)),
    )
}

/// Two groups given as two slices, compared on one rate, with the change of
/// a value when one is named: the one place a comparison is built, for the
/// groups of a condition and for the two sides of a moment.
pub(super) fn compare_slices(
    input: &Input,
    definitions: &Definitions,
    (reference, other): (&Slice, &Slice),
    metric: &MetricId,
    cost: Option<&MetricId>,
) -> Result<Compared, UseCaseError> {
    let find = |id: &MetricId| {
        definitions
            .metric(id)
            .ok_or_else(|| UseCaseError::UnknownMetric(id.clone()))
    };
    let rate = find(metric)?;
    let rate_of = |group: &Slice| {
        rate.rate_series(&input.records, group)
            .ok_or_else(|| UseCaseError::NotARate(metric.clone()))
    };
    let (reference_rate, other_rate) = (rate_of(reference)?, rate_of(other)?);
    let comparison = Comparison::new(&reference_rate, &other_rate)?;
    let reference_range = range_of(rate, &input.records, reference, &reference_rate);
    let other_range = range_of(rate, &input.records, other, &other_rate);
    let comparison = match cost {
        None => comparison,
        Some(cost) => {
            let value = find(cost)?;
            let value_of = |group: &Slice| {
                value
                    .value_series(&input.records, group)
                    .ok_or_else(|| UseCaseError::NotAValue(cost.clone()))
            };
            comparison.with_costs(
                (&reference_rate, &other_rate),
                (&value_of(reference)?, &value_of(other)?),
            )
        }
    };
    Ok(Compared {
        comparison,
        reference_range,
        other_range,
    })
}

/// The moment a before/after reading splits the units at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SplitPoint {
    /// The moment of an event, named with `--around`; with a scope, only
    /// the units of its condition are read, on both sides.
    Event(Event),
    /// A moment given as it is, with `--split-at`.
    Moment(Timestamp),
}

impl SplitPoint {
    /// The moment.
    #[must_use]
    pub fn at(&self) -> Timestamp {
        match self {
            Self::Event(event) => event.at,
            Self::Moment(at) => *at,
        }
    }
}

/// One before/after reading: the units before a moment against the units
/// from it on, split after the fact.
#[derive(Debug, Clone, PartialEq)]
pub struct BeforeAfterRow {
    /// The moment, and what it is.
    pub point: SplitPoint,
    /// The units before the moment (the reference) against those from it on
    /// (the other).
    pub comparison: Comparison,
    /// The time range of the units before the moment; `None` for none.
    pub before: Option<TimeRange>,
    /// The time range of the units from the moment on; `None` for none.
    pub after: Option<TimeRange>,
}

/// The result of `compare --around` and `compare --split-at`: records split
/// after the fact at moments, one row a moment, never a verdict.
#[derive(Debug, Clone, PartialEq)]
pub struct BeforeAfterReport {
    /// The slice the readings are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// The value metric whose change is shown beside each difference.
    pub cost: Option<MetricId>,
    /// One row a moment, in the order given.
    pub rows: Vec<BeforeAfterRow>,
}

/// The moments of the events named, in the order named.
///
/// # Errors
///
/// No event has one of the names.
pub fn split_points(events: &Events, names: &[String]) -> Result<Vec<SplitPoint>, UseCaseError> {
    names
        .iter()
        .map(|name| {
            events
                .named(name)
                .cloned()
                .map(SplitPoint::Event)
                .ok_or_else(|| UseCaseError::UnknownEvent(name.clone()))
        })
        .collect()
}

/// The units before each moment against the units from it on, on one rate
/// metric, each split by [`Slice::split_at`] (the split `--until` and
/// `--since` of the moment make) and compared by the code that compares
/// two groups. The rows are figures of records split after the fact: no
/// verdict.
///
/// # Errors
///
/// A metric named is not defined or of the wrong kind, a moment is outside
/// the period of the slice, or the slice already fixes the condition of an
/// event's scope.
pub fn compare_before_after(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    points: &[SplitPoint],
    metric: &MetricId,
    cost: Option<&MetricId>,
) -> Result<BeforeAfterReport, UseCaseError> {
    let mut rows = Vec::new();
    for point in points {
        let scoped = match point {
            SplitPoint::Event(Event {
                scope: Some(scope), ..
            }) => {
                if slice.fixes(&scope.key) {
                    return Err(UseCaseError::SplitInSlice(scope.key.clone()));
                }
                slice
                    .clone()
                    .with_condition(scope.key.clone(), scope.value.clone())
            }
            SplitPoint::Event(_) | SplitPoint::Moment(_) => slice.clone(),
        };
        let (before, after) = scoped.split_at(point.at())?;
        let compared = compare_slices(input, definitions, (&before, &after), metric, cost)?;
        rows.push(BeforeAfterRow {
            point: point.clone(),
            comparison: compared.comparison,
            before: compared.reference_range,
            after: compared.other_range,
        });
    }
    Ok(BeforeAfterReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        cost: cost.cloned(),
        rows,
    })
}
