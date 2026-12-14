//! The definitions: what the user decided to measure.
//!
//! Metrics, baselines, charts and experiments are the user's decisions and
//! change more often than the code. They are kept apart from the records:
//! nothing computed is stored, and a changed definition is applied again to
//! the same records.
//!
//! Invariants, checked when [`Definitions`] is built:
//!
//! - the ids of the metrics are distinct;
//! - a chart and an experiment name a metric that is defined;
//! - a chart's method fits its metric (the Bernoulli CUSUM or the p chart
//!   for a rate, XmR for a value), and its reference period can hold the
//!   points the method needs (a p chart: at least one period);
//! - an experiment is about a rate, and the cost it names is a value;
//! - an experiment's condition is not a key derived from the time
//!   ([`DefinitionsError::PeriodCondition`]): groups that are periods came
//!   one after the other, and were not assigned;
//! - an analysis names a target that is defined, its shape fits the target
//!   (a rate or factor analysis takes a rate metric, a value analysis a value
//!   metric, a group analysis an experiment; a lens analysis has no target
//!   here and is refused), and every value metric a group analysis reads is
//!   defined and is a value.
//!
//! Whether a method fits a metric is decided here and nowhere else:
//! [`ChartDefinition::draw`] pairs a method with a series, and a use case or
//! an adapter never looks at the pair.
//!
//! ```text
//! [[analysis]] of the file ──► AnalysisDefinition::new ──► analysis::build
//!                                     │                      (parameters checked)
//!                                     ▼
//!                              Definitions::new ──► target defined? shape fits?
//! ```
//!
//! A chart has two sources and one value, built by one constructor,
//! [`ChartDefinition::from_keys`]: the definitions file hands it the keys of
//! a `[[chart]]` table, and `chart --metric` the keys of `--param`
//! ([`ChartDefinition::for_metric`]), with the baseline of `--baseline-until`,
//! `--baseline-first`, or [`ChartDefinition::default_reference`]. Which
//! method the keys make, and which keys exclude which, is decided there and
//! nowhere else ([`ChartKeysError`]); the keys of each method are read by
//! the method's own inputs in [`crate::domain::chart`]. The two sources
//! differ only in what keys that name no method make
//! ([`NoMethodNamed`]): XmR in the file, which does not look at the metric's
//! kind, and the default chart of the metric's kind on the command line.
//! The same keys give the same value but for its origin, and a chart is
//! drawn and printed from the value alone, so a chart of the command line
//! and the same chart written in a file print the same, but for the words
//! that name what to change (the options or the keys).
//!
//! ```text
//! [[chart]] of the file ──── keys ──┐
//!                                   ├─► ChartDefinition::from_keys ──► draw ──► Drawn
//! chart --metric ID --param K=V ────┘     (one value)
//! ```
//!
//! A chart named on the command line without a baseline takes the default
//! of its method ([`DEFAULT_BASELINE_RATE`] of a CUSUM: a tenth of the
//! series, at least 100 and at most 1000 points; [`DEFAULT_BASELINE_VALUE`]
//! of XmR: a tenth, at least 20 and at most 100; [`DEFAULT_BASELINE_PERIODS`]
//! of a p chart: 12 periods) as [`ReferencePeriod::Default`]: half a series
//! shorter than twice that, never under what the method needs, and the
//! chart says how the count was chosen and when it was shortened ([The
//! default baseline](crate::domain::chart#the-default-baseline)). A chart of
//! the definitions file always declares its baseline, and a baseline
//! declared there or given by an option does not move.
//!
//! A chart knows where it came from ([`ChartOrigin`]: the definitions file
//! or the command line), so that a refusal of it, here
//! ([`DefinitionsError::ReferenceTooShort`]) or when it is drawn, names what
//! the reader changes there: a key of the file, or an option.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::analysis::{self, Analysis, Param, ParamError, Params, Shape};
use super::chart::{
    Bounds, Chart, ChartError, ChartOrigin, CusumSpec, DefaultCount, MIN_REFERENCE_PERIODS,
    MIN_REFERENCE_VALUE, NoSideNamed, PChart, PeriodSpec, REFERENCE_SETTINGS, RateChart,
    ReferencePeriod, Scale, ValueChart,
};
use super::compare::{Experiment, ExperimentName};
use super::estimate::Baseline;
use super::fact::{ConditionKey, Records, ValueName};
use super::metric::{
    Counts, Metric, MetricId, MetricKind, MetricSeries, SeriesKey, ValueOf, Version, Which,
};
use super::period::{DerivedKey, TimeRange};
use super::slice::Slice;

/// What an analysis is run on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// A metric: a rate or a value.
    Metric(MetricId),
    /// An experiment: its two groups of its metric.
    Experiment(ExperimentName),
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Metric(metric) => write!(f, "the metric {metric}"),
            Self::Experiment(name) => write!(f, "the experiment {name}"),
        }
    }
}

/// An analysis the user defined: a method with its parameters, on a target.
///
/// Made only by [`AnalysisDefinition::new`], which builds the analysis
/// through [`analysis::build`]: a definition that exists can run. Two
/// definitions are equal when their target, method name and parameters are.
#[derive(Debug, Clone)]
pub struct AnalysisDefinition {
    target: Target,
    method: String,
    given: BTreeMap<String, Param>,
    analysis: Analysis,
}

impl AnalysisDefinition {
    /// Builds the analysis of a method name from the parameters given, for a
    /// target. Whether the target exists and fits is checked by
    /// [`Definitions::new`].
    ///
    /// # Errors
    ///
    /// See [`analysis::build`].
    pub fn new(
        target: Target,
        method: impl Into<String>,
        given: BTreeMap<String, Param>,
    ) -> Result<Self, ParamError> {
        let method = method.into();
        let analysis = analysis::build(&method, given.clone())?;
        Ok(Self {
            target,
            method,
            given,
            analysis,
        })
    }

