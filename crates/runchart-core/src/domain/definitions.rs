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
//! - a chart's method fits its metric (the Bernoulli CUSUM for a rate, XmR
//!   for a value), and its reference period can hold the points the method
//!   needs;
//! - an experiment is about a rate, and the cost it names is a value;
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

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::analysis::{self, Analysis, Param, ParamError, Shape};
use super::chart::{
    Chart, ChartError, CusumSpec, MIN_REFERENCE_VALUE, RateChart, ReferencePeriod, Scale,
    ValueChart,
};
use super::compare::{Experiment, ExperimentName};
use super::estimate::Baseline;
use super::fact::{Records, ValueName};
use super::metric::{
    Counts, Metric, MetricId, MetricKind, MetricSeries, SeriesKey, ValueOf, Version, Which,
};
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
    /// The Bernoulli CUSUM, for a rate.
    BernoulliCusum(CusumSpec),
    /// The chart of individual values and moving ranges, for a value, on
    /// its scale.
    Xmr(Scale),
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
}

/// A chart drawn, with what it is of and the counts its series rests on.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawn {
    /// What the chart is of.
    pub key: SeriesKey,
    /// The counts the series rests on.
    pub counts: Counts,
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
            (MetricSeries::Value(series), ChartMethod::Xmr(scale)) => Ok(Chart::Value(
                ValueChart::of(series, &self.reference, *scale),
            )),
            (MetricSeries::Rate(_), ChartMethod::Xmr(_))
            | (MetricSeries::Value(_), ChartMethod::BernoulliCusum(_)) => {
                Err(ChartError::WrongKind)
            }
        };
        Drawn {
            key: series.key().clone(),
            counts: series.counts(),
            chart,
        }
    }

    /// Checks the chart against its metric: the method fits, and the
    /// reference period can hold the points the method needs.
    fn check(&self, metric: &Metric) -> Result<(), DefinitionsError> {
        let need = match (&metric.kind, &self.method) {
            (MetricKind::Rate { .. }, ChartMethod::BernoulliCusum(spec)) => spec.min_reference(),
            (MetricKind::Value { .. }, ChartMethod::Xmr(_)) => MIN_REFERENCE_VALUE,
            (MetricKind::Rate { .. }, ChartMethod::Xmr(_))
            | (MetricKind::Value { .. }, ChartMethod::BernoulliCusum(_)) => {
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
    /// needs.
    ReferenceTooShort {
        /// The metric charted.
        metric: MetricId,
        /// The points the method needs.
        need: usize,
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
                "{named_by} names the metric {metric}, whose kind it cannot use: a chart of a rate takes \"p1\", a chart of a value takes no \"p0\", \"p1\" or \"arl0\", an experiment is about a rate and its cost is a value"
            ),
            Self::ReferenceTooShort { metric, need } => write!(
                f,
                "the chart of {metric} needs a reference period of at least {need} points"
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
    fn two_analysis_definitions_are_equal_by_target_method_and_parameters() {
        let given = BTreeMap::from([("n".to_owned(), Param::Number(5.0))]);
        let one = AnalysisDefinition::new(on_metric("pass"), "window-rule", given.clone()).unwrap();
        let same = AnalysisDefinition::new(on_metric("pass"), "window-rule", given).unwrap();
        assert_eq!(one, same);
        assert_ne!(one, analysis_of(on_metric("pass"), "window-rule"));
    }
}
