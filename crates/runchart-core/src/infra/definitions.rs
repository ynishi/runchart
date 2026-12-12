//! The definitions file, version 1: TOML.
//!
//! ```toml
//! v = 1
//!
//! [[metric]]
//! id = "review-pass"
//! version = 1
//! kind = "rate"            # the proportion of units a lens judged good
//! lens = "review"
//! standing = "last"        # which judgement stands for a unit: "last" (default) or "first"
//! cell = "implement"       # optional: only trials of this cell
//! where = { model = "m" }  # optional: only trials with these conditions
//! baseline = 0.8           # optional: the line the rate is read against (default 0.8)
//!
//! [[metric]]
//! id = "cost"
//! version = 1
//! kind = "value"
//! of = "cost"              # "cost" or "duration"
//!
//! [[chart]]
//! metric = "review-pass"
//! reference = { first = 30 }   # or { until = "2026-12-01T00:00:00Z" }
//! p1 = 0.4                     # the rate of failure to detect
//! p0 = 0.2                     # optional: the reference rate of failure;
//!                              # left out, it is taken from the reference period
//! arl0 = 370                   # optional: the average number of observations
//!                              # to a false signal (default 370)
//!
//! [[chart]]
//! metric = "cost"
//! reference = { first = 20 }
//!
//! [[experiment]]
//! name = "new-prompt"
//! condition = "group"
//! reference = "control"
//! other = "treatment"
//! metric = "review-pass"
//! needed = 50                  # the count each group needs before a verdict
//! cost = "cost"                # optional: a value metric whose ratio between
//!                              # the groups is shown beside the difference
//! ```
//!
//! The method of a chart is read from the chart's own keys, and from nothing
//! else: with `p1` it is the Bernoulli CUSUM, with none of `p0`, `p1` and
//! `arl0` it is XmR, and `p0` or `arl0` without `p1` is refused. Whether that
//! method fits the metric (the Bernoulli CUSUM for a rate, XmR for a value)
//! is decided by [`Definitions::new`] alone; this adapter does not look at
//! the metric's kind.
//!
//! Invariants:
//!
//! - a file of another version is refused;
//! - a metric without a version is refused;
//! - a key the form does not have is refused, and the error names it;
//! - a `baseline` on a value metric is refused;
//! - the definitions are checked against each other by
//!   [`Definitions::new`] before they are handed over.
//!
//! Errors are [`SourceError::Invalid`], with the reason: the TOML parser's
//! message (with the line), the metric, chart or experiment and what is wrong
//! with it, or the check of [`Definitions::new`]. Fix the file.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::time;
use crate::app::ports::{DefinitionSource, SourceError};
use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
use crate::domain::compare::{Experiment, ExperimentName};
use crate::domain::definitions::{ChartDefinition, ChartMethod, Definitions};
use crate::domain::estimate::Baseline;
use crate::domain::fact::{Cell, ConditionKey, Lens, Rate};
use crate::domain::metric::{Metric, MetricId, MetricKind, ValueOf, Version, Which};
use crate::domain::slice::Slice;

/// The version of the form this adapter reads.
pub const VERSION: u32 = 1;

/// The average number of observations to a false signal used when a chart
/// with `p1` does not give `arl0`.
pub const DEFAULT_ARL0: f64 = 370.0;

/// A definitions file of version 1.
#[derive(Debug, Clone)]
pub struct TomlDefinitions {
    path: PathBuf,
}