    /// What it is run on.
    #[must_use]
    pub fn target(&self) -> &Target {
        &self.target
    }

    /// The name of its method.
    #[must_use]
    pub fn method(&self) -> &str {
        &self.method
    }

    /// The parameters given, as the definitions gave them.
    #[must_use]
    pub fn given(&self) -> &BTreeMap<String, Param> {
        &self.given
    }

    /// The analysis, ready to run.
    #[must_use]
    pub fn analysis(&self) -> &Analysis {
        &self.analysis
    }

    /// Checks the analysis against the metrics and experiments defined.
    fn check(
        &self,
        metrics: &[Metric],
        experiments: &[Experiment],
    ) -> Result<(), DefinitionsError> {
        let named_by = || format!("the analysis {} of {}", self.method, self.target);
        let find_metric = |id: &MetricId, named_by: &dyn Fn() -> String| {
            metrics
                .iter()
                .find(|metric| metric.id == *id)
                .ok_or_else(|| DefinitionsError::UnknownMetric {
                    named_by: named_by(),
                    metric: id.clone(),
                })
        };
        let shape = self.analysis.shape();
        let wrong_shape = || DefinitionsError::WrongShape {
            method: self.method.clone(),
            target: self.target.to_string(),
            shape,
        };
        match &self.target {
            Target::Metric(id) => {
                let metric = find_metric(id, &named_by)?;
                if !shape.fits(&metric.kind) {
                    return Err(wrong_shape());
                }
            }
            Target::Experiment(name) => {
                if !experiments
                    .iter()
                    .any(|experiment| experiment.name() == name)
                {
                    return Err(DefinitionsError::UnknownExperiment {
                        named_by: named_by(),
                        experiment: name.clone(),
                    });
                }
                if shape != Shape::Groups {
                    return Err(wrong_shape());
                }
            }
        }
        if let Analysis::Groups(groups) = &self.analysis {
            for id in groups.values() {
                if matches!(find_metric(&id, &named_by)?.kind, MetricKind::Rate { .. }) {
                    return Err(DefinitionsError::NotAValue {
                        named_by: named_by(),
                        metric: id,
                    });
                }
            }
        }
        Ok(())
    }
}

impl PartialEq for AnalysisDefinition {
    fn eq(&self, other: &Self) -> bool {
        self.target == other.target && self.method == other.method && self.given == other.given
    }
}

/// The method of a chart: a closed set, so another method is a change inside
/// the chart module and here only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChartMethod {
    /// The Bernoulli CUSUM, for a rate, on one side or both.
    BernoulliCusum(CusumSpec),
    /// The p chart, for a rate grouped by a derived period.
    PChart(PeriodSpec),
    /// The chart of individual values and moving ranges, for a value, on
    /// its scale.
    Xmr(Scale),
}

/// The baseline of a chart named on the command line without a declared
/// window, for a CUSUM of a rate: its first points, a tenth of the series
/// held between 100 and 1000, or half a series shorter than twice as many
/// ([`ReferencePeriod::Default`]). On a long series a tenth is its first
/// stretch of some length, not of a few minutes; a baseline that must not
/// move is given with `--baseline-first` or `--baseline-until`.
pub const DEFAULT_BASELINE_RATE: DefaultCount = DefaultCount::Tenth(Bounds::new(100, 1000));
/// The baseline of a chart named on the command line without a declared
/// window, for XmR: a tenth of the series held between 20 and 100, as
/// [`DEFAULT_BASELINE_RATE`] is for a CUSUM.
pub const DEFAULT_BASELINE_VALUE: DefaultCount = DefaultCount::Tenth(Bounds::new(20, 100));
/// The baseline of a chart named on the command line without a declared
/// window, for a p chart: its first 12 periods, or half fewer than 24.
pub const DEFAULT_BASELINE_PERIODS: DefaultCount = DefaultCount::Fixed(12);

/// The keys of a chart do not make one method. Each names the rule it
/// breaks, in the one wording both sources of a chart print; fix the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartKeysError {
    /// `period` (a p chart) with a key of another method.
    PeriodWithOthers,
    /// A key of a p chart (`min_units`, `limits`) without `period`.
    PeriodKeyWithoutPeriod {
        /// The key given.
        key: &'static str,
    },
    /// `scale` (XmR) with a key of the Bernoulli CUSUM.
    ScaleWithCusum,
    /// `p1_lower` without `side`: a chart without `side` watches the upper
    /// side only.
    LowerWithoutSide,
    /// `p0` or `arl0` without `p1` or `side`, where keys that name no method
    /// make XmR (the definitions file).
    NeedsP1,
}

impl fmt::Display for ChartKeysError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PeriodWithOthers => f.write_str(
                "a p chart (with \"period\") takes \"min_units\" and \"limits\" and none of \"p0\", \"p1\", \"p1_lower\", \"side\", \"arl0\" or \"scale\"",
            ),
            Self::PeriodKeyWithoutPeriod { key } => {
                write!(f, "{key:?} is a key of a p chart, with \"period\"")
            }
            Self::ScaleWithCusum => f.write_str(
                "\"scale\" is a key of a chart of a value (XmR), not of one with \"p1\", \"p1_lower\", \"side\", \"p0\" or \"arl0\"",
            ),
            Self::LowerWithoutSide => f.write_str(
                "\"p1_lower\" is of the lower side: give \"side\" (\"lower\" or \"both\")",
            ),
            Self::NeedsP1 => f.write_str("\"p0\" and \"arl0\" need \"p1\" or \"side\""),
        }
    }
}

impl std::error::Error for ChartKeysError {}

/// What keys of a chart that name no method make: the one difference
/// between the two sources of a chart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoMethodNamed {
    /// XmR: the definitions file, which reads the method from the chart's
    /// own keys and never from its metric. `p0` or `arl0` alone is refused
    /// ([`ChartKeysError::NeedsP1`]).
    Xmr,
    /// The Bernoulli CUSUM of the upper side, with the default shift: the
    /// default chart of a rate on the command line. `p0` and `arl0` alone
    /// are of that chart.
    DefaultCusum,
}

