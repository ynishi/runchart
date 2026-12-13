//! The use cases: `report`, `chart`, `compare` and `analyse`.
//!
//! Each takes the input, the definitions and a slice, and gives a result
//! value that a view prints. The slice is an argument of every use case: the
//! whole and a part run the same code. A use case asks the domain for each
//! figure, chart and verdict and decides none of them.
//!
//! `analyse` runs the analyses of the definitions, whatever their method:
//!
//! ```text
//! AnalysisDefinition ──► target ──► metric: its series, or its units with
//!                           │                their factors
//!                           └─────► experiment: the two groups of its metric
//!                                   (assigned), as compare_experiments builds them
//!                                         │
//!                 Analysis (from the registry) ◄┘ ──► Finding ──► AnalysisRow
//! ```
//!
//! `analyse_one` runs one method by name on a metric, or on two groups split
//! by hand (not assigned), without a definitions file.
//!
//! Errors ([`UseCaseError`]):
//!
//! - `Source`: an input could not be used; see [`SourceError`];
//! - `Records`: two trials of the input have one id; give each its own;
//! - `UnknownExperiment`, `UnknownMetric`, `NotARate`, `NotAValue`: the
//!   command named something the definitions do not hold, or of the wrong
//!   kind; name one they do;
//! - `SplitInSlice`: the condition that splits the groups is already fixed by
//!   the slice; drop it from the slice;
//! - `Compare`, `Experiment`: a comparison was built or judged against a
//!   definition it is not of;
//! - `Params`: a method given by name does not exist, or its parameters are
//!   not what it takes; the error names the key;
//! - `WrongShape`: the method reads another kind of metric than the one
//!   named; name one of the kind it reads;
//! - `NeedsGroups`, `NotGroups`: a method that compares two groups was given
//!   none, or another method was given two; give or leave out the split.

use std::collections::BTreeMap;

use super::ports::{CostSource, DefinitionSource, FactSource, SourceError, Unpriced, Unread};
use crate::domain::analysis::{
    self, Analysis, FactorInput, Finding, Group, GroupAnalysis, GroupInput, Param, ParamError,
    RateInput, Shape, ValueInput,
};
use crate::domain::compare::{
    Comparison, DifferentDefinitions, Experiment, ExperimentError, ExperimentName, ExperimentState,
};
use crate::domain::definitions::{AnalysisDefinition, Definitions, Drawn, Target};
use crate::domain::fact::{
    AbsentReason, Amount, ConditionKey, DuplicateTrial, Measure, Records, RunKey, Trial, TrialId,
};
use crate::domain::metric::{Counts, Measurement, MetricId, SeriesKey};
use crate::domain::slice::Slice;

