//! The use cases: `report`, `chart`, `compare`, `analyse` and `agree`.
//!
//! Each takes the input, the definitions and a slice, and gives a result
//! value that a view prints. The slice is an argument of every use case: the
//! whole and a part run the same code, and a period (`--since`, `--until`)
//! or a key derived from the time (`@month`) is part of the slice, so every
//! use case takes it without knowing it. A use case asks the domain for each
//! figure, chart and verdict and decides none of them.
//!
//! `report` and `report_by` carry the judgement conditions of the slice that
//! no unit of it holds ([`Slice::unheld`]), so a view can say why the
//! figures rest on no unit without deciding it again.
//!
//! `report_by` gives the figure of `report` once for each group of a key:
//!
//! ```text
//! slice ──count_by(key)──► units by value ──grouping──► groups, in order
//!   for each metric, for each group: metric.figure(slice + group) ──► ByRow
//! ```
//!
//! `chart_with_signals` adds to `chart` the episodes of each chart's list of
//! signals, computed by the domain with the gap asked for. `chart_of_metric`
//! draws the chart of one metric named on the command line, built from the
//! metric's kind and the parameters as a definition would be
//! ([`ChartDefinition::for_metric`]), and drawn by the same code. `with_events`
//! adds the events in each chart's series and those within a distance
//! before each signal and episode:
//!
//! ```text
//! chart / chart_of_metric ──► ChartReport ──with_signals──► episodes
//!                                   └──────with_events───► events in the series,
//!                                                          before each signal
//! ```
//!
//! `compare_experiments` reads the time range of each group of an
//! experiment; an experiment whose groups do not overlap in time is reported
//! as [`CompareKind::ApartInTime`], with figures and no verdict, and an
//! analysis of it reads its groups as not assigned, with a note.
//!
//! `compare_before_after` reads the units before a moment against the units
//! from it on, for each moment given (an event of `--around`, or a moment of
//! `--split-at`): the split is [`Slice::split_at`], the split `--until` and
//! `--since` of the moment make, and the comparison is built by the code
//! that compares two groups, so a split at an event and the same split
//! written with dates give the same figures. The rows are records split
//! after the fact, and carry no verdict.
//!
//! ```text
//! event / moment ──► Slice::split_at ──► (before, after) ──compare_slices──► BeforeAfterRow
//! ```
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
//! by hand (not assigned), without a definitions file. A rate analysis gets
//! the series with each unit's rounds to its first good verdict, a group
//! analysis each group with the latest trial of each of its units (where a
//! unit's case is read); every method of the shape gets the same input.
//!
//! `agree` runs one lens method on two lenses over the units of the slice:
//!
//! ```text
//! slice ──judged_by_both(lens A, lens B)──► LensInput ──► Finding ──┐
//!                     └──────────────────► counts ──────────────────┴─► AgreementReport
//! ```
//!
//! Errors ([`UseCaseError`]):
//!
//! - `Source`: an input could not be used; see [`SourceError`];
//! - `Records`: two trials of the records have one id; give each its own.
//!   `load` does not fail on it: it keeps the first trial of an id and
//!   reports the later ones as unread lines;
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
//!   none, or another method was given two; give or leave out the split;
//! - `NeedsLenses`, `NotLenses`: a method that reads two lenses was given a
//!   metric, or `agree` was given a method of another shape; run a lens
//!   method with `agree`, and the others with `analyse`;
//! - `Chart`: a chart named on the command line was given a parameter it
//!   does not take, or does not fit its metric or its baseline; the error
//!   names the key or the reason;
//! - `UnknownEvent`: `--around` names an event the events file does not
//!   hold; name one it does;
//! - `SplitOutside`: the moment to split at is outside the slice's period
//!   (`--since`, `--until`); widen the period or pick another moment.

use std::collections::BTreeMap;

use super::ports::{
    CostSource, DefinitionSource, FactSource, Origin, SourceError, Unpriced, Unread,
};
use crate::domain::analysis::{
    self, Analysis, FactorInput, Finding, GroupAnalysis, GroupInput, LensInput, Param, ParamError,
    RateInput, Shape, ValueInput,
};
use crate::domain::chart::{Chart, Episode, RateRule, ReferencePeriod, ValueRule, episodes};
use crate::domain::compare::{
    APART_IN_TIME, Assignment, Comparison, DifferentDefinitions, Experiment, ExperimentError,
    ExperimentName, ExperimentState,
};
use crate::domain::definitions::{
    AnalysisDefinition, ChartDefinition, ChartParamsError, Definitions, Drawn, Target,
};
use crate::domain::event::{Distance, Event, Events};
use crate::domain::fact::{
    AbsentReason, Amount, ConditionKey, DuplicateTrial, Lens, Measure, Records, RejectedTrial,
    RunKey, SeenAgain, Timestamp, Trial, TrialId, Verdict,
};
use crate::domain::group::{Group, grouping};
use crate::domain::metric::{
    Counts, Measurement, Metric, MetricId, NeverJudged, Series, SeriesKey, judged_by_both,
    never_judged_by_either,
};
use crate::domain::period::TimeRange;
use crate::domain::slice::{Judged, PeriodError, Slice};