/// A chart could not be built from its keys: a key is not what the chart
/// takes, the keys do not make one method, or the chart does not fit its
/// metric.
#[derive(Debug, Clone, PartialEq)]
pub enum ChartParamsError {
    /// A parameter is missing, of the wrong kind, or not read by the chart.
    Param(ParamError),
    /// The keys do not make one method.
    Keys(ChartKeysError),
    /// The chart does not fit the metric, or its baseline cannot hold the
    /// points the method needs.
    Definition(DefinitionsError),
}

impl fmt::Display for ChartParamsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Param(error) => error.fmt(f),
            Self::Keys(error) => error.fmt(f),
            Self::Definition(error) => error.fmt(f),
        }
    }
}

impl From<ChartKeysError> for ChartParamsError {
    fn from(error: ChartKeysError) -> Self {
        Self::Keys(error)
    }
}

impl std::error::Error for ChartParamsError {}

impl From<ParamError> for ChartParamsError {
    fn from(error: ParamError) -> Self {
        Self::Param(error)
    }
}

impl From<DefinitionsError> for ChartParamsError {
    fn from(error: DefinitionsError) -> Self {
        Self::Definition(error)
    }
}

/// A chart of a metric.
#[derive(Debug, Clone, PartialEq)]
pub struct ChartDefinition {
    /// The metric charted.
    pub metric: MetricId,
    /// The reference period the limits come from.
    pub reference: ReferencePeriod,
    /// The method.
    pub method: ChartMethod,
    /// Where the chart came from: what a refusal of it names to change.
    pub origin: ChartOrigin,
}

/// A chart drawn, with what it is of and the counts its series rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    /// What the chart is of.
    pub key: SeriesKey,
    /// Where the chart came from: a refusal names what to change there
    /// ([`ChartError::words`]).
    pub origin: ChartOrigin,
    /// The counts the series rests on.
    pub counts: Counts,
    /// The span of the moments of the series' points; `None` for none. The
    /// events in it are the events in the series.
    pub range: Option<TimeRange>,
    /// The chart, or why it cannot be drawn.
    pub chart: Result<Chart, ChartError>,
}

impl ChartDefinition {
    /// Draws the chart of the metric over a slice. A method that does not
    /// fit the metric gives [`ChartError::WrongKind`]; [`Definitions`] holds
    /// no such chart.
    #[must_use]
    pub fn draw(&self, metric: &Metric, records: &Records, slice: &Slice) -> Drawn {
        let series = metric.series(records, slice);
        let chart = match (&series, &self.method) {
            (MetricSeries::Rate(series), ChartMethod::BernoulliCusum(spec)) => {
                RateChart::of(series, &self.reference, spec).map(Chart::Rate)
            }
            (MetricSeries::Rate(series), ChartMethod::PChart(spec)) => {
                let latest = metric.latest_trials(records, slice);
                PChart::of(series, &latest, slice.offset(), &self.reference, *spec)
                    .map(Chart::Period)
            }
            (MetricSeries::Value(series), ChartMethod::Xmr(scale)) => Ok(Chart::Value(
                ValueChart::of(series, &self.reference, *scale),
            )),
            (MetricSeries::Rate(_), ChartMethod::Xmr(_))
            | (MetricSeries::Value(_), ChartMethod::BernoulliCusum(_) | ChartMethod::PChart(_)) => {
                Err(ChartError::WrongKind)
            }
        };
        let range = match &series {
            MetricSeries::Rate(series) => TimeRange::of(series.points().iter().map(|p| p.at)),
            MetricSeries::Value(series) => TimeRange::of(series.points().iter().map(|p| p.at)),
        };
        Drawn {
            key: series.key().clone(),
            origin: self.origin,
            counts: series.counts(),
            range,
            chart,
        }
    }

    /// The chart its keys make, whatever their source: the one place a
    /// method is chosen from the keys and the keys that exclude each other
    /// are refused. The keys that name a method are `period` (the p chart,
    /// with `min_units` and `limits` and none of the keys of the other methods), `p1`,
    /// `p1_lower` and `side` (the Bernoulli CUSUM, with `p0` and `arl0`;
    /// `p1_lower` only with `side`), and `scale` (XmR). Keys that name no
    /// method make what `unnamed` says. Each method reads its own keys
    /// ([`CusumSpec::from_params`], [`PeriodSpec::from_params`],
    /// [`Scale::from_params`]), and a key left over is refused.
    ///
    /// The metric's kind is not looked at here: whether the method fits the
    /// metric is checked by [`Definitions::new`] for the file and by
    /// [`ChartDefinition::for_metric`] for the command line. `origin` says
    /// which of the two the keys came from, for the words of a refusal.
    ///
    /// # Errors
    ///
    /// The keys do not make one method ([`ChartKeysError`]), or a key is
    /// missing, not what its method takes, or read by no method
    /// ([`ParamError`]).
    pub fn from_keys(
        metric: MetricId,
        reference: ReferencePeriod,
        mut params: Params,
        unnamed: NoMethodNamed,
        origin: ChartOrigin,
    ) -> Result<Self, ChartParamsError> {
        let cusum_named = ["p1", "p1_lower", "side"]
            .into_iter()
            .any(|key| params.has(key));
        let cusum_keys = cusum_named || params.has("p0") || params.has("arl0");
        let scale = params.has("scale");
        let by_default = unnamed == NoMethodNamed::DefaultCusum && (cusum_keys || !scale);
        let cusum = cusum_named || by_default;
        let method = if params.has("period") {
            if cusum_keys || scale {
                return Err(ChartKeysError::PeriodWithOthers.into());
            }
            ChartMethod::PChart(PeriodSpec::from_params(&mut params)?)
        } else if let Some(key) = ["min_units", "limits"]
            .into_iter()
            .find(|key| params.has(key))
        {
            return Err(ChartKeysError::PeriodKeyWithoutPeriod { key }.into());
        } else if cusum {
            if scale {
                return Err(ChartKeysError::ScaleWithCusum.into());
            }
            if params.has("p1_lower") && !params.has("side") {
                return Err(ChartKeysError::LowerWithoutSide.into());
            }
            ChartMethod::BernoulliCusum(CusumSpec::from_params(
                &mut params,
                NoSideNamed::DefaultShift,
            )?)
        } else if cusum_keys {
            return Err(ChartKeysError::NeedsP1.into());
        } else {
            ChartMethod::Xmr(Scale::from_params(&mut params)?)
        };
        params.finish()?;
        Ok(Self {
            metric,
            reference,
            method,
            origin,
        })
    }