/// Why a use case could not give a result.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum UseCaseError {
    /// An input could not be used.
    #[error(transparent)]
    Source(#[from] SourceError),
    /// Two trials of the input have one id.
    #[error(transparent)]
    Records(#[from] DuplicateTrial),
    /// No experiment of that name is defined.
    #[error("no experiment named {0} is defined")]
    UnknownExperiment(String),
    /// No metric of that id is defined.
    #[error("no metric {0} is defined")]
    UnknownMetric(MetricId),
    /// The metric is a value; two groups are compared on a rate.
    #[error("the metric {0} is a value; two groups are compared on a rate")]
    NotARate(MetricId),
    /// The metric is a rate; the ratio of two groups is of a value.
    #[error("the metric {0} is a rate; the ratio of the costs is of a value")]
    NotAValue(MetricId),
    /// The slice already fixes the condition that splits the groups.
    #[error("the slice already fixes {0}, the condition that splits the groups")]
    SplitInSlice(ConditionKey),
    /// Two series of different definitions were to be compared.
    #[error(transparent)]
    Compare(#[from] DifferentDefinitions),
    /// An experiment was to judge a comparison that is not its own.
    #[error(transparent)]
    Experiment(#[from] ExperimentError),
    /// A method given by name does not exist, or its parameters are not what
    /// it takes.
    #[error(transparent)]
    Params(#[from] ParamError),
    /// The method reads another kind of metric than the one named.
    #[error("the method {method} reads {shape}, and the metric {metric} is not one")]
    WrongShape {
        /// The method.
        method: String,
        /// The metric named.
        metric: MetricId,
        /// What the method reads.
        shape: Shape,
    },
    /// The method compares two groups, and none were given.
    #[error(
        "the method {0} compares two groups: give the condition that splits them and the value of each group"
    )]
    NeedsGroups(String),
    /// The method does not compare two groups, and two were given.
    #[error("the method {0} does not compare two groups: leave out the condition that splits them")]
    NotGroups(String),
}

/// A cost that reached no trial.
#[derive(Debug, Clone, PartialEq)]
pub struct UnattributedCost {
    /// The run key no trial has.
    pub run: RunKey,
    /// The cost.
    pub amount: Amount,
}

/// What was read and what was not.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InputSummary {
    /// Lines read into a trial, a judgement or a cost.
    pub lines_read: usize,
    /// Lines that were not read.
    pub unread: Vec<Unread>,
    /// Costs that reached no trial.
    pub unattributed: Vec<UnattributedCost>,
    /// Runs the source of costs could give no cost for, each with why.
    pub unpriced: Vec<Unpriced>,
}

/// The records, with the account of how they were read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Input {
    /// The records.
    pub records: Records,
    /// What was read and what was not.
    pub summary: InputSummary,
}

/// Reads the facts and, when a source of costs is given, joins each cost to
/// the trials with its run key.
///
/// The cost of a run is counted once: the earliest trial of the run takes it,
/// and the run's other trials are marked as carried by that trial. When a
/// trial of the run already has a cost of its own in the records, the records
/// stand and the run's cost from the source is not used. A trial no cost
/// reaches stays absent with its reason, and a cost no trial takes is listed
/// as unattributed. A run the source could give no cost for is listed with
/// why, and a trial of it whose cost is absent takes that why as the reason.
///
/// # Errors
///
/// A source could not be used, or two trials have one id.
pub fn load(facts: &dyn FactSource, costs: Option<&dyn CostSource>) -> Result<Input, UseCaseError> {
    let facts = facts.facts()?;
    let mut summary = InputSummary {
        lines_read: facts.lines_read,
        unread: facts.unread,
        unattributed: Vec::new(),
        unpriced: Vec::new(),
    };
    let mut trials = facts.trials;
    if let Some(costs) = costs {
        let costs = costs.costs()?;
        summary.lines_read += costs.lines_read;
        summary.unread.extend(costs.unread);
        summary.unattributed = join_costs(&mut trials, costs.by_run);
        mark_unpriced(&mut trials, &costs.unpriced);
        summary.unpriced = costs.unpriced;
    }
    Ok(Input {
        records: Records::new(trials, facts.judgements)?,
        summary,
    })
}

/// A trial of a run without a cost, whose own cost is absent, is absent for
/// the reason the source gave.
fn mark_unpriced(trials: &mut [Trial], unpriced: &[Unpriced]) {
    let why: BTreeMap<&RunKey, &str> = unpriced
        .iter()
        .map(|run| (&run.run, run.reason.as_str()))
        .collect();
    for trial in trials {
        let Some(reason) = trial.run.as_ref().and_then(|run| why.get(run)).copied() else {
            continue;
        };
        if matches!(trial.cost, Measure::Absent(_))
            && let Ok(reason) = AbsentReason::new(reason)
        {
            trial.cost = Measure::Absent(reason);
        }
    }
}

