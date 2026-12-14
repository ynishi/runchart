//! The use cases of `analyse`: every defined analysis, or one method on a metric or on the two groups of a split.

use super::*;

/// The groups of a group analysis, and how they came to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisGroups {
    /// The condition that splits them, and its value in each.
    pub split: Split,
    /// Whether an experiment declared before the work assigned them.
    pub assigned: bool,
}

/// One analysis run.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisRow {
    /// What it was run on.
    pub target: Target,
    /// The two groups, for a group analysis.
    pub groups: Option<AnalysisGroups>,
    /// What the series it read is of: the metric, its version, what its
    /// points are; for a group analysis, the rate compared.
    pub key: SeriesKey,
    /// The counts it rests on; for a group analysis, of both groups together.
    pub counts: Counts,
    /// The units among those with no judgement that lie in a cell where the
    /// lens of the rate judges no unit; empty for a value, and when the
    /// units lie in one cell.
    pub never_judged: NeverJudged,
    /// What the method found.
    pub finding: Finding,
}

/// The result of `analyse`.
#[derive(Debug, Clone, PartialEq)]
pub struct AnalysisReport {
    /// The slice the analyses are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// One row an analysis, in the order defined.
    pub rows: Vec<AnalysisRow>,
}

/// What every analysis run reads.
pub(super) struct Context<'a> {
    pub(super) input: &'a Input,
    pub(super) definitions: &'a Definitions,
    pub(super) slice: &'a Slice,
}

/// Each defined analysis over the slice.
///
/// # Errors
///
/// A target is not defined (the definitions are checked when built, so only
/// definitions put together by hand get here), or the slice already fixes the
/// condition that splits the groups of an experiment.
pub fn analyse(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
) -> Result<AnalysisReport, UseCaseError> {
    let context = Context {
        input,
        definitions,
        slice,
    };
    let rows = definitions
        .analyses()
        .iter()
        .map(|definition| run_defined(&context, definition))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(AnalysisReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows,
    })
}

/// One method, by name and with its parameters, on a metric; or, with a
/// split, on the two groups of a rate metric split by hand. Groups split by
/// hand are not assigned.
///
/// # Errors
///
/// The method does not exist or its parameters are not what it takes, the
/// metric is not defined or not of the kind the method reads, a group method
/// was given no split or another method one, or the slice already fixes the
/// condition of the split.
pub fn analyse_one(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    method: &str,
    given: BTreeMap<String, Param>,
    metric: &MetricId,
    split: Option<&Split>,
) -> Result<AnalysisReport, UseCaseError> {
    let built = analysis::build(method, given)?;
    let context = Context {
        input,
        definitions,
        slice,
    };
    let row = match (&built, split) {
        (Analysis::Groups(groups), Some(split)) => run_on_groups(
            &context,
            method,
            &**groups,
            metric,
            AnalysisGroups {
                split: split.clone(),
                assigned: false,
            },
            Target::Metric(metric.clone()),
        )?,
        (Analysis::Groups(_), None) => return Err(UseCaseError::NeedsGroups(method.to_owned())),
        (_, Some(_)) => return Err(UseCaseError::NotGroups(method.to_owned())),
        (other, None) => run_on_metric(&context, method, other, metric)?,
    };
    Ok(AnalysisReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows: vec![row],
    })
}

pub(super) fn run_defined(
    context: &Context<'_>,
    definition: &AnalysisDefinition,
) -> Result<AnalysisRow, UseCaseError> {
    let method = definition.method();
    match definition.target() {
        Target::Metric(metric) => run_on_metric(context, method, definition.analysis(), metric),
        Target::Experiment(name) => {
            let experiment = context
                .definitions
                .experiment(name)
                .ok_or_else(|| UseCaseError::UnknownExperiment(name.to_string()))?;
            let Analysis::Groups(analysis) = definition.analysis() else {
                return Err(UseCaseError::NotGroups(method.to_owned()));
            };
            let groups = AnalysisGroups {
                split: Split {
                    condition: experiment.condition().clone(),
                    reference: experiment.reference().to_owned(),
                    other: experiment.other().to_owned(),
                    cost: None,
                },
                assigned: true,
            };
            run_on_groups(
                context,
                method,
                &**analysis,
                experiment.metric(),
                groups,
                definition.target().clone(),
            )
        }
    }
}