    /// The chart of a metric named on the command line: the chart its keys
    /// make ([`ChartDefinition::from_keys`]), where keys that name no method
    /// make the default chart of the metric's kind (the Bernoulli CUSUM of
    /// the upper side with the default shift for a rate, as `side =
    /// "upper"` without `p1` is in the definitions file; XmR for a value).
    /// That default is all this adds to the keys, so the chart is the same
    /// value a definitions file gives for the same keys, and it is drawn and
    /// printed by the same code.
    ///
    /// # Errors
    ///
    /// As [`ChartDefinition::from_keys`], or the chart does not fit the
    /// metric or its reference period.
    pub fn for_metric(
        metric: &Metric,
        reference: ReferencePeriod,
        given: BTreeMap<String, Param>,
    ) -> Result<Self, ChartParamsError> {
        let unnamed = match &metric.kind {
            MetricKind::Rate { .. } => NoMethodNamed::DefaultCusum,
            MetricKind::Value { .. } => NoMethodNamed::Xmr,
        };
        let chart = Self::from_keys(
            metric.id.clone(),
            reference,
            Params::new("chart", given),
            unnamed,
            ChartOrigin::CommandLine,
        )?;
        chart.check(metric)?;
        Ok(chart)
    }

    /// The reference period of a chart named on the command line without a
    /// declared window: [`ReferencePeriod::Default`] of
    /// [`DEFAULT_BASELINE_RATE`] for a CUSUM, [`DEFAULT_BASELINE_VALUE`] for
    /// XmR, [`DEFAULT_BASELINE_PERIODS`] for a p chart, each shortened to
    /// half a shorter series. Whether `period` is given decides between the
    /// two charts of a rate.
    #[must_use]
    pub fn default_reference(metric: &Metric, given: &BTreeMap<String, Param>) -> ReferencePeriod {
        ReferencePeriod::Default(match (&metric.kind, given.contains_key("period")) {
            (MetricKind::Rate { .. }, true) => DEFAULT_BASELINE_PERIODS,
            (MetricKind::Rate { .. }, false) => DEFAULT_BASELINE_RATE,
            (MetricKind::Value { .. }, _) => DEFAULT_BASELINE_VALUE,
        })
    }

    /// Checks the chart against its metric: the method fits, and the
    /// reference period can hold the points the method needs.
    fn check(&self, metric: &Metric) -> Result<(), DefinitionsError> {
        let need = match (&metric.kind, &self.method) {
            (MetricKind::Rate { .. }, ChartMethod::BernoulliCusum(spec)) => spec.min_reference(),
            // A p chart takes its centre from at least one whole period.
            (MetricKind::Rate { .. }, ChartMethod::PChart(_)) => MIN_REFERENCE_PERIODS,
            (MetricKind::Value { .. }, ChartMethod::Xmr(_)) => MIN_REFERENCE_VALUE,
            (MetricKind::Rate { .. }, ChartMethod::Xmr(_))
            | (MetricKind::Value { .. }, ChartMethod::BernoulliCusum(_) | ChartMethod::PChart(_)) =>
            {
                return Err(DefinitionsError::WrongKind {
                    named_by: "a chart".to_owned(),
                    metric: self.metric.clone(),
                });
            }
        };
        if self.reference.can_hold(need) {
            Ok(())
        } else {
            Err(DefinitionsError::ReferenceTooShort {
                metric: self.metric.clone(),
                need,
                origin: self.origin,
            })
        }
    }
}

/// What is wrong with a set of definitions. Each is fixed in the definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefinitionsError {
    /// Two metrics have the same id.
    DuplicateMetric(MetricId),
    /// A chart or an experiment names a metric that is not defined.
    UnknownMetric {
        /// What names it, such as "a chart".
        named_by: String,
        /// The metric named.
        metric: MetricId,
    },
    /// A chart's method does not fit its metric (a rate takes the Bernoulli
    /// CUSUM, with `p1`; a value takes XmR, without `p0`, `p1` or `arl0`), an
    /// experiment is about a value, or the cost an experiment names is a
    /// rate.
    WrongKind {
        /// What names the metric.
        named_by: String,
        /// The metric named.
        metric: MetricId,
    },
    /// The reference period of a chart declares fewer points than its method
    /// needs; the error names how to change it where the chart came from.
    ReferenceTooShort {
        /// The metric charted.
        metric: MetricId,
        /// The points the method needs.
        need: usize,
        /// Where the chart came from.
        origin: ChartOrigin,
    },
    /// An analysis names an experiment that is not defined.
    UnknownExperiment {
        /// What names it.
        named_by: String,
        /// The experiment named.
        experiment: ExperimentName,
    },
    /// An analysis reads another shape than its target gives: a rate or
    /// factor analysis takes a rate metric, a value analysis a value metric,
    /// a group analysis an experiment.
    WrongShape {
        /// The method.
        method: String,
        /// The target, in words.
        target: String,
        /// What the method reads.
        shape: Shape,
    },
    /// A group analysis reads a metric as a value, and the metric is a rate.
    NotAValue {
        /// What names the metric.
        named_by: String,
        /// The metric named.
        metric: MetricId,
    },
    /// An experiment splits its groups by a key derived from the time. The
    /// groups of a period (`@day`, `@week`, `@month`) came one after the
    /// other; those of an hour or a weekday (`@hour`, `@weekday`) differ by
    /// the time a unit was worked at. In neither case was a unit assigned
    /// to its group. Compare them as groups split after the fact
    /// (`compare --by @week`), or give the experiment a recorded condition.
    PeriodCondition {
        /// The experiment.
        experiment: ExperimentName,
        /// The derived key it names.
        key: ConditionKey,
    },
}