/// Why a use case could not give a result.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum UseCaseError {
    /// An input could not be used.
    #[error(transparent)]
    Source(#[from] SourceError),
    /// Two trials of the records have one id. [`load`] keeps the first trial
    /// of an id and reports the others as unread lines, so only records put
    /// together another way get here.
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
    /// The method reads two lenses, and a metric was given.
    #[error(
        "the method {0} reads two lenses over the units both judged: give the two lenses (the command agree) instead of a metric"
    )]
    NeedsLenses(String),
    /// Two lenses were given to a method that does not read them.
    #[error(
        "the method {0} does not read two lenses: name a method of that shape (`runchart methods` lists them)"
    )]
    NotLenses(String),
    /// A chart named on the command line could not be built.
    #[error(transparent)]
    Chart(#[from] ChartParamsError),
    /// No event of that name is in the events given.
    #[error("no event named {0} is in the events file")]
    UnknownEvent(String),
    /// The moment a before/after reading splits at is outside the period of
    /// the slice, so one side would be empty by construction.
    #[error("the moment to split at is outside the period of the slice: {0}")]
    SplitOutside(#[from] PeriodError),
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
    /// Lines that were not read, a second trial of an id among them.
    pub unread: Vec<Unread>,
    /// Of the lines not read, those that repeat an earlier trial exactly:
    /// harmless, no figure changes.
    pub repeated_trials: usize,
    /// Of the lines not read, those that carry another trial under the id of
    /// an earlier one: what they held is in no figure.
    pub conflicting_trials: usize,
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
/// The first trial of an id stands. A later trial of the same id is left out
/// by [`Records::keeping_first`] before any cost is joined, so it takes no
/// cost and moves none, and it becomes an unread line at its file and line:
/// `the same trial again` when it repeats the first exactly, `another trial
/// with the id of line N` otherwise (with the file of the first when it is
/// another). The summary counts the two apart
/// ([`InputSummary::repeated_trials`], [`InputSummary::conflicting_trials`]);
/// the rules of an id are stated in the doc of the records file adapter.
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
/// A source could not be used.
pub fn load(facts: &dyn FactSource, costs: Option<&dyn CostSource>) -> Result<Input, UseCaseError> {
    let facts = facts.facts()?;
    // Each trial goes in with where it was read, and a trial left out comes
    // back with its own origin and that of the first trial of its id.
    let trials = facts
        .trials
        .into_iter()
        .map(|read| (read.trial, read.origin))
        .collect();
    let (kept, rejected) = Records::keeping_first(trials, facts.judgements);
    let mut summary = InputSummary {
        lines_read: facts.lines_read.saturating_sub(rejected.len()),
        unread: facts.unread,
        ..InputSummary::default()
    };
    for one in &rejected {
        match one.seen {
            SeenAgain::SameTrial => summary.repeated_trials += 1,
            SeenAgain::OtherTrial => summary.conflicting_trials += 1,
        }
        summary.unread.push(rejected_line(one));
    }
    let (mut trials, judgements) = kept.into_parts();
    if let Some(costs) = costs {
        let costs = costs.costs()?;
        summary.lines_read += costs.lines_read;
        summary.unread.extend(costs.unread);
        summary.unattributed = join_costs(&mut trials, costs.by_run);
        mark_unpriced(&mut trials, &costs.unpriced);
        summary.unpriced = costs.unpriced;
    }
    Ok(Input {
        records: Records::new(trials, judgements)?,
        summary,
    })
}

/// The unread line of a trial left out for its id: where it was read, and
/// why, naming where the first trial of the id was read.
fn rejected_line(rejected: &RejectedTrial<Origin>) -> Unread {
    let (at, first) = (&rejected.at, &rejected.first);
    let of_first = if first.source == at.source {
        format!("line {}", first.line)
    } else {
        format!("line {} of {}", first.line, first.source)
    };
    let reason = match rejected.seen {
        SeenAgain::SameTrial => format!(
            "the same trial again (the trial {} of {of_first}); it is ignored",
            rejected.id
        ),
        SeenAgain::OtherTrial => format!(
            "another trial with the id of {of_first} ({id}); the trial of {of_first} stands and this one is not read, and judgements naming {id} count for the trial that stands: give each trial its own id",
            id = rejected.id
        ),
    };
    Unread {
        source: at.source.clone(),
        line: at.line,
        reason,
    }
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
    /// The judgement conditions of the slice that no unit of it holds; when
    /// there is one, every row rests on no unit.
    pub unheld: Vec<Judged>,
    /// One row a metric, in the order defined.
    pub rows: Vec<Measurement>,
}

/// Each metric's figure over the slice.
#[must_use]
pub fn report(input: &Input, definitions: &Definitions, slice: &Slice) -> Report {
    Report {
        slice: slice.clone(),
        input: input.summary.clone(),
        unheld: slice.unheld(&input.records),
        rows: definitions
            .metrics()
            .iter()
            .map(|metric| metric.figure(&input.records, slice))
            .collect(),
    }
}

/// One row of `report --by`: one metric over one group of the key.
#[derive(Debug, Clone, PartialEq)]
pub struct ByRow {
    /// The group.
    pub group: Group,
    /// The metric's figure over the units of the group.
    pub measurement: Measurement,
}

/// The result of `report --by`: every metric for each group of one key.
/// The groups were split after the fact.
#[derive(Debug, Clone, PartialEq)]
pub struct ByReport {
    /// The slice the figures are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// The judgement conditions of the slice that no unit of it holds; when
    /// there is one, every row rests on no unit.
    pub unheld: Vec<Judged>,
    /// The key the units are split by.
    pub key: ConditionKey,
    /// The fewest units a value needs to be a group of its own.
    pub min_units: u64,
    /// The groups, in the order shown: by their count of units, then `not
    /// recorded`, then the values folded.
    pub groups: Vec<Group>,
    /// For each metric in the order defined, a row for each group in the
    /// order of [`ByReport::groups`]. For each metric the rows add up to the
    /// units of the slice.
    pub rows: Vec<ByRow>,
}

/// Each metric's figure over each group of the units of the slice split by
/// a key: the same figure as `report`, once a group. A unit's group is the
/// value of the key at its latest trial; the groups are ordered and folded
/// by [`grouping`], from the units the slice selects.
///
/// # Errors
///
/// The slice already fixes the key.
pub fn report_by(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    key: &ConditionKey,
    min_units: u64,
) -> Result<ByReport, UseCaseError> {
    if slice.fixes(key) {
        return Err(UseCaseError::SplitInSlice(key.clone()));
    }
    let (counts, not_recorded) = slice.count_by(&input.records, key);
    let groups = grouping(&counts, not_recorded, min_units);
    let mut rows = Vec::new();
    for metric in definitions.metrics() {
        for group in &groups {
            let part = slice.clone().with_group(key.clone(), group.clone());
            rows.push(ByRow {
                group: group.clone(),
                measurement: metric.figure(&input.records, &part),
            });
        }
    }
    Ok(ByReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        unheld: slice.unheld(&input.records),
        key: key.clone(),
        min_units,
        groups,
        rows,
    })
}

/// The episodes of the signals of one chart, in the chart's own kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Episodes {
    /// Of a rate chart.
    Rate(Vec<Episode<RateRule>>),
    /// Of a value chart: of points to look at.
    Value(Vec<Episode<ValueRule>>),
}

