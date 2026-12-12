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
//! - an experiment is about a rate, and the cost it names is a value.
//!
//! Whether a method fits a metric is decided here and nowhere else:
//! [`ChartDefinition::draw`] pairs a method with a series, and a use case or
//! an adapter never looks at the pair.

use std::collections::BTreeSet;
use std::fmt;

use super::chart::{
    Chart, ChartError, CusumSpec, MIN_REFERENCE_VALUE, RateChart, ReferencePeriod, ValueChart,
};
use super::compare::Experiment;
use super::estimate::Baseline;
use super::fact::Records;
use super::metric::{
    Counts, Metric, MetricId, MetricKind, MetricSeries, SeriesKey, ValueOf, Version, Which,
};
use super::slice::Slice;

/// The method of a chart: a closed set, so another method is a change inside
/// the chart module and here only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ChartMethod {
    /// The Bernoulli CUSUM, for a rate.
    BernoulliCusum(CusumSpec),
    /// The chart of individual values and moving ranges, for a value.
    Xmr,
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
            (MetricSeries::Value(series), ChartMethod::Xmr) => {
                Ok(Chart::Value(ValueChart::of(series, &self.reference)))
            }
            (MetricSeries::Rate(_), ChartMethod::Xmr)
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
            (MetricKind::Value { .. }, ChartMethod::Xmr) => MIN_REFERENCE_VALUE,
            (MetricKind::Rate { .. }, ChartMethod::Xmr)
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
        Ok(Self {
            metrics,
            charts,
            experiments,
        })
    }

    /// The definitions used when the user gave none: a rate for each lens
    /// that judged something in the records (the last judgement stands, the
    /// default baseline), named as the lens, and the values `cost` and
    /// `duration`. No chart and no experiment.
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
        for (name, of) in [("cost", ValueOf::Cost), ("duration", ValueOf::Duration)] {
            // A lens of the same name keeps the id.
            let taken = metrics.iter().any(|metric| metric.id.as_str() == name);
            if let (false, Ok(id), Some(version)) = (taken, MetricId::new(name), first) {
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
            Definitions::new(twice, Vec::new(), Vec::new()),
            Err(DefinitionsError::DuplicateMetric(_))
        ));
    }

    #[test]
    fn a_chart_of_an_undefined_metric_is_refused() {
        let chart = chart_of("missing", 8, ChartMethod::Xmr);
        assert!(matches!(
            Definitions::new(vec![cost_metric()], vec![chart], Vec::new()),
            Err(DefinitionsError::UnknownMetric { .. })
        ));
    }

    #[test]
    fn a_method_that_does_not_fit_its_metric_is_refused() {
        let value_chart_of_a_rate = chart_of("pass", 8, ChartMethod::Xmr);
        assert!(matches!(
            Definitions::new(
                vec![rate_metric("pass")],
                vec![value_chart_of_a_rate],
                Vec::new()
            ),
            Err(DefinitionsError::WrongKind { .. })
        ));
        let rate_chart_of_a_value = chart_of("cost", 30, cusum_from_reference());
        assert!(matches!(
            Definitions::new(vec![cost_metric()], vec![rate_chart_of_a_value], Vec::new()),
            Err(DefinitionsError::WrongKind { .. })
        ));
    }

    #[test]
    fn a_reference_period_that_can_never_be_long_enough_is_refused() {
        let short_value = chart_of("cost", 5, ChartMethod::Xmr);
        assert!(matches!(
            Definitions::new(vec![cost_metric()], vec![short_value], Vec::new()),
            Err(DefinitionsError::ReferenceTooShort { need: 8, .. })
        ));
        let short_rate = chart_of("pass", 10, cusum_from_reference());
        assert!(matches!(
            Definitions::new(vec![rate_metric("pass")], vec![short_rate], Vec::new()),
            Err(DefinitionsError::ReferenceTooShort { need: 20, .. })
        ));
    }

    #[test]
    fn a_chart_is_drawn_through_its_definition() {
        let records = records_of(&[true; 30]);
        let chart = chart_of("cost", 8, ChartMethod::Xmr);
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
}