impl fmt::Display for DefinitionsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateMetric(metric) => write!(f, "two metrics have the id {metric}"),
            Self::UnknownMetric { named_by, metric } => {
                write!(
                    f,
                    "{named_by} names the metric {metric}, which is not defined"
                )
            }
            Self::WrongKind { named_by, metric } => write!(
                f,
                "{named_by} names the metric {metric}, whose kind it cannot use: a chart of a rate takes \"p1\", \"p1_lower\" or \"side\" (a CUSUM) or \"period\" (a p chart), a chart of a value takes none of those nor \"p0\" or \"arl0\", an experiment is about a rate and its cost is a value"
            ),
            Self::ReferenceTooShort {
                metric,
                need,
                origin,
            } => write!(
                f,
                "the chart of {metric} needs a reference period of at least {need} points; {}",
                origin.change(REFERENCE_SETTINGS)
            ),
            Self::UnknownExperiment {
                named_by,
                experiment,
            } => write!(
                f,
                "{named_by} names the experiment {experiment}, which is not defined"
            ),
            Self::WrongShape {
                method,
                target,
                shape,
            } => write!(
                f,
                "the method {method} reads {shape}, and {target} is not one: name a target of that kind (\"metric\" for a rate or a value, \"experiment\" for two groups; two lenses are given to the command agree)"
            ),
            Self::NotAValue { named_by, metric } => write!(
                f,
                "{named_by} reads the metric {metric} as a value, and it is a rate: name a value metric"
            ),
            Self::PeriodCondition { experiment, key } => {
                // A period follows another; an hour or a weekday recurs. In
                // neither case was a unit assigned to its group.
                let why = if DerivedKey::of(key).is_some_and(DerivedKey::is_period) {
                    "a period of time: groups that came one after the other were not assigned, and everything else that changed between the periods is in the difference"
                } else {
                    "a key derived from the time: the time a unit was worked at was not assigned, and everything else that differs between those times is in the difference"
                };
                write!(
                    f,
                    "the experiment {experiment} splits its groups by {key}, {why}; compare them as groups split after the fact (compare --by {key}), or give the experiment a recorded condition"
                )
            }
        }
    }
}

impl std::error::Error for DefinitionsError {}

/// Everything the user defined.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Definitions {
    metrics: Vec<Metric>,
    charts: Vec<ChartDefinition>,
    experiments: Vec<Experiment>,
    analyses: Vec<AnalysisDefinition>,
}

impl Definitions {
    /// Puts the definitions together and checks them against each other.
    ///
    /// # Errors
    ///
    /// See [`DefinitionsError`].
    pub fn new(
        metrics: Vec<Metric>,
        charts: Vec<ChartDefinition>,
        experiments: Vec<Experiment>,
        analyses: Vec<AnalysisDefinition>,
    ) -> Result<Self, DefinitionsError> {
        let mut seen = BTreeSet::new();
        for metric in &metrics {
            if !seen.insert(&metric.id) {
                return Err(DefinitionsError::DuplicateMetric(metric.id.clone()));
            }
        }
        let find = |id: &MetricId, named_by: &dyn Fn() -> String| {
            metrics
                .iter()
                .find(|metric| metric.id == *id)
                .ok_or_else(|| DefinitionsError::UnknownMetric {
                    named_by: named_by(),
                    metric: id.clone(),
                })
        };
        for chart in &charts {
            chart.check(find(&chart.metric, &|| "a chart".to_owned())?)?;
        }
        for experiment in &experiments {
            if DerivedKey::of(experiment.condition()).is_some() {
                return Err(DefinitionsError::PeriodCondition {
                    experiment: experiment.name().clone(),
                    key: experiment.condition().clone(),
                });
            }
            let named_by = || format!("the experiment {}", experiment.name());
            let wrong_kind = |metric: &MetricId| DefinitionsError::WrongKind {
                named_by: named_by(),
                metric: metric.clone(),
            };
            if matches!(
                find(experiment.metric(), &named_by)?.kind,
                MetricKind::Value { .. }
            ) {
                return Err(wrong_kind(experiment.metric()));
            }
            if let Some(cost) = experiment.cost()
                && matches!(find(cost, &named_by)?.kind, MetricKind::Rate { .. })
            {
                return Err(wrong_kind(cost));
            }
        }
        for analysis in &analyses {
            analysis.check(&metrics, &experiments)?;
        }
        Ok(Self {
            metrics,
            charts,
            experiments,
            analyses,
        })
    }