impl TomlDefinitions {
    /// The file to read.
    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl DefinitionSource for TomlDefinitions {
    fn definitions(&self) -> Result<Definitions, SourceError> {
        let text = super::read(&self.path)?;
        parse(&text).map_err(|reason| SourceError::Invalid {
            path: self.path.display().to_string(),
            reason,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDto {
    v: u32,
    #[serde(default)]
    metric: Vec<MetricDto>,
    #[serde(default)]
    chart: Vec<ChartDto>,
    #[serde(default)]
    experiment: Vec<ExperimentDto>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MetricDto {
    id: String,
    version: Option<u32>,
    kind: String,
    lens: Option<String>,
    standing: Option<String>,
    of: Option<String>,
    cell: Option<String>,
    #[serde(default, rename = "where")]
    conditions: BTreeMap<String, String>,
    baseline: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceDto {
    first: Option<usize>,
    until: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChartDto {
    metric: String,
    reference: ReferenceDto,
    p0: Option<f64>,
    p1: Option<f64>,
    arl0: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ExperimentDto {
    name: String,
    condition: String,
    reference: String,
    other: String,
    metric: String,
    needed: u64,
    cost: Option<String>,
}

fn parse(text: &str) -> Result<Definitions, String> {
    let file: FileDto = toml::from_str(text).map_err(|error| error.to_string())?;
    if file.v != VERSION {
        return Err(format!("version {}; this reads version {VERSION}", file.v));
    }
    let metrics = file
        .metric
        .into_iter()
        .map(metric)
        .collect::<Result<Vec<_>, _>>()?;
    let charts = file
        .chart
        .into_iter()
        .map(chart)
        .collect::<Result<Vec<_>, _>>()?;
    let experiments = file
        .experiment
        .into_iter()
        .map(experiment)
        .collect::<Result<Vec<_>, _>>()?;
    Definitions::new(metrics, charts, experiments).map_err(|error| error.to_string())
}

fn metric(dto: MetricDto) -> Result<Metric, String> {
    let named = |problem: String| format!("metric {:?}: {problem}", dto.id);
    let version = dto
        .version
        .ok_or_else(|| named("no version".to_owned()))
        .and_then(|number| {
            Version::new(number).ok_or_else(|| named("the first version is 1".to_owned()))
        })?;
    let mut selection = Slice::whole();
    if let Some(cell) = &dto.cell {
        selection =
            selection.with_cell(Cell::new(cell.as_str()).map_err(|e| named(e.to_string()))?);
    }
    for (key, value) in &dto.conditions {
        let key = ConditionKey::new(key.as_str()).map_err(|e| named(e.to_string()))?;
        selection = selection.with_condition(key, value.as_str());
    }
    let kind = match (dto.kind.as_str(), &dto.lens, &dto.of) {
        ("rate", Some(lens), None) => MetricKind::Rate {
            lens: Lens::new(lens.as_str()).map_err(|e| named(e.to_string()))?,
            standing: match dto.standing.as_deref() {
                None | Some("last") => Which::Last,
                Some("first") => Which::First,
                Some(other) => {
                    return Err(named(format!(
                        "\"standing\" is \"last\" or \"first\", not {other:?}"
                    )));
                }
            },
            baseline: match dto.baseline {
                Some(rate) => Baseline::new(Rate::new(rate).map_err(|e| named(e.to_string()))?),
                None => Baseline::default(),
            },
        },
        ("value", None, Some(of)) if dto.standing.is_none() && dto.baseline.is_none() => {
            MetricKind::Value {
                of: match of.as_str() {
                    "cost" => ValueOf::Cost,
                    "duration" => ValueOf::Duration,
                    other => {
                        return Err(named(format!(
                            "\"of\" is \"cost\" or \"duration\", not {other:?}"
                        )));
                    }
                },
            }
        }
        ("rate", _, _) => return Err(named("a rate takes \"lens\" and no \"of\"".to_owned())),
        ("value", _, _) => {
            return Err(named(
                "a value takes \"of\" and no \"lens\", \"standing\" or \"baseline\"".to_owned(),
            ));
        }
        (other, _, _) => {
            return Err(named(format!(
                "\"kind\" is \"rate\" or \"value\", not {other:?}"
            )));
        }
    };
    Ok(Metric {
        id: MetricId::new(dto.id.as_str()).map_err(|e| e.to_string())?,
        version,
        selection,
        kind,
    })
}

fn chart(dto: ChartDto) -> Result<ChartDefinition, String> {
    let named = |problem: String| format!("chart of {:?}: {problem}", dto.metric);
    let metric = MetricId::new(dto.metric.as_str()).map_err(|e| e.to_string())?;
    let reference = match (dto.reference.first, &dto.reference.until) {
        (Some(count), None) => ReferencePeriod::First(count),
        (None, Some(text)) => ReferencePeriod::Until(
            time::parse(text)
                .ok_or_else(|| named(format!("\"until\" is not an RFC 3339 moment: {text:?}")))?,
        ),
        _ => {
            return Err(named(
                "\"reference\" takes one of \"first\" and \"until\"".to_owned(),
            ));
        }
    };
    // The method is read from the chart's own keys; whether it fits the
    // metric is decided by `Definitions::new`.
    let method = match (dto.p0, dto.p1, dto.arl0) {
        (None, None, None) => ChartMethod::Xmr,
        (_, None, _) => {
            return Err(named("\"p0\" and \"arl0\" need \"p1\"".to_owned()));
        }
        (p0, Some(p1), arl0) => {
            let rate = |value: f64| Rate::new(value).map_err(|e| named(e.to_string()));
            let p0 = match p0 {
                Some(value) => ReferenceRate::Declared(rate(value)?),
                None => ReferenceRate::FromReference,
            };
            let spec = CusumSpec::new(p0, rate(p1)?, arl0.unwrap_or(DEFAULT_ARL0))
                .map_err(|e| named(e.to_string()))?;
            ChartMethod::BernoulliCusum(spec)
        }
    };
    Ok(ChartDefinition {
        metric,
        reference,
        method,
    })
}

fn experiment(dto: ExperimentDto) -> Result<Experiment, String> {
    let named = |problem: String| format!("experiment {:?}: {problem}", dto.name);
    let experiment = Experiment::new(
        ExperimentName::new(dto.name.as_str()).map_err(|e| e.to_string())?,
        ConditionKey::new(dto.condition.as_str()).map_err(|e| named(e.to_string()))?,
        dto.reference.as_str(),
        dto.other.as_str(),
        MetricId::new(dto.metric.as_str()).map_err(|e| named(e.to_string()))?,
        dto.needed,
    )
    .map_err(|e| named(e.to_string()))?;
    match &dto.cost {
        Some(cost) => {
            Ok(experiment
                .with_cost(MetricId::new(cost.as_str()).map_err(|e| named(e.to_string()))?))
        }
        None => Ok(experiment),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const FULL: &str = r#"
v = 1

[[metric]]
id = "review-pass"
version = 2
kind = "rate"
lens = "review"
standing = "first"
cell = "implement"
where = { model = "m" }
baseline = 0.9

[[metric]]
id = "cost"
version = 1
kind = "value"
of = "cost"

[[chart]]
metric = "review-pass"
reference = { first = 30 }
p0 = 0.2
p1 = 0.4

[[chart]]
metric = "cost"
reference = { until = "2026-12-01T00:00:00Z" }

[[experiment]]
name = "new-prompt"
condition = "group"
reference = "control"
other = "treatment"
metric = "review-pass"
needed = 50
cost = "cost"
"#;

    #[test]
    fn a_full_file_is_read() {
        let definitions = parse(FULL).unwrap();
        let rate = &definitions.metrics()[0];
        assert_eq!(rate.version.get(), 2);
        let MetricKind::Rate {
            standing, baseline, ..
        } = &rate.kind
        else {
            panic!("a rate, not {:?}", rate.kind);
        };
        assert_eq!(*standing, Which::First);
        assert!((baseline.get() - 0.9).abs() < 1e-12);
        assert_eq!(rate.selection.to_string(), "cell=implement, model=m");
        let charts: Vec<_> = definitions.charts().collect();
        assert!(matches!(charts[0].0.method, ChartMethod::BernoulliCusum(_)));
        assert!(matches!(charts[1].0.method, ChartMethod::Xmr));
        assert!(matches!(charts[1].0.reference, ReferencePeriod::Until(_)));
        let experiment = &definitions.experiments()[0];
        assert_eq!(experiment.needed(), 50);
        assert_eq!(experiment.cost(), Some(&MetricId::new("cost").unwrap()));
    }

    #[test]
    fn what_is_not_of_the_form_is_refused_with_its_reason() {
        for (text, part) in [
            ("v = 2", "version 2"),
            ("v = 1\nextra = true", "extra"),
            (
                "v = 1\n[[metric]]\nid = \"a\"\nkind = \"rate\"\nlens = \"l\"",
                "no version",
            ),
            (
                "v = 1\n[[metric]]\nid = \"a\"\nversion = 1\nkind = \"rate\"\nlens = \"l\"\ncolour = 1",
                "colour",
            ),
            (
                "v = 1\n[[metric]]\nid = \"a\"\nversion = 1\nkind = \"count\"",
                "\"kind\"",
            ),
            (
                "v = 1\n[[metric]]\nid = \"a\"\nversion = 1\nkind = \"rate\"\nlens = \"l\"\n[[chart]]\nmetric = \"a\"\nreference = { first = 5 }",
                "whose kind it cannot use",
            ),
            (
                "v = 1\n[[metric]]\nid = \"a\"\nversion = 1\nkind = \"rate\"\nlens = \"l\"\n[[chart]]\nmetric = \"a\"\nreference = { first = 5 }\np0 = 0.2",
                "\"p0\" and \"arl0\" need \"p1\"",
            ),
            (
                "v = 1\n[[metric]]\nid = \"c\"\nversion = 1\nkind = \"value\"\nof = \"cost\"\n[[chart]]\nmetric = \"c\"\nreference = { first = 5 }",
                "at least 8 points",
            ),
            (
                "v = 1\n[[chart]]\nmetric = \"missing\"\nreference = { first = 5 }",
                "missing",
            ),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(part), "{text:?} gave {error:?}");
        }
    }

    #[test]
    fn a_missing_file_is_not_found() {
        let missing = TomlDefinitions::new(PathBuf::from("/nonexistent/definitions.toml"));
        assert!(matches!(
            missing.definitions(),
            Err(SourceError::NotFound { .. })
        ));
    }
}