/// The list of every chart's signals, asked for with `--signals`.
#[derive(Debug, Clone, PartialEq)]
pub struct Listing {
    /// Two signals are in one episode when fewer points than this lie
    /// between them.
    pub gap: usize,
    /// One entry a row of the report, in its order: the episodes of the
    /// chart, `None` for a chart that was not drawn.
    pub episodes: Vec<Option<Episodes>>,
}

/// The events of one chart: those in its series and those before its
/// signals.
#[derive(Debug, Clone, PartialEq)]
pub struct RowEvents {
    /// The events within the span of the chart's series.
    pub in_series: Vec<Event>,
    /// The events within the distance before the chart's first signal;
    /// empty without a signal.
    pub before_first: Vec<Event>,
    /// For each signal of the chart's list, in its order, the events within
    /// the distance before it.
    pub before_signals: Vec<Vec<Event>>,
    /// For each episode of the listing, in its order, the events within the
    /// distance before its first signal; empty without a listing.
    pub before_episodes: Vec<Vec<Event>>,
}

/// The events of every chart of a report, asked for with `--events`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartEvents {
    /// How far before a signal an event is listed beside it.
    pub distance: Distance,
    /// One entry a row of the report, in its order.
    pub rows: Vec<RowEvents>,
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
    /// The list of the signals with their episodes, when asked for.
    pub listing: Option<Listing>,
    /// The events beside the charts, when an events file was given.
    pub events: Option<ChartEvents>,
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
        listing: None,
        events: None,
    }
}

/// The chart of one metric named on the command line, without a
/// definitions file: the default chart of its kind, with what the
/// parameters set ([`ChartDefinition::for_metric`]) and the baseline given,
/// or the default baseline ([`ChartDefinition::default_reference`]). It is
/// drawn by the code that draws a defined chart, so the same chart written
/// in a definitions file gives the same report.
///
/// # Errors
///
/// The metric is not defined, or the chart could not be built from the
/// parameters.
pub fn chart_of_metric(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    metric: &MetricId,
    baseline: Option<ReferencePeriod>,
    given: BTreeMap<String, Param>,
) -> Result<ChartReport, UseCaseError> {
    let found = definitions
        .metric(metric)
        .ok_or_else(|| UseCaseError::UnknownMetric(metric.clone()))?;
    let reference = baseline.unwrap_or_else(|| ChartDefinition::default_reference(found, &given));
    let chart = ChartDefinition::for_metric(found, reference, given)?;
    Ok(ChartReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        rows: vec![chart.draw(found, &input.records, slice)],
        listing: None,
        events: None,
    })
}

/// Each defined chart over the slice, with the list of its signals and
/// their episodes: two signals are in one episode when fewer than `gap`
/// points looked at lie between them.
#[must_use]
pub fn chart_with_signals(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    gap: usize,
) -> ChartReport {
    with_signals(chart(input, definitions, slice), gap)
}

/// A chart report with the list of every chart's signals and their
/// episodes, computed by the domain with the gap asked for.
#[must_use]
pub fn with_signals(mut report: ChartReport, gap: usize) -> ChartReport {
    let found = report
        .rows
        .iter()
        .map(|row| match &row.chart {
            Ok(Chart::Rate(chart)) => chart
                .signals()
                .map(|signals| Episodes::Rate(episodes(&signals.list, gap))),
            Ok(Chart::Period(chart)) => chart
                .signals
                .as_ref()
                .map(|signals| Episodes::Rate(episodes(&signals.list, gap))),
            Ok(Chart::Value(chart)) => chart
                .signals
                .as_ref()
                .map(|signals| Episodes::Value(episodes(&signals.list, gap))),
            Err(_) => None,
        })
        .collect();
    report.listing = Some(Listing {
        gap,
        episodes: found,
    });
    report
}

/// The moments of a chart's signals, in the order of its list.
fn signal_moments(chart: &Chart) -> Vec<Timestamp> {
    match chart {
        Chart::Rate(chart) => chart
            .signals()
            .into_iter()
            .flat_map(|signals| signals.list.iter().map(|raised| raised.point.at))
            .collect(),
        Chart::Period(chart) => chart
            .signals
            .iter()
            .flat_map(|signals| signals.list.iter().map(|raised| raised.point.at))
            .collect(),
        Chart::Value(chart) => chart
            .signals
            .iter()
            .flat_map(|signals| signals.list.iter().map(|raised| raised.point.at))
            .collect(),
    }
}

/// The moments of the first signal of each episode of a listing.
fn episode_moments(episodes: Option<&Episodes>) -> Vec<Timestamp> {
    match episodes {
        Some(Episodes::Rate(found)) => found.iter().map(|e| e.first.point.at).collect(),
        Some(Episodes::Value(found)) => found.iter().map(|e| e.first.point.at).collect(),
        None => Vec::new(),
    }
}

/// A chart report with the events beside each chart: the events in its
/// series, and for its first signal, each signal and each episode of the
/// listing (when there is one), the events within `distance` before it, as
/// [`Events::before`] finds them. Call it after [`with_signals`] for the
/// episodes to have their events.
#[must_use]
pub fn with_events(mut report: ChartReport, events: &Events, distance: Distance) -> ChartReport {
    let owned = |found: Vec<&Event>| found.into_iter().cloned().collect::<Vec<Event>>();
    let rows = report
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let in_series = row
                .range
                .map(|range| owned(events.within(range)))
                .unwrap_or_default();
            let signals = row.chart.as_ref().map(signal_moments).unwrap_or_default();
            let before = |at: &Timestamp| owned(events.before(*at, distance));
            let listed = report
                .listing
                .as_ref()
                .and_then(|listing| listing.episodes.get(index))
                .and_then(Option::as_ref);
            RowEvents {
                in_series,
                before_first: signals.first().map(before).unwrap_or_default(),
                before_signals: signals.iter().map(before).collect(),
                before_episodes: episode_moments(listed).iter().map(before).collect(),
            }
        })
        .collect();
    report.events = Some(ChartEvents { distance, rows });
    report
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
struct Compared {
    comparison: Comparison,
    reference_range: Option<TimeRange>,
    other_range: Option<TimeRange>,
}