fn join_costs(trials: &mut [Trial], mut by_run: BTreeMap<RunKey, Amount>) -> Vec<UnattributedCost> {
    let mut order: Vec<usize> = (0..trials.len()).collect();
    order.sort_by_key(|index| trials.get(*index).map(|trial| trial.at));
    let mut of_run: BTreeMap<RunKey, Vec<usize>> = BTreeMap::new();
    for index in order {
        if let Some(run) = trials.get(index).and_then(|trial| trial.run.clone()) {
            of_run.entry(run).or_default().push(index);
        }
    }
    for (run, indexes) in of_run {
        let Some(amount) = by_run.remove(&run) else {
            continue;
        };
        let has_its_own = indexes.iter().any(|index| {
            trials
                .get(*index)
                .is_some_and(|trial| matches!(trial.cost, Measure::Present(_)))
        });
        if has_its_own {
            continue;
        }
        let mut carrier: Option<TrialId> = None;
        for index in indexes {
            let Some(trial) = trials.get_mut(index) else {
                continue;
            };
            trial.cost = match &carrier {
                None => {
                    carrier = Some(trial.id.clone());
                    Measure::Present(amount)
                }
                Some(carrier) => Measure::Carried(carrier.clone()),
            };
        }
    }
    by_run
        .into_iter()
        .map(|(run, amount)| UnattributedCost { run, amount })
        .collect()
}

/// The definitions of a source, or the defaults for these records when no
/// source is given ([`Definitions::defaults_for`]).
///
/// # Errors
///
/// The source could not be used.
pub fn definitions(
    source: Option<&dyn DefinitionSource>,
    records: &Records,
) -> Result<Definitions, UseCaseError> {
    match source {
        Some(source) => Ok(source.definitions()?),
        None => Ok(Definitions::defaults_for(records)),
    }
}

/// The result of `report`.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The slice the figures are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// One row a metric, in the order defined.
    pub rows: Vec<Measurement>,
}

/// Each metric's figure over the slice.
#[must_use]
pub fn report(input: &Input, definitions: &Definitions, slice: &Slice) -> Report {
    Report {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows: definitions
            .metrics()
            .iter()
            .map(|metric| metric.figure(&input.records, slice))
            .collect(),
    }
}

/// The result of `chart`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartReport {
    /// The slice the charts are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// One row a chart, in the order defined.
    pub rows: Vec<Drawn>,
}

/// Each defined chart over the slice.
#[must_use]
pub fn chart(input: &Input, definitions: &Definitions, slice: &Slice) -> ChartReport {
    ChartReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows: definitions
            .charts()
            .map(|(chart, metric)| chart.draw(metric, &input.records, slice))
            .collect(),
    }
}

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
        let comparison = compare_split(input, definitions, slice, &split, experiment.metric())?;
        rows.push(CompareRow {
            kind: CompareKind::Experiment {
                name: experiment.name().clone(),
                state: experiment.judge(&comparison)?,
            },
            split,
            comparison,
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
            comparison: compare_split(input, definitions, slice, split, metric)?,
        }],
    })
}

fn compare_split(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    split: &Split,
    metric: &MetricId,
) -> Result<Comparison, UseCaseError> {
    if slice.fixes(&split.condition) {
        return Err(UseCaseError::SplitInSlice(split.condition.clone()));
    }
    let find = |id: &MetricId| {
        definitions
            .metric(id)
            .ok_or_else(|| UseCaseError::UnknownMetric(id.clone()))
    };
    let reference = slice
        .clone()
        .with_condition(split.condition.clone(), split.reference.clone());
    let other = slice
        .clone()
        .with_condition(split.condition.clone(), split.other.clone());
    let rate = find(metric)?;
    let rate_of = |group: &Slice| {
        rate.rate_series(&input.records, group)
            .ok_or_else(|| UseCaseError::NotARate(metric.clone()))
    };
    let comparison = Comparison::new(&rate_of(&reference)?, &rate_of(&other)?)?;
    let Some(cost) = &split.cost else {
        return Ok(comparison);
    };
    let value = find(cost)?;
    let value_of = |group: &Slice| {
        value
            .value_series(&input.records, group)
            .ok_or_else(|| UseCaseError::NotAValue(cost.clone()))
    };
    Ok(comparison.with_costs(&value_of(&reference)?, &value_of(&other)?))
}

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
struct Context<'a> {
    input: &'a Input,
    definitions: &'a Definitions,
    slice: &'a Slice,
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