pub(super) fn run_on_metric(
    context: &Context<'_>,
    method: &str,
    analysis: &Analysis,
    id: &MetricId,
) -> Result<AnalysisRow, UseCaseError> {
    let metric = context
        .definitions
        .metric(id)
        .ok_or_else(|| UseCaseError::UnknownMetric(id.clone()))?;
    // Whether the shape fits the metric is decided by `Shape::fits` alone;
    // past it, the use case only dispatches on the kind of analysis.
    let shape = analysis.shape();
    let wrong = || UseCaseError::WrongShape {
        method: method.to_owned(),
        metric: id.clone(),
        shape,
    };
    if !shape.fits(&metric.kind) {
        return Err(match analysis {
            Analysis::Groups(_) => UseCaseError::NeedsGroups(method.to_owned()),
            Analysis::Lenses(_) => UseCaseError::NeedsLenses(method.to_owned()),
            Analysis::Rate(_) | Analysis::Value(_) | Analysis::Factors(_) => wrong(),
        });
    }
    let records = &context.input.records;
    let slice = context.slice;
    let (key, counts, finding) = match analysis {
        Analysis::Rate(analysis) => {
            let series = metric.rate_series(records, slice).ok_or_else(wrong)?;
            let baseline = metric.baseline().ok_or_else(wrong)?;
            let rounds = metric.rate_rounds(records, slice).ok_or_else(wrong)?;
            let finding = analysis.analyse(&RateInput {
                series: &series,
                baseline,
                rounds: &rounds,
            });
            (series.key().clone(), series.counts(), finding)
        }
        Analysis::Value(analysis) => {
            let (series, conditions) = metric
                .value_series_with_conditions(records, slice)
                .ok_or_else(wrong)?;
            let finding = analysis.analyse(&ValueInput {
                series: &series,
                conditions: &conditions,
            });
            (series.key().clone(), series.counts(), finding)
        }
        Analysis::Factors(analysis) => {
            let (units, counts) = metric.factor_units(records, slice).ok_or_else(wrong)?;
            let baseline = metric.baseline().ok_or_else(wrong)?;
            let finding = analysis.analyse(&FactorInput {
                units: &units,
                baseline,
            });
            (metric.key(), counts, finding)
        }
        Analysis::Groups(_) => return Err(UseCaseError::NeedsGroups(method.to_owned())),
        Analysis::Lenses(_) => return Err(UseCaseError::NeedsLenses(method.to_owned())),
    };
    Ok(AnalysisRow {
        target: Target::Metric(id.clone()),
        groups: None,
        key,
        counts,
        never_judged: metric.never_judged(records, &[slice]),
        finding,
    })
}

pub(super) fn run_on_groups(
    context: &Context<'_>,
    method: &str,
    analysis: &dyn GroupAnalysis,
    metric: &MetricId,
    groups: AnalysisGroups,
    target: Target,
) -> Result<AnalysisRow, UseCaseError> {
    let split = &groups.split;
    if context.slice.fixes(&split.condition) {
        return Err(UseCaseError::SplitInSlice(split.condition.clone()));
    }
    let records = &context.input.records;
    let find = |id: &MetricId| {
        context
            .definitions
            .metric(id)
            .ok_or_else(|| UseCaseError::UnknownMetric(id.clone()))
    };
    let wrong = |id: &MetricId, shape: Shape| UseCaseError::WrongShape {
        method: method.to_owned(),
        metric: id.clone(),
        shape,
    };
    let reference = context
        .slice
        .clone()
        .with_condition(split.condition.clone(), split.reference.clone());
    let other = context
        .slice
        .clone()
        .with_condition(split.condition.clone(), split.other.clone());
    let rate = find(metric)?;
    let rate_of = |group: &Slice| {
        rate.rate_series(records, group)
            .ok_or_else(|| wrong(metric, Shape::Groups))
    };
    let (reference_rate, other_rate) = (rate_of(&reference)?, rate_of(&other)?);
    let ids = analysis.values();
    let mut values = Vec::new();
    for id in &ids {
        let value = find(id)?;
        let value_of = |group: &Slice| {
            value
                .value_series(records, group)
                .ok_or_else(|| wrong(id, Shape::Value))
        };
        values.push((id, value_of(&reference)?, value_of(&other)?));
    }
    // The groups of an experiment that do not overlap in time are read as
    // split after the fact, as `compare` reads them.
    let apart = match (&target, groups.assigned) {
        (Target::Experiment(name), true) => {
            context
                .definitions
                .experiment(name)
                .is_some_and(|experiment| {
                    matches!(
                        experiment.assignment(
                            range_of(rate, records, &reference, &reference_rate),
                            range_of(rate, records, &other, &other_rate),
                        ),
                        Assignment::ApartInTime { .. }
                    )
                })
        }
        _ => false,
    };
    let assigned = groups.assigned && !apart;
    let finding = analysis.analyse(&GroupInput {
        reference: analysis::ComparedGroup {
            name: &split.reference,
            rate: &reference_rate,
            values: values.iter().map(|(id, series, _)| (*id, series)).collect(),
            latest: rate.latest_trials(records, &reference),
        },
        other: analysis::ComparedGroup {
            name: &split.other,
            rate: &other_rate,
            values: values.iter().map(|(id, _, series)| (*id, series)).collect(),
            latest: rate.latest_trials(records, &other),
        },
        assigned,
    });
    let finding = if apart {
        finding.note(APART_IN_TIME)
    } else {
        finding
    };
    let key = reference_rate.key().clone();
    let counts = plus(reference_rate.counts(), other_rate.counts());
    // The two groups share no unit; their cells are read together.
    let never_judged = rate.never_judged(records, &[&reference, &other]);
    Ok(AnalysisRow {
        target,
        key,
        counts,
        never_judged,
        finding,
        groups: Some(AnalysisGroups { assigned, ..groups }),
    })
}

/// The counts of two groups together.
pub(super) fn plus(one: Counts, other: Counts) -> Counts {
    Counts {
        selected: one.selected + other.selected,
        counted: one.counted + other.counted,
        no_judgement: one.no_judgement + other.no_judgement,
        absent_value: one.absent_value + other.absent_value,
    }
}