fn compare_split(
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
fn range_of(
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
fn compare_slices(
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

/// The result of `agree`: one lens analysis of two lenses over the slice.
#[derive(Debug, Clone, PartialEq)]
pub struct AgreementReport {
    /// The slice the lenses are compared over.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// The first lens.
    pub first: Lens,
    /// The second lens.
    pub second: Lens,
    /// The units of the slice (selected), those both lenses judged
    /// (counted) and the others (no judgement).
    pub counts: Counts,
    /// The units among those with no judgement that lie in a cell where one
    /// of the two lenses judges no unit; empty when the units lie in one
    /// cell.
    pub never_judged: NeverJudged,
    /// What the method found.
    pub finding: Finding,
}

/// One lens method, by name and with its parameters, on two lenses over the
/// units of the slice: the verdict of the standing judgement of each lens
/// for each unit, read with the default rule (the last judgement of each
/// lens stands, as `--judged` and `--reason` read it, whatever rule a metric
/// of the lens gives) by [`judged_by_both`]. The finding and the counts of
/// the report come from that one reading.
///
/// # Errors
///
/// The method does not exist, its parameters are not what it takes, or it
/// does not read two lenses.
pub fn agree(
    input: &Input,
    slice: &Slice,
    method: &str,
    given: BTreeMap<String, Param>,
    first: &Lens,
    second: &Lens,
) -> Result<AgreementReport, UseCaseError> {
    let Analysis::Lenses(analysis) = analysis::build(method, given)? else {
        return Err(UseCaseError::NotLenses(method.to_owned()));
    };
    let judged = judged_by_both(&input.records, slice, first, second);
    let finding = analysis.analyse(&LensInput {
        first,
        second,
        judged: &judged,
    });
    Ok(AgreementReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        first: first.clone(),
        second: second.clone(),
        counts: judged.counts(),
        never_judged: never_judged_by_either(&input.records, slice, first, second),
        finding,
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
    use crate::app::ports::{Costs, Facts, ReadTrial};
    use crate::domain::estimate::Standing;
    use crate::domain::fact::tests::{judgement, trial};
    use crate::domain::fact::{AbsentReason, Timestamp};
    use crate::domain::metric::Figure;
    use crate::domain::period::UtcOffset;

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

    /// Units of a group, each at the moment of its index within the group:
    /// two groups made this way overlap in time, as assigned groups do.
    fn grouped(group: &str, good: usize, total: usize, facts: &mut Facts) {
        let key = ConditionKey::new("group").unwrap();
        for index in 0..total {
            let unit = format!("{group}-{index}");
            let at = index as i64;
            let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
            one.conditions.insert(key.clone(), group.to_owned());
            add_trial(facts, one);
            facts
                .judgements
                .push(judgement("review", &unit, index < good, at));
        }
    }

    /// A trial with where it was read.
    fn read_at(trial: Trial, origin: Origin) -> ReadTrial {
        ReadTrial { trial, origin }
    }

    /// Hands a trial over as read on the next line of `records.jsonl`.
    fn add_trial(facts: &mut Facts, trial: Trial) {
        let line = facts.trials.len() + 1;
        facts.trials.push(read_at(trial, at("records.jsonl", line)));
    }

    /// Trials as read on the lines of `records.jsonl`, one a line from 1.
    fn read_in_order(trials: Vec<Trial>) -> Vec<ReadTrial> {
        let mut facts = Facts::default();
        for trial in trials {
            add_trial(&mut facts, trial);
        }
        facts.trials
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
            trials: read_in_order(trials),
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
            trials: read_in_order(vec![of_run("t1", "u1", 1, "r1", absent())]),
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

    /// The two groups, and five units with no group: 155 units in all.
    fn input_with_ungrouped() -> Input {
        let mut facts = Facts::default();
        grouped("control", 48, 80, &mut facts);
        grouped("treatment", 56, 70, &mut facts);
        for index in 0..5 {
            let unit = format!("none-{index}");
            let at = facts.trials.len() as i64;
            let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
            one.cost = Measure::Present(Amount::new(2.0).unwrap());
            add_trial(&mut facts, one);
            facts.judgements.push(judgement("review", &unit, true, at));
        }
        load(&Given(facts), None).unwrap()
    }

    #[test]
    fn report_by_gives_every_metric_for_each_group_and_the_rows_add_up() {
        let input = input_with_ungrouped();
        let defined = definitions(None, &input.records).unwrap();
        let key = ConditionKey::new("group").unwrap();
        let by = report_by(&input, &defined, &Slice::whole(), &key, 1).unwrap();
        assert_eq!(
            by.groups,
            [
                Group::Value("control".to_owned()),
                Group::Value("treatment".to_owned()),
                Group::NotRecorded
            ]
        );
        assert_eq!(by.rows.len(), defined.metrics().len() * 3);
        let whole = report(&input, &defined, &Slice::whole());
        for (index, row) in whole.rows.iter().enumerate() {
            let parts = &by.rows[index * 3..index * 3 + 3];
            assert!(parts.iter().all(|part| part.measurement.key == row.key));
            let selected: u64 = parts.iter().map(|p| p.measurement.counts.selected).sum();
            assert_eq!(selected, row.counts.selected, "{}", row.key);
            let counted: u64 = parts.iter().map(|p| p.measurement.counts.counted).sum();
            assert_eq!(counted, row.counts.counted, "{}", row.key);
        }
        // The cost: 80 x 1 + 70 x 1 + 5 x 2 = 160, the sum of the whole.
        let sum_of = |figure: &Figure| match figure {
            Figure::Value(summary) => summary.sum.unwrap(),
            Figure::Rate { .. } => panic!("a value"),
        };
        let cost_rows: Vec<&ByRow> = by
            .rows
            .iter()
            .filter(|row| row.measurement.key.metric.as_str() == "cost")
            .collect();
        let parts: f64 = cost_rows
            .iter()
            .map(|row| sum_of(&row.measurement.figure))
            .sum();
        let cost = whole
            .rows
            .iter()
            .find(|row| row.key.metric.as_str() == "cost")
            .unwrap();
        assert!((parts - 160.0).abs() < 1e-9);
        assert!((sum_of(&cost.figure) - 160.0).abs() < 1e-9);
        // With min_units 75 the treatment group is folded.
        let folded = report_by(&input, &defined, &Slice::whole(), &key, 75).unwrap();
        assert_eq!(folded.groups.len(), 3);
        assert!(matches!(folded.groups[2], Group::Folded(ref values) if values.len() == 1));
        // A slice that fixes the key is refused.
        let fixed = Slice::whole().with_condition(key.clone(), "control");
        assert!(matches!(
            report_by(&input, &defined, &fixed, &key, 1),
            Err(UseCaseError::SplitInSlice(_))
        ));
    }

    /// 2026-11-30T20:00:00Z.
    const NOV_30_20H: i64 = 1_796_068_800_000;
    const DAY: i64 = 86_400_000;

    #[test]
    fn two_months_are_compared_as_two_groups_and_follow_the_offset() {
        let mut facts = Facts::default();
        // Three units on 11-30 (two good), four on 12-02 (all good), UTC.
        for (index, (at, good)) in [
            (NOV_30_20H, true),
            (NOV_30_20H, true),
            (NOV_30_20H, false),
            (NOV_30_20H + 2 * DAY, true),
            (NOV_30_20H + 2 * DAY, true),
            (NOV_30_20H + 2 * DAY, true),
            (NOV_30_20H + 2 * DAY, true),
        ]
        .into_iter()
        .enumerate()
        {
            let unit = format!("u{index}");
            let one = trial(&format!("t{index}"), &unit, "implement", at);
            add_trial(&mut facts, one);
            facts.judgements.push(judgement("review", &unit, good, at));
        }
        let input = load(&Given(facts), None).unwrap();
        let defined = definitions(None, &input.records).unwrap();
        let months = Split {
            condition: ConditionKey::new("@month").unwrap(),
            reference: "2026-11".to_owned(),
            other: "2026-12".to_owned(),
            cost: None,
        };
        let review = MetricId::new("review").unwrap();
        let utc = compare_groups(&input, &defined, &Slice::whole(), &months, &review).unwrap();
        let row = &utc.rows[0];
        assert_eq!(row.kind, CompareKind::AfterTheFact);
        assert_eq!(
            (
                row.comparison.reference().good,
                row.comparison.reference().total
            ),
            (2, 3)
        );
        assert_eq!(row.comparison.other().total, 4);
        // At +09:00 the evening of 11-30 is in December.
        let tokyo = Slice::whole().with_offset(UtcOffset::from_minutes(540).unwrap());
        let shifted = compare_groups(&input, &defined, &tokyo, &months, &review).unwrap();
        assert_eq!(shifted.rows[0].comparison.reference().total, 0);
        assert_eq!(shifted.rows[0].comparison.other().total, 7);
        // A period from a date: since 12-01 keeps the four units of 12-02.
        let since = Slice::whole()
            .within(Some(Timestamp::from_millis(NOV_30_20H + DAY)), None)
            .unwrap();
        assert_eq!(report(&input, &defined, &since).rows[0].counts.selected, 4);
    }

    #[test]
    fn compare_and_utility_read_the_cost_over_the_same_units() {
        let key = ConditionKey::new("group").unwrap();
        let mut facts = Facts::default();
        // Four units judged in each group; the control group has two more
        // units with a cost of 100 and no verdict.
        for (group, costs, judged) in [
            ("control", [1.0, 2.0, 3.0, 4.0, 100.0, 100.0].as_slice(), 4),
            ("treatment", [2.0, 4.0, 6.0, 8.0].as_slice(), 4),
        ] {
            for (index, cost) in costs.iter().enumerate() {
                let unit = format!("{group}-{index}");
                let at = facts.trials.len() as i64;
                let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
                one.conditions.insert(key.clone(), group.to_owned());
                one.cost = Measure::Present(Amount::new(*cost).unwrap());
                add_trial(&mut facts, one);
                if index < judged {
                    facts.judgements.push(judgement("review", &unit, true, at));
                }
            }
        }
        let input = load(&Given(facts), None).unwrap();
        let defined = definitions(None, &input.records).unwrap();
        let review = MetricId::new("review").unwrap();
        let compared = compare_groups(
            &input,
            &defined,
            &Slice::whole(),
            &split(Some("cost")),
            &review,
        )
        .unwrap();
        let comparison = &compared.rows[0].comparison;
        // Medians 2.5 and 5 over the units with both; over every unit with
        // a cost the control median would be 3.5.
        assert_eq!(comparison.cost_ratio(), Some(2.0));
        let (reference, other) = comparison.cost_units().unwrap();
        assert_eq!(
            (reference.judged, reference.carrying, reference.with_both),
            (4, 6, 4)
        );
        assert_eq!(other.with_both, 4);
        let given = BTreeMap::from([("value_metric".to_owned(), Param::Text("cost".to_owned()))]);
        let utility = analyse_one(
            &input,
            &defined,
            &Slice::whole(),
            "utility",
            given,
            &review,
            Some(&split(None)),
        )
        .unwrap();
        let figure = |label: &str| {
            utility.rows[0]
                .finding
                .figures()
                .iter()
                .find(|figure| figure.label == label)
                .unwrap()
                .quantity
                .clone()
        };
        assert_eq!(
            figure("ratio of medians"),
            crate::domain::analysis::Quantity::scalar(2.0, crate::domain::analysis::Unit::Ratio)
        );
        let crate::domain::analysis::Quantity::Scalar { value, .. } = figure("change of the mean")
        else {
            panic!("a number");
        };
        assert!((value - comparison.cost_mean_change().unwrap()).abs() < 1e-9);
    }

    #[test]
    fn chart_with_signals_gives_the_episodes_of_each_chart() {
        use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
        use crate::domain::definitions::{ChartDefinition, ChartMethod};
        use crate::domain::fact::Rate;
        let mut facts = Facts::default();
        grouped("control", 20, 60, &mut facts);
        let input = load(&Given(facts), None).unwrap();
        let defaults = Definitions::defaults_for(&input.records);
        let spec = CusumSpec::new(
            ReferenceRate::Declared(Rate::new(0.2).unwrap()),
            Rate::new(0.4).unwrap(),
            370.0,
        )
        .unwrap();
        let charted = Definitions::new(
            defaults.metrics().to_vec(),
            vec![ChartDefinition {
                metric: MetricId::new("review").unwrap(),
                reference: ReferencePeriod::First(0),
                method: ChartMethod::BernoulliCusum(spec),
                origin: crate::domain::chart::ChartOrigin::DefinitionsFile,
            }],
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
        assert_eq!(chart(&input, &charted, &Slice::whole()).listing, None);
        let listed = chart_with_signals(&input, &charted, &Slice::whole(), 20);
        let listing = listed.listing.unwrap();
        assert_eq!(listing.gap, 20);
        let Some(Episodes::Rate(found)) = &listing.episodes[0] else {
            panic!("the episodes of a rate chart");
        };
        let Ok(Chart::Rate(drawn)) = &listed.rows[0].chart else {
            panic!("a rate chart");
        };
        let count = drawn.signals().unwrap().count;
        assert!(count >= 2);
        assert_eq!(
            found.iter().map(|episode| episode.count).sum::<usize>(),
            count
        );
    }

    #[test]
    fn a_chart_named_on_the_command_line_is_the_chart_a_definition_gives() {
        use crate::domain::chart::{CusumSpec, ReferencePeriod};
        use crate::domain::definitions::{ChartDefinition, ChartMethod};
        use crate::domain::fact::Rate;
        let mut facts = Facts::default();
        grouped("control", 20, 60, &mut facts);
        let input = load(&Given(facts), None).unwrap();
        let defaults = Definitions::defaults_for(&input.records);
        let review = MetricId::new("review").unwrap();
        let spec = CusumSpec::from_definition(
            Some(Rate::new(0.2).unwrap()),
            Rate::new(0.4).unwrap(),
            None,
        )
        .unwrap();
        let defined = Definitions::new(
            defaults.metrics().to_vec(),
            vec![ChartDefinition {
                metric: review.clone(),
                reference: ReferencePeriod::First(0),
                method: ChartMethod::BernoulliCusum(spec),
                origin: crate::domain::chart::ChartOrigin::DefinitionsFile,
            }],
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
        let given = BTreeMap::from([
            ("p0".to_owned(), Param::Number(0.2)),
            ("p1".to_owned(), Param::Number(0.4)),
        ]);
        let mut named = chart_of_metric(
            &input,
            &defaults,
            &Slice::whole(),
            &review,
            Some(ReferencePeriod::First(0)),
            given,
        )
        .unwrap();
        // The same report, but for where the chart came from.
        for row in &mut named.rows {
            assert_eq!(row.origin, crate::domain::chart::ChartOrigin::CommandLine);
            row.origin = crate::domain::chart::ChartOrigin::DefinitionsFile;
        }
        assert_eq!(named, chart(&input, &defined, &Slice::whole()));
        // Without a baseline, the default of a CUSUM, a tenth of these 60
        // held at the least of 100 points, shortened to half of them: 30,
        // above the 20 p0 needs.
        let plain = chart_of_metric(
            &input,
            &defaults,
            &Slice::whole(),
            &review,
            None,
            BTreeMap::new(),
        )
        .unwrap();
        let Ok(Chart::Rate(drawn)) = &plain.rows[0].chart else {
            panic!("a rate chart");
        };
        assert_eq!((drawn.reference_points(), drawn.looked_at()), (30, 30));
        let fitted = drawn.default_baseline().unwrap();
        assert_eq!(
            (fitted.count(), fitted.used(), fitted.series()),
            (100, 30, 60)
        );
        assert!(matches!(
            chart_of_metric(
                &input,
                &defaults,
                &Slice::whole(),
                &MetricId::new("missing").unwrap(),
                None,
                BTreeMap::new()
            ),
            Err(UseCaseError::UnknownMetric(_))
        ));
    }

    /// Four units of `control` on the first day, then four of `treatment`
    /// on the second: the groups do not overlap in time.
    fn input_one_group_after_the_other() -> Input {
        let key = ConditionKey::new("group").unwrap();
        let mut facts = Facts::default();
        for (group, day, good) in [
            ("control", 0, [true, true, false, false]),
            ("treatment", 1, [true, true, true, false]),
        ] {
            for (index, good) in good.into_iter().enumerate() {
                let unit = format!("{group}-{index}");
                let at = day * DAY + index as i64;
                let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
                one.conditions.insert(key.clone(), group.to_owned());
                add_trial(&mut facts, one);
                facts.judgements.push(judgement("review", &unit, good, at));
            }
        }
        load(&Given(facts), None).unwrap()
    }

    #[test]
    fn an_experiment_whose_groups_do_not_overlap_in_time_gets_no_verdict() {
        let input = input_one_group_after_the_other();
        let defaults = Definitions::defaults_for(&input.records);
        let experiment = Experiment::new(
            ExperimentName::new("prompt").unwrap(),
            ConditionKey::new("group").unwrap(),
            "control",
            "treatment",
            MetricId::new("review").unwrap(),
            1,
        )
        .unwrap();
        let review = Target::Experiment(ExperimentName::new("prompt").unwrap());
        let defined = Definitions::new(
            defaults.metrics().to_vec(),
            Vec::new(),
            vec![experiment],
            vec![defined(review, "newcombe")],
        )
        .unwrap();
        let compared = compare_experiments(&input, &defined, &Slice::whole(), None).unwrap();
        let CompareKind::ApartInTime {
            reference, other, ..
        } = &compared.rows[0].kind
        else {
            panic!("apart in time, not {:?}", compared.rows[0].kind);
        };
        assert_eq!(reference.last(), Timestamp::from_millis(3));
        assert_eq!(other.first(), Timestamp::from_millis(DAY));
        // An analysis of the experiment reads its groups as not assigned and
        // says why.
        let report = analyse(&input, &defined, &Slice::whole()).unwrap();
        let row = &report.rows[0];
        assert!(!row.groups.as_ref().unwrap().assigned);
        assert!(row.finding.notes().iter().any(|note| note == APART_IN_TIME));
    }

    #[test]
    fn a_split_at_an_event_gives_the_figures_of_the_same_split_by_dates() {
        use crate::domain::event::{EventName, Events};
        let input = input_one_group_after_the_other();
        let defined = definitions(None, &input.records).unwrap();
        let review = MetricId::new("review").unwrap();
        let moment = Timestamp::from_millis(DAY);
        let events = Events::new(vec![Event {
            at: moment,
            name: EventName::new("new-prompt").unwrap(),
            note: None,
            scope: None,
        }])
        .unwrap();
        let points = split_points(&events, &["new-prompt".to_owned()]).unwrap();
        let around =
            compare_before_after(&input, &defined, &Slice::whole(), &points, &review, None)
                .unwrap();
        let row = &around.rows[0];
        // Before: the four of the first day, 2 good; from the event on: the
        // four of the second day, 3 good.
        let before = report(
            &input,
            &defined,
            &Slice::whole().within(None, Some(moment)).unwrap(),
        );
        let after = report(
            &input,
            &defined,
            &Slice::whole().within(Some(moment), None).unwrap(),
        );
        let estimate = |report: &Report| match report.rows[0].figure {
            crate::domain::metric::Figure::Rate { estimate, .. } => estimate,
            crate::domain::metric::Figure::Value(_) => panic!("a rate"),
        };
        assert_eq!(row.comparison.reference(), &estimate(&before));
        assert_eq!(row.comparison.other(), &estimate(&after));
        assert_eq!(
            (row.comparison.reference().good, row.comparison.other().good),
            (2, 3)
        );
        // The same moment given as it is gives the same comparison.
        let dated = compare_before_after(
            &input,
            &defined,
            &Slice::whole(),
            &[SplitPoint::Moment(moment)],
            &review,
            None,
        )
        .unwrap();
        assert_eq!(dated.rows[0].comparison, row.comparison);
        assert_eq!(row.before.unwrap().last(), Timestamp::from_millis(3));
        assert!(matches!(
            split_points(&events, &["none".to_owned()]),
            Err(UseCaseError::UnknownEvent(_))
        ));
    }

    #[test]
    fn the_events_of_a_chart_are_those_in_its_series_and_before_its_signals() {
        use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
        use crate::domain::definitions::{ChartDefinition, ChartMethod};
        use crate::domain::event::{EventName, Events};
        use crate::domain::fact::Rate;
        // Twenty good units, then forty bad: the chart signals soon after
        // the event at the twentieth unit.
        let mut facts = Facts::default();
        grouped("control", 20, 60, &mut facts);
        let input = load(&Given(facts), None).unwrap();
        let defaults = Definitions::defaults_for(&input.records);
        let spec = CusumSpec::new(
            ReferenceRate::Declared(Rate::new(0.2).unwrap()),
            Rate::new(0.4).unwrap(),
            370.0,
        )
        .unwrap();
        let charted = Definitions::new(
            defaults.metrics().to_vec(),
            vec![ChartDefinition {
                metric: MetricId::new("review").unwrap(),
                reference: ReferencePeriod::First(0),
                method: ChartMethod::BernoulliCusum(spec),
                origin: crate::domain::chart::ChartOrigin::DefinitionsFile,
            }],
            Vec::new(),
            Vec::new(),
        )
        .unwrap();
        let event = |name: &str, at: i64| Event {
            at: Timestamp::from_millis(at),
            name: EventName::new(name).unwrap(),
            note: None,
            scope: None,
        };
        let events = Events::new(vec![event("change", 20), event("later", 1_000_000)]).unwrap();
        let distance = Distance::from_millis(10).unwrap();
        let report = with_events(
            with_signals(chart(&input, &charted, &Slice::whole()), 20),
            &events,
            distance,
        );
        let found = report.events.unwrap();
        let row = &found.rows[0];
        // The series spans 0 to 59: "later" is outside it.
        let names: Vec<&str> = row.in_series.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["change"]);
        // The first signal comes within 10 points of the change.
        assert_eq!(row.before_first.len(), 1);
        let Ok(Chart::Rate(drawn)) = &report.rows[0].chart else {
            panic!("a rate chart");
        };
        assert_eq!(row.before_signals.len(), drawn.signals().unwrap().count);
        assert!(!row.before_episodes.is_empty());
    }

    fn at(source: &str, line: usize) -> Origin {
        Origin {
            source: source.to_owned(),
            line,
        }
    }

    #[test]
    fn a_second_trial_of_an_id_is_an_unread_line_and_the_first_stands() {
        let mut conflict = trial("t1", "u2", "c", 2);
        conflict.cost = Measure::Present(Amount::new(9.0).unwrap());
        let facts = Facts {
            trials: vec![
                read_at(trial("t1", "u1", "c", 1), at("a.jsonl", 1)),
                read_at(trial("t2", "u3", "c", 3), at("a.jsonl", 2)),
                read_at(trial("t1", "u1", "c", 1), at("a.jsonl", 5)),
                read_at(conflict, at("b.jsonl", 1)),
            ],
            judgements: vec![judgement("review", "u1", true, 4)],
            lines_read: 5,
            unread: Vec::new(),
        };
        let input = load(&Given(facts), None).unwrap();
        let ids: Vec<&str> = input
            .records
            .trials()
            .iter()
            .map(|t| t.id.as_str())
            .collect();
        assert_eq!(ids, ["t1", "t2"]);
        assert_eq!(input.records.trials()[0].unit.as_str(), "u1");
        let summary = &input.summary;
        assert_eq!((summary.lines_read, summary.unread.len()), (3, 2));
        assert_eq!(
            (summary.repeated_trials, summary.conflicting_trials),
            (1, 1)
        );
        assert_eq!(
            (summary.unread[0].source.as_str(), summary.unread[0].line),
            ("a.jsonl", 5)
        );
        assert!(
            summary.unread[0]
                .reason
                .starts_with("the same trial again (the trial t1 of line 1)"),
            "{}",
            summary.unread[0].reason
        );
        assert_eq!(
            (summary.unread[1].source.as_str(), summary.unread[1].line),
            ("b.jsonl", 1)
        );
        assert!(
            summary.unread[1]
                .reason
                .starts_with("another trial with the id of line 1 of a.jsonl (t1)"),
            "{}",
            summary.unread[1].reason
        );
        // A judgement naming t1 counts for the trial that stands.
        assert!(
            summary.unread[1]
                .reason
                .contains("judgements naming t1 count for the trial that stands"),
            "{}",
            summary.unread[1].reason
        );
    }

    #[test]
    fn a_trial_left_out_for_its_id_takes_no_cost_of_its_run() {
        // A repeat of t1, then another trial under t1 of the same run that is
        // earlier than the first: were it read, it would take the cost of the
        // run and the first would be carried by it.
        let first = of_run("t1", "u1", 5, "r1", absent());
        let again = first.clone();
        let earlier = of_run("t1", "u9", 1, "r1", absent());
        let facts = Facts {
            trials: read_in_order(vec![first, again, earlier]),
            ..Facts::default()
        };
        let costs = Costs {
            by_run: BTreeMap::from([(RunKey::new("r1").unwrap(), Amount::new(4.0).unwrap())]),
            ..Costs::default()
        };
        let input = load(&Given(facts), Some(&GivenCosts(costs))).unwrap();
        let trials = input.records.trials();
        assert_eq!(trials.len(), 1);
        assert_eq!(trials[0].cost, Measure::Present(Amount::new(4.0).unwrap()));
        assert!(input.summary.unattributed.is_empty());
        // The trial left out is reported at its own line.
        assert_eq!(input.summary.unread[1].source, "records.jsonl");
        assert_eq!(input.summary.unread[1].line, 3);
    }

    #[test]
    fn agree_compares_two_lenses_over_the_units_of_the_slice() {
        let mut facts = Facts::default();
        // Four units: review and tests agree on u0 and u1, differ on u2; u3
        // is judged by review only.
        for (index, (review, tests)) in [
            (true, Some(true)),
            (false, Some(false)),
            (true, Some(false)),
            (true, None),
        ]
        .into_iter()
        .enumerate()
        {
            let unit = format!("u{index}");
            let at = index as i64 * 10;
            let one = trial(&format!("t{index}"), &unit, "implement", at);
            add_trial(&mut facts, one);
            facts
                .judgements
                .push(judgement("review", &unit, review, at));
            if let Some(tests) = tests {
                facts.judgements.push(judgement("tests", &unit, tests, at));
            }
        }
        let input = load(&Given(facts), None).unwrap();
        let (review, tests) = (Lens::new("review").unwrap(), Lens::new("tests").unwrap());
        let given = BTreeMap::from([("min_units".to_owned(), Param::Number(1.0))]);
        let report = agree(&input, &Slice::whole(), "agreement", given, &review, &tests).unwrap();
        assert_eq!(report.finding.method(), "agreement");
        assert_eq!(
            (
                report.counts.selected,
                report.counts.counted,
                report.counts.no_judgement
            ),
            (4, 3, 1)
        );
        assert_eq!(report.first, review);
        assert!(matches!(
            agree(
                &input,
                &Slice::whole(),
                "wilson",
                BTreeMap::new(),
                &review,
                &tests
            ),
            Err(UseCaseError::NotLenses(_))
        ));
        let definitions = definitions(None, &input.records).unwrap();
        assert!(matches!(
            analyse_one(
                &input,
                &definitions,
                &Slice::whole(),
                "agreement",
                BTreeMap::new(),
                &MetricId::new("review").unwrap(),
                None,
            ),
            Err(UseCaseError::NeedsLenses(_))
        ));
    }

    #[test]
    fn a_group_analysis_reads_the_case_of_each_unit_and_a_rate_analysis_its_rounds() {
        let key = ConditionKey::new("group").unwrap();
        let mut facts = Facts::default();
        // Twelve cases in both groups: control bad and treatment good in
        // every one of them.
        for index in 0..12 {
            for (group, good) in [("control", false), ("treatment", true)] {
                let unit = format!("{group}-{index}");
                let at = facts.trials.len() as i64;
                let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
                one.conditions.insert(key.clone(), group.to_owned());
                one.case = Some(crate::domain::fact::CaseId::new(format!("c{index}")).unwrap());
                add_trial(&mut facts, one);
                facts.judgements.push(judgement("review", &unit, good, at));
            }
        }
        let input = load(&Given(facts), None).unwrap();
        let definitions = definitions(None, &input.records).unwrap();
        let review = MetricId::new("review").unwrap();
        let report = analyse_one(
            &input,
            &definitions,
            &Slice::whole(),
            "paired",
            BTreeMap::new(),
            &review,
            Some(&split(None)),
        )
        .unwrap();
        let finding = &report.rows[0].finding;
        let pairs = finding
            .figures()
            .iter()
            .find(|f| f.label == "pairs")
            .unwrap();
        assert_eq!(pairs.quantity, crate::domain::analysis::Quantity::Count(12));
        // Split by hand: no conclusion.
        assert!(finding.conclusion().is_none());
        let rounds = analyse_one(
            &input,
            &definitions,
            &Slice::whole(),
            "rounds",
            BTreeMap::new(),
            &review,
            None,
        )
        .unwrap();
        let round_1 = &rounds.rows[0].finding.parts()[0];
        assert_eq!(round_1.heading, "round 1");
        assert_eq!(
            round_1.figures[0].quantity,
            crate::domain::analysis::Quantity::Count(12)
        );
    }
}