fn run_defined(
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

fn run_on_metric(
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
            Analysis::Rate(_) | Analysis::Value(_) | Analysis::Factors(_) => wrong(),
        });
    }
    let records = &context.input.records;
    let slice = context.slice;
    let (key, counts, finding) = match analysis {
        Analysis::Rate(analysis) => {
            let series = metric.rate_series(records, slice).ok_or_else(wrong)?;
            let baseline = metric.baseline().ok_or_else(wrong)?;
            let finding = analysis.analyse(&RateInput {
                series: &series,
                baseline,
            });
            (series.key().clone(), series.counts(), finding)
        }
        Analysis::Value(analysis) => {
            let series = metric.value_series(records, slice).ok_or_else(wrong)?;
            let finding = analysis.analyse(&ValueInput { series: &series });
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
    };
    Ok(AnalysisRow {
        target: Target::Metric(id.clone()),
        groups: None,
        key,
        counts,
        finding,
    })
}

fn run_on_groups(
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
    let finding = analysis.analyse(&GroupInput {
        reference: Group {
            name: &split.reference,
            rate: &reference_rate,
            values: values.iter().map(|(id, series, _)| (*id, series)).collect(),
        },
        other: Group {
            name: &split.other,
            rate: &other_rate,
            values: values.iter().map(|(id, _, series)| (*id, series)).collect(),
        },
        assigned: groups.assigned,
    });
    Ok(AnalysisRow {
        target,
        key: reference_rate.key().clone(),
        counts: plus(reference_rate.counts(), other_rate.counts()),
        finding,
        groups: Some(groups),
    })
}

