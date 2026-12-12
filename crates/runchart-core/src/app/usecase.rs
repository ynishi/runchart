//! The use cases: `report`, `chart` and `compare`.
//!
//! Each takes the input, the definitions and a slice, and gives a result
//! value that a view prints. The slice is an argument of every use case: the
//! whole and a part run the same code. A use case asks the domain for each
//! figure, chart and verdict and decides none of them.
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
//!   definition it is not of.

use std::collections::BTreeMap;

use super::ports::{CostSource, DefinitionSource, FactSource, SourceError, Unread};
use crate::domain::compare::{
    Comparison, DifferentDefinitions, Experiment, ExperimentError, ExperimentName, ExperimentState,
};
use crate::domain::definitions::{Definitions, Drawn};
use crate::domain::fact::{
    Amount, ConditionKey, DuplicateTrial, Measure, Records, RunKey, Trial, TrialId,
};
use crate::domain::metric::{Measurement, MetricId};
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
/// as unattributed.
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
    };
    let mut trials = facts.trials;
    if let Some(costs) = costs {
        let costs = costs.costs()?;
        summary.lines_read += costs.lines_read;
        summary.unread.extend(costs.unread);
        summary.unattributed = join_costs(&mut trials, costs.by_run);
    }
    Ok(Input {
        records: Records::new(trials, facts.judgements)?,
        summary,
    })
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
            Definitions::new(defaults.metrics().to_vec(), Vec::new(), vec![experiment]).unwrap()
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