    /// The definitions used when the user gave none: a rate for each lens
    /// that judged something in the records (the last judgement stands, the
    /// default baseline), named as the lens, the values `cost` and
    /// `duration`, and a value for each named value a trial carries, named as
    /// the value. An id taken keeps the metric that took it first. No chart,
    /// no experiment and no analysis.
    #[must_use]
    pub fn defaults_for(records: &Records) -> Self {
        let first = Version::new(1);
        let lenses: BTreeSet<_> = records.judgements().iter().map(|j| &j.lens).collect();
        let mut metrics = Vec::new();
        for lens in lenses {
            if let (Ok(id), Some(version)) = (MetricId::new(lens.as_str()), first) {
                metrics.push(Metric {
                    id,
                    version,
                    selection: Slice::whole(),
                    kind: MetricKind::Rate {
                        lens: lens.clone(),
                        standing: Which::Last,
                        baseline: Baseline::default(),
                    },
                });
            }
        }
        let named: BTreeSet<&ValueName> = records
            .trials()
            .iter()
            .flat_map(|trial| trial.values.keys())
            .collect();
        let values = [ValueOf::Cost, ValueOf::Duration]
            .into_iter()
            .chain(named.into_iter().cloned().map(ValueOf::Named));
        for of in values {
            // A lens, or a value before it, of the same name keeps the id.
            let taken = metrics.iter().any(|metric| metric.id.as_str() == of.name());
            if let (false, Ok(id), Some(version)) = (taken, MetricId::new(of.name()), first) {
                metrics.push(Metric {
                    id,
                    version,
                    selection: Slice::whole(),
                    kind: MetricKind::Value { of },
                });
            }
        }
        Self {
            metrics,
            charts: Vec::new(),
            experiments: Vec::new(),
            analyses: Vec::new(),
        }
    }

    /// The metrics, in the order defined.
    #[must_use]
    pub fn metrics(&self) -> &[Metric] {
        &self.metrics
    }

    /// The metric of an id.
    #[must_use]
    pub fn metric(&self, id: &MetricId) -> Option<&Metric> {
        self.metrics.iter().find(|metric| metric.id == *id)
    }

    /// The charts with the metric each one charts, in the order defined.
    pub fn charts(&self) -> impl Iterator<Item = (&ChartDefinition, &Metric)> {
        // Every chart names a defined metric: `new` refuses any other.
        self.charts
            .iter()
            .filter_map(|chart| self.metric(&chart.metric).map(|metric| (chart, metric)))
    }

    /// The experiments, in the order defined.
    #[must_use]
    pub fn experiments(&self) -> &[Experiment] {
        &self.experiments
    }

    /// The experiment of a name.
    #[must_use]
    pub fn experiment(&self, name: &ExperimentName) -> Option<&Experiment> {
        self.experiments
            .iter()
            .find(|experiment| experiment.name() == name)
    }