/// The counts of two groups together.
fn plus(one: Counts, other: Counts) -> Counts {
    Counts {
        selected: one.selected + other.selected,
        counted: one.counted + other.counted,
        no_judgement: one.no_judgement + other.no_judgement,
        absent_value: one.absent_value + other.absent_value,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::app::ports::{Costs, Facts};
    use crate::domain::estimate::Standing;
    use crate::domain::fact::AbsentReason;
    use crate::domain::fact::tests::{judgement, trial};
    use crate::domain::metric::Figure;

    struct Given(Facts);

    impl FactSource for Given {
        fn facts(&self) -> Result<Facts, SourceError> {
            Ok(self.0.clone())
        }
    }

    struct GivenCosts(Costs);

    impl CostSource for GivenCosts {
        fn costs(&self) -> Result<Costs, SourceError> {
            Ok(self.0.clone())
        }
    }

    fn grouped(group: &str, good: usize, total: usize, facts: &mut Facts) {
        let key = ConditionKey::new("group").unwrap();
        for index in 0..total {
            let unit = format!("{group}-{index}");
            let at = facts.trials.len() as i64;
            let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
            one.conditions.insert(key.clone(), group.to_owned());
            facts.trials.push(one);
            facts
                .judgements
                .push(judgement("review", &unit, index < good, at));
        }
    }

    fn input_of_two_groups() -> Input {
        let mut facts = Facts::default();
        grouped("control", 48, 80, &mut facts);
        grouped("treatment", 56, 70, &mut facts);
        load(&Given(facts), None).unwrap()
    }

    fn split(cost: Option<&str>) -> Split {
        Split {
            condition: ConditionKey::new("group").unwrap(),
            reference: "control".to_owned(),
            other: "treatment".to_owned(),
            cost: cost.map(|id| MetricId::new(id).unwrap()),
        }
    }

    fn absent() -> Measure<Amount> {
        Measure::Absent(AbsentReason::new("not recorded").unwrap())
    }

    fn joined(trials: Vec<Trial>, costs: &[(&str, f64)]) -> Input {
        let facts = Facts {
            trials,
            ..Facts::default()
        };
        let costs = Costs {
            by_run: costs
                .iter()
                .map(|(run, cost)| (RunKey::new(*run).unwrap(), Amount::new(*cost).unwrap()))
                .collect(),
            ..Costs::default()
        };
        load(&Given(facts), Some(&GivenCosts(costs))).unwrap()
    }

    fn of_run(id: &str, unit: &str, at: i64, run: &str, cost: Measure<Amount>) -> Trial {
        let mut one = trial(id, unit, "implement", at);
        one.run = Some(RunKey::new(run).unwrap());
        one.cost = cost;
        one
    }

    #[test]
    fn a_report_has_a_row_for_each_metric_with_its_counts() {
        let input = input_of_two_groups();
        let defined = definitions(None, &input.records).unwrap();
        let rows = report(&input, &defined, &Slice::whole()).rows;
        assert_eq!(rows.len(), 3);
        let Figure::Rate {
            estimate, standing, ..
        } = rows[0].figure
        else {
            panic!("a rate first");
        };
        assert_eq!((estimate.good, estimate.total), (104, 150));
        assert_eq!(standing, Standing::Below);
        assert_eq!(rows[0].counts.selected, 150);
    }

    #[test]
    fn the_counts_of_the_parts_add_up_to_the_whole() {
        let input = input_of_two_groups();
        let defined = definitions(None, &input.records).unwrap();
        let key = ConditionKey::new("group").unwrap();
        let part = |value: &str| {
            let slice = Slice::whole().with_condition(key.clone(), value);
            report(&input, &defined, &slice).rows[0].counts.counted
        };
        let whole = report(&input, &defined, &Slice::whole()).rows[0]
            .counts
            .counted;
        assert_eq!(part("control") + part("treatment"), whole);
    }

    #[test]
    fn groups_split_after_the_fact_get_figures_and_no_verdict() {
        let input = input_of_two_groups();
        let defined = definitions(None, &input.records).unwrap();
        let metric = MetricId::new("review").unwrap();
        let without = split(None);
        let compared =
            compare_groups(&input, &defined, &Slice::whole(), &without, &metric).unwrap();
        let row = &compared.rows[0];
        assert_eq!(row.kind, CompareKind::AfterTheFact);
        assert!((row.comparison.difference().unwrap().value - 0.2).abs() < 1e-9);
        assert_eq!(row.comparison.cost_ratio(), None);
        let with = split(Some("cost"));
        let compared = compare_groups(&input, &defined, &Slice::whole(), &with, &metric).unwrap();
        assert_eq!(compared.rows[0].comparison.cost_ratio(), Some(1.0));
    }

    #[test]
    fn the_metrics_of_a_comparison_are_checked() {
        let input = input_of_two_groups();
        let defined = definitions(None, &input.records).unwrap();
        let whole = Slice::whole();
        let review = MetricId::new("review").unwrap();
        let cost = MetricId::new("cost").unwrap();
        assert!(matches!(
            compare_groups(&input, &defined, &whole, &split(None), &cost),
            Err(UseCaseError::NotARate(_))
        ));
        assert!(matches!(
            compare_groups(&input, &defined, &whole, &split(Some("review")), &review),
            Err(UseCaseError::NotAValue(_))
        ));
        assert!(matches!(
            compare_groups(&input, &defined, &whole, &split(Some("missing")), &review),
            Err(UseCaseError::UnknownMetric(_))
        ));
    }

    #[test]
    fn a_slice_that_fixes_the_condition_of_the_split_is_refused() {
        let input = input_of_two_groups();
        let defined = definitions(None, &input.records).unwrap();
        let slice = Slice::whole().with_condition(ConditionKey::new("group").unwrap(), "control");
        let metric = MetricId::new("review").unwrap();
        assert!(matches!(
            compare_groups(&input, &defined, &slice, &split(None), &metric),
            Err(UseCaseError::SplitInSlice(_))
        ));
    }

    #[test]
    fn an_experiment_is_judged_only_at_its_count() {
        let input = input_of_two_groups();
        let defaults = Definitions::defaults_for(&input.records);
        let declare = |needed| {
            let experiment = Experiment::new(
                ExperimentName::new("prompt").unwrap(),
                ConditionKey::new("group").unwrap(),
                "control",
                "treatment",
                MetricId::new("review").unwrap(),
                needed,
            )
            .unwrap();
            Definitions::new(
                defaults.metrics().to_vec(),
                Vec::new(),
                vec![experiment],
                Vec::new(),
            )
            .unwrap()
        };
        let whole = Slice::whole();
        let below = compare_experiments(&input, &declare(75), &whole, None).unwrap();
        assert!(matches!(
            below.rows[0].kind,
            CompareKind::Experiment {
                state: ExperimentState::Collecting {
                    missing_other: 5,
                    ..
                },
                ..
            }
        ));
        let at = compare_experiments(&input, &declare(70), &whole, Some("prompt")).unwrap();
        assert!(matches!(
            at.rows[0].kind,
            CompareKind::Experiment {
                state: ExperimentState::Judged(_),
                ..
            }
        ));
        assert!(matches!(
            compare_experiments(&input, &declare(70), &whole, Some("other")),
            Err(UseCaseError::UnknownExperiment(_))
        ));
    }

    #[test]
    fn a_cost_is_joined_by_the_run_key_and_the_rest_is_unattributed() {
        let mut without_run = trial("t2", "u2", "implement", 2);
        without_run.cost = absent();
        let input = joined(
            vec![of_run("t1", "u1", 1, "r1", absent()), without_run],
            &[("r1", 2.5), ("r9", 4.0)],
        );
        let trials = input.records.trials();
        assert_eq!(trials[0].cost, Measure::Present(Amount::new(2.5).unwrap()));
        assert!(matches!(trials[1].cost, Measure::Absent(_)));
        assert_eq!(input.summary.unattributed.len(), 1);
        assert_eq!(
            input.summary.unattributed[0].run,
            RunKey::new("r9").unwrap()
        );
    }

    #[test]
    fn the_cost_of_a_run_with_several_trials_is_counted_once() {
        let input = joined(
            vec![
                of_run("t1", "u1", 1, "r1", absent()),
                of_run("t2", "u1", 2, "r1", absent()),
            ],
            &[("r1", 5.0)],
        );
        let trials = input.records.trials();
        assert_eq!(trials[0].cost, Measure::Present(Amount::new(5.0).unwrap()));
        assert_eq!(
            trials[1].cost,
            Measure::Carried(TrialId::new("t1").unwrap())
        );
        let defined = definitions(None, &input.records).unwrap();
        let cost = defined.metric(&MetricId::new("cost").unwrap()).unwrap();
        let series = cost.value_series(&input.records, &Slice::whole()).unwrap();
        assert_eq!(series.counts().counted, 1);
        assert!((series.points()[0].value.get() - 5.0).abs() < 1e-12);
    }

    #[test]
    fn a_cost_of_the_records_stands_over_the_cost_of_the_run() {
        let own = Measure::Present(Amount::new(3.0).unwrap());
        let input = joined(
            vec![
                of_run("t1", "u1", 1, "r1", absent()),
                of_run("t2", "u1", 2, "r1", own.clone()),
            ],
            &[("r1", 5.0)],
        );
        let trials = input.records.trials();
        assert!(matches!(trials[0].cost, Measure::Absent(_)));
        assert_eq!(trials[1].cost, own);
        assert!(input.summary.unattributed.is_empty());
    }

    #[test]
    fn a_run_without_a_price_is_listed_and_its_trials_say_why() {
        let facts = Facts {
            trials: vec![of_run("t1", "u1", 1, "r1", absent())],
            ..Facts::default()
        };
        let costs = Costs {
            unpriced: vec![Unpriced {
                run: RunKey::new("r1").unwrap(),
                reason: "the model m-x is not in the price table".to_owned(),
            }],
            ..Costs::default()
        };
        let input = load(&Given(facts), Some(&GivenCosts(costs))).unwrap();
        assert_eq!(input.summary.unpriced.len(), 1);
        assert!(matches!(
            &input.records.trials()[0].cost,
            Measure::Absent(why) if why.as_str().contains("m-x")
        ));
    }

    fn with_analyses(input: &Input, analyses: Vec<AnalysisDefinition>) -> Definitions {
        let defaults = Definitions::defaults_for(&input.records);
        let experiment = Experiment::new(
            ExperimentName::new("prompt").unwrap(),
            ConditionKey::new("group").unwrap(),
            "control",
            "treatment",
            MetricId::new("review").unwrap(),
            50,
        )
        .unwrap();
        Definitions::new(
            defaults.metrics().to_vec(),
            Vec::new(),
            vec![experiment],
            analyses,
        )
        .unwrap()
    }

    fn defined(target: Target, method: &str) -> AnalysisDefinition {
        AnalysisDefinition::new(target, method, BTreeMap::new()).unwrap()
    }

    #[test]
    fn analyse_runs_every_defined_analysis_in_order() {
        let input = input_of_two_groups();
        let review = Target::Metric(MetricId::new("review").unwrap());
        let prompt = Target::Experiment(ExperimentName::new("prompt").unwrap());
        let definitions = with_analyses(
            &input,
            vec![
                defined(review.clone(), "wilson"),
                defined(review, "by-factor"),
                defined(prompt, "newcombe"),
            ],
        );
        let report = analyse(&input, &definitions, &Slice::whole()).unwrap();
        let methods: Vec<&str> = report.rows.iter().map(|row| row.finding.method()).collect();
        assert_eq!(methods, ["wilson", "by-factor", "newcombe"]);
        assert_eq!(report.rows[0].counts.counted, 150);
        let groups = report.rows[2].groups.as_ref().unwrap();
        assert!(groups.assigned);
        assert_eq!(groups.split.other, "treatment");
        assert_eq!(report.rows[2].counts.counted, 150);
        // Assigned groups carry no note that they say nothing about cause.
        assert!(report.rows[2].finding.notes().is_empty());
    }

    #[test]
    fn one_method_runs_ad_hoc_on_a_metric_or_on_groups_split_by_hand() {
        let input = input_of_two_groups();
        let definitions = definitions(None, &input.records).unwrap();
        let whole = Slice::whole();
        let review = MetricId::new("review").unwrap();
        let given = BTreeMap::from([("n".to_owned(), Param::Number(10.0))]);
        let report = analyse_one(
            &input,
            &definitions,
            &whole,
            "window-rule",
            given,
            &review,
            None,
        )
        .unwrap();
        assert_eq!(report.rows[0].finding.method(), "window-rule");
        let by_hand = split(None);
        let report = analyse_one(
            &input,
            &definitions,
            &whole,
            "newcombe",
            BTreeMap::new(),
            &review,
            Some(&by_hand),
        )
        .unwrap();
        assert!(!report.rows[0].groups.as_ref().unwrap().assigned);
        assert!(!report.rows[0].finding.notes().is_empty());
        let one = |method: &str, metric: &MetricId, split: Option<&Split>| {
            analyse_one(
                &input,
                &definitions,
                &whole,
                method,
                BTreeMap::new(),
                metric,
                split,
            )
        };
        assert!(matches!(
            one("newcombe", &review, None),
            Err(UseCaseError::NeedsGroups(_))
        ));
        assert!(matches!(
            one("wilson", &review, Some(&by_hand)),
            Err(UseCaseError::NotGroups(_))
        ));
        assert!(matches!(
            one("wilson", &MetricId::new("cost").unwrap(), None),
            Err(UseCaseError::WrongShape { .. })
        ));
        assert!(matches!(
            one("no-such", &review, None),
            Err(UseCaseError::Params(_))
        ));
    }

    #[test]
    fn two_trials_of_one_id_fail_the_load() {
        let facts = Facts {
            trials: vec![trial("t1", "u1", "c", 1), trial("t1", "u2", "c", 2)],
            ..Facts::default()
        };
        assert!(matches!(
            load(&Given(facts), None),
            Err(UseCaseError::Records(_))
        ));
    }
}
