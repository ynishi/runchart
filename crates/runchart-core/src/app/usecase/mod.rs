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

use super::ports::{
    CostSource, DefinitionSource, FactSource, Origin, SourceError, Unpriced, Unread, UnreadKind,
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
use crate::domain::group::{Group, GroupOrder, grouping};
use crate::domain::metric::{
    Counts, Measurement, Metric, MetricId, NeverJudged, Series, SeriesKey, judged_by_both,
    never_judged_by_either,
};
use crate::domain::period::TimeRange;
use crate::domain::slice::{Judged, PeriodError, Slice, ValueBound};
use std::collections::BTreeMap;

mod agree;
mod analyse;
mod chart;
mod compare;
mod input;
mod report;

pub use agree::*;
pub use analyse::*;
pub use chart::*;
pub use compare::*;
pub use input::*;
pub use report::*;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