    /// The analyses, in the order defined.
    #[must_use]
    pub fn analyses(&self) -> &[AnalysisDefinition] {
        &self.analyses
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::chart::ReferenceRate;
    use crate::domain::fact::Rate;
    use crate::domain::metric::tests::{cost_metric, rate_metric, records_of};

    fn chart_of(metric: &str, first: usize, method: ChartMethod) -> ChartDefinition {
        ChartDefinition {
            metric: MetricId::new(metric).unwrap(),
            reference: ReferencePeriod::First(first),
            method,
            origin: ChartOrigin::DefinitionsFile,
        }
    }

    fn cusum_from_reference() -> ChartMethod {
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        ChartMethod::BernoulliCusum(spec)
    }

    #[test]
    fn two_metrics_of_one_id_are_refused() {
        let twice = vec![rate_metric("pass"), rate_metric("pass")];
        assert!(matches!(
            Definitions::new(twice, Vec::new(), Vec::new(), Vec::new()),
            Err(DefinitionsError::DuplicateMetric(_))
        ));
    }

    #[test]
    fn a_chart_of_an_undefined_metric_is_refused() {
        let chart = chart_of("missing", 8, ChartMethod::Xmr(Scale::Linear));
        assert!(matches!(
            Definitions::new(vec![cost_metric()], vec![chart], Vec::new(), Vec::new()),
            Err(DefinitionsError::UnknownMetric { .. })
        ));
    }

    #[test]
    fn a_method_that_does_not_fit_its_metric_is_refused() {
        let value_chart_of_a_rate = chart_of("pass", 8, ChartMethod::Xmr(Scale::Linear));
        assert!(matches!(
            Definitions::new(
                vec![rate_metric("pass")],
                vec![value_chart_of_a_rate],
                Vec::new(),
                Vec::new()
            ),
            Err(DefinitionsError::WrongKind { .. })
        ));
        let rate_chart_of_a_value = chart_of("cost", 30, cusum_from_reference());
        assert!(matches!(
            Definitions::new(
                vec![cost_metric()],
                vec![rate_chart_of_a_value],
                Vec::new(),
                Vec::new()
            ),
            Err(DefinitionsError::WrongKind { .. })
        ));
    }

    #[test]
    fn a_reference_period_that_can_never_be_long_enough_is_refused() {
        let short_value = chart_of("cost", 5, ChartMethod::Xmr(Scale::Linear));
        assert!(matches!(
            Definitions::new(
                vec![cost_metric()],
                vec![short_value],
                Vec::new(),
                Vec::new()
            ),
            Err(DefinitionsError::ReferenceTooShort { need: 8, .. })
        ));
        let short_rate = chart_of("pass", 10, cusum_from_reference());
        assert!(matches!(
            Definitions::new(
                vec![rate_metric("pass")],
                vec![short_rate],
                Vec::new(),
                Vec::new()
            ),
            Err(DefinitionsError::ReferenceTooShort { need: 20, .. })
        ));
    }

    #[test]
    fn a_reference_too_short_names_what_to_change_where_the_chart_came_from() {
        let short_rate = chart_of("pass", 10, cusum_from_reference());
        let file = Definitions::new(
            vec![rate_metric("pass")],
            vec![short_rate],
            Vec::new(),
            Vec::new(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            file.ends_with(
                "needs a reference period of at least 20 points; change \"reference\" of the chart in the definitions file"
            ),
            "{file}"
        );
        let command_line = ChartDefinition::for_metric(
            &rate_metric("pass"),
            ReferencePeriod::First(5),
            BTreeMap::new(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            command_line.ends_with(
                "needs a reference period of at least 20 points; change it with --baseline-first or --baseline-until"
            ),
            "{command_line}"
        );
    }

    #[test]
    fn a_chart_is_drawn_through_its_definition() {
        let records = records_of(&[true; 30]);
        let chart = chart_of("cost", 8, ChartMethod::Xmr(Scale::Linear));
        let drawn = chart.draw(&cost_metric(), &records, &Slice::whole());
        assert_eq!(drawn.counts.counted, 30);
        assert!(matches!(drawn.chart, Ok(Chart::Value(_))));
        let mixed = chart.draw(&rate_metric("pass"), &records, &Slice::whole());
        assert_eq!(mixed.chart, Err(ChartError::WrongKind));
    }

    #[test]
    fn the_defaults_are_a_rate_for_each_lens_and_the_two_values() {
        let definitions = Definitions::defaults_for(&records_of(&[true, false]));
        let ids: Vec<&str> = definitions
            .metrics()
            .iter()
            .map(|metric| metric.id.as_str())
            .collect();
        assert_eq!(ids, vec!["review", "cost", "duration"]);
    }

    #[test]
    fn the_defaults_list_a_value_for_each_named_value() {
        use crate::domain::fact::tests::trial;
        use crate::domain::fact::{Amount, Measure};
        let mut one = trial("t1", "u1", "implement", 1);
        one.values.insert(
            ValueName::new("queue_wait").unwrap(),
            Measure::Present(Amount::new(1.0).unwrap()),
        );
        let records = Records::new(vec![one], Vec::new()).unwrap();
        let definitions = Definitions::defaults_for(&records);
        let last = definitions.metrics().last().unwrap();
        assert_eq!(last.id.as_str(), "queue_wait");
        assert!(matches!(
            &last.kind,
            MetricKind::Value { of: ValueOf::Named(name) } if name.as_str() == "queue_wait"
        ));
    }

    fn analysis_of(target: Target, method: &str) -> AnalysisDefinition {
        AnalysisDefinition::new(target, method, BTreeMap::new()).unwrap()
    }

    fn on_metric(id: &str) -> Target {
        Target::Metric(MetricId::new(id).unwrap())
    }

    #[test]
    fn an_analysis_names_a_defined_target_of_its_shape() {
        let metrics = || vec![rate_metric("pass"), cost_metric()];
        let define = |analysis| Definitions::new(metrics(), Vec::new(), Vec::new(), vec![analysis]);
        assert!(define(analysis_of(on_metric("pass"), "wilson")).is_ok());
        assert!(define(analysis_of(on_metric("cost"), "summary")).is_ok());
        assert!(matches!(
            define(analysis_of(on_metric("missing"), "wilson")),
            Err(DefinitionsError::UnknownMetric { .. })
        ));
        assert!(matches!(
            define(analysis_of(on_metric("cost"), "wilson")),
            Err(DefinitionsError::WrongShape { .. })
        ));
        assert!(matches!(
            define(analysis_of(on_metric("pass"), "summary")),
            Err(DefinitionsError::WrongShape { .. })
        ));
        assert!(matches!(
            define(analysis_of(on_metric("pass"), "newcombe")),
            Err(DefinitionsError::WrongShape { .. })
        ));
        let missing = Target::Experiment(ExperimentName::new("none").unwrap());
        assert!(matches!(
            define(analysis_of(missing, "newcombe")),
            Err(DefinitionsError::UnknownExperiment { .. })
        ));
    }

    #[test]
    fn an_experiment_on_a_period_of_time_is_refused() {
        let on = |key: &str| {
            Experiment::new(
                ExperimentName::new("weekly").unwrap(),
                ConditionKey::new(key).unwrap(),
                "2026-W49",
                "2026-W50",
                MetricId::new("pass").unwrap(),
                10,
            )
            .unwrap()
        };
        let define = |experiment| {
            Definitions::new(
                vec![rate_metric("pass")],
                Vec::new(),
                vec![experiment],
                Vec::new(),
            )
        };
        assert!(matches!(
            define(on("@week")),
            Err(DefinitionsError::PeriodCondition { ref key, .. }) if key.as_str() == "@week"
        ));
        let error = define(on("@day")).unwrap_err().to_string();
        assert!(error.contains("compare --by @day"), "{error}");
        // A recorded condition is read as before.
        assert!(define(on("group")).is_ok());
    }

    #[test]
    fn a_chart_of_the_command_line_is_the_value_a_file_gives() {
        let given = BTreeMap::from([
            ("p0".to_owned(), Param::Number(0.2)),
            ("p1".to_owned(), Param::Number(0.4)),
        ]);
        let named =
            ChartDefinition::for_metric(&rate_metric("pass"), ReferencePeriod::First(0), given)
                .unwrap();
        let spec = CusumSpec::from_definition(
            Some(Rate::new(0.2).unwrap()),
            Rate::new(0.4).unwrap(),
            None,
        )
        .unwrap();
        // The same value but for where it came from.
        assert_eq!(named.origin, ChartOrigin::CommandLine);
        assert_eq!(
            ChartDefinition {
                origin: ChartOrigin::DefinitionsFile,
                ..named
            },
            chart_of("pass", 0, ChartMethod::BernoulliCusum(spec))
        );
        // Without a parameter: the upper side with the default shift, as
        // `side = "upper"` without `p1`.
        let plain = ChartDefinition::for_metric(
            &rate_metric("pass"),
            ReferencePeriod::First(30),
            BTreeMap::new(),
        )
        .unwrap();
        let ChartMethod::BernoulliCusum(spec) = plain.method else {
            panic!("a CUSUM, not {:?}", plain.method);
        };
        assert_eq!(
            spec.shifts(),
            &crate::domain::chart::Watch::Upper(crate::domain::chart::Shift::Default)
        );
        // A value takes XmR; a period makes a p chart of a rate.
        let value =
            ChartDefinition::for_metric(&cost_metric(), ReferencePeriod::First(8), BTreeMap::new())
                .unwrap();
        assert_eq!(value.method, ChartMethod::Xmr(Scale::Linear));
        let weekly = BTreeMap::from([("period".to_owned(), Param::Text("@week".to_owned()))]);
        let p =
            ChartDefinition::for_metric(&rate_metric("pass"), ReferencePeriod::First(2), weekly)
                .unwrap();
        assert!(matches!(p.method, ChartMethod::PChart(spec) if spec.period() == DerivedKey::Week));
        // A key the chart does not read is refused, and so is a reference
        // too short for the method.
        let typo = BTreeMap::from([("p2".to_owned(), Param::Number(0.4))]);
        assert!(matches!(
            ChartDefinition::for_metric(&rate_metric("pass"), ReferencePeriod::First(30), typo),
            Err(ChartParamsError::Param(ParamError::UnknownKey { .. }))
        ));
        assert!(matches!(
            ChartDefinition::for_metric(
                &rate_metric("pass"),
                ReferencePeriod::First(5),
                BTreeMap::new()
            ),
            Err(ChartParamsError::Definition(
                DefinitionsError::ReferenceTooShort { .. }
            ))
        ));
        // The default baselines: a tenth of the series held within bounds,
        // and 12 periods of a p chart.
        assert_eq!(
            ChartDefinition::default_reference(&rate_metric("pass"), &BTreeMap::new()),
            ReferencePeriod::Default(DEFAULT_BASELINE_RATE)
        );
        assert_eq!(
            ChartDefinition::default_reference(&cost_metric(), &BTreeMap::new()),
            ReferencePeriod::Default(DEFAULT_BASELINE_VALUE)
        );
        let weekly = BTreeMap::from([("period".to_owned(), Param::Text("@week".to_owned()))]);
        assert_eq!(
            ChartDefinition::default_reference(&rate_metric("pass"), &weekly),
            ReferencePeriod::Default(DefaultCount::Fixed(12))
        );
    }

    #[test]
    fn the_keys_make_one_method_by_one_rule_whatever_their_source() {
        let keys = |pairs: &[(&str, Param)]| {
            pairs
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.clone()))
                .collect::<BTreeMap<String, Param>>()
        };
        let from_file = |pairs: &[(&str, Param)]| {
            ChartDefinition::from_keys(
                MetricId::new("pass").unwrap(),
                ReferencePeriod::First(30),
                Params::new("chart", keys(pairs)),
                NoMethodNamed::Xmr,
                ChartOrigin::DefinitionsFile,
            )
        };
        let from_command_line = |pairs: &[(&str, Param)]| {
            ChartDefinition::for_metric(
                &rate_metric("pass"),
                ReferencePeriod::First(30),
                keys(pairs),
            )
        };
        let day = || ("period", Param::Text("@day".to_owned()));
        for (pairs, refused) in [
            (
                vec![day(), ("p1", Param::Number(0.4))],
                ChartKeysError::PeriodWithOthers,
            ),
            (
                vec![("min_units", Param::Number(5.0))],
                ChartKeysError::PeriodKeyWithoutPeriod { key: "min_units" },
            ),
            (
                vec![("limits", Param::Text("laney".to_owned()))],
                ChartKeysError::PeriodKeyWithoutPeriod { key: "limits" },
            ),
            (
                vec![
                    day(),
                    ("limits", Param::Text("laney".to_owned())),
                    ("p0", Param::Number(0.2)),
                ],
                ChartKeysError::PeriodWithOthers,
            ),
            (
                vec![
                    ("p1", Param::Number(0.4)),
                    ("scale", Param::Text("log".to_owned())),
                ],
                ChartKeysError::ScaleWithCusum,
            ),
            (
                vec![("p1_lower", Param::Number(0.1))],
                ChartKeysError::LowerWithoutSide,
            ),
        ] {
            // The same rule, in the same words, from both sources.
            assert_eq!(
                from_file(&pairs),
                Err(ChartParamsError::Keys(refused)),
                "{pairs:?}"
            );
            assert_eq!(
                from_command_line(&pairs),
                Err(ChartParamsError::Keys(refused)),
                "{pairs:?}"
            );
        }
        // The one difference: what keys that name no method make. In the
        // file `p0` alone needs `p1` or `side`; on the command line it is
        // the default chart of a rate.
        let p0 = [("p0", Param::Number(0.2))];
        assert_eq!(
            from_file(&p0),
            Err(ChartParamsError::Keys(ChartKeysError::NeedsP1))
        );
        assert!(matches!(
            from_command_line(&p0).unwrap().method,
            ChartMethod::BernoulliCusum(_)
        ));
        assert_eq!(
            from_file(&[]).unwrap().method,
            ChartMethod::Xmr(Scale::Linear)
        );
        // A period of another name is refused with the key it is under.
        assert!(matches!(
            from_file(&[("period", Param::Text("@year".to_owned()))]),
            Err(ChartParamsError::Param(ParamError::Invalid { ref key, .. })) if key == "period"
        ));
    }

    #[test]
    fn a_p_chart_of_a_value_is_refused() {
        let spec = PeriodSpec::new(DerivedKey::Day, 20).unwrap();
        let chart = chart_of("cost", 2, ChartMethod::PChart(spec));
        assert!(matches!(
            Definitions::new(vec![cost_metric()], vec![chart], Vec::new(), Vec::new()),
            Err(DefinitionsError::WrongKind { .. })
        ));
    }

    #[test]
    fn two_analysis_definitions_are_equal_by_target_method_and_parameters() {
        let given = BTreeMap::from([("n".to_owned(), Param::Number(5.0))]);
        let one = AnalysisDefinition::new(on_metric("pass"), "window-rule", given.clone()).unwrap();
        let same = AnalysisDefinition::new(on_metric("pass"), "window-rule", given).unwrap();
        assert_eq!(one, same);
        assert_ne!(one, analysis_of(on_metric("pass"), "window-rule"));
    }
}
