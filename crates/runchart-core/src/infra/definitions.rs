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
//! of = "cost"              # "cost", "duration", or the name of a value of the
//!                          # trials ("queue_wait")
//!
//! [[metric]]
//! id = "reviews"
//! version = 1
//! kind = "value"
//! of = "@judgements"       # a count for each unit: "@trials", the trials of
//! lens = "review"          # the unit, or "@judgements", the judgements of the
//!                          # lens named on it; never absent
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
//! scale = "log"                # optional: "linear" (default) or "log", the
//!                              # natural logarithm of the values; values of 0
//!                              # are left out and counted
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
//! # Analyses
//!
//! An `[[analysis]]` names its target, `metric = "<id>"` or
//! `experiment = "<name>"` (exactly one), and its `method`. Every other key is
//! a parameter of the method: the methods and their keys are in
//! [`analysis::METHODS`](crate::domain::analysis::METHODS) and in the doc of
//! each method's module (`runchart methods` lists them). A number, text,
//! `true`/`false`, a list and a table are parameters; a date or a time is
//! refused (write a moment as text). One example of each shape:
//!
//! ```toml
//! [[analysis]]                 # a rate: a series of verdicts
//! metric = "review-pass"
//! method = "window-rule"
//! n = 10
//! rule = "none-bad"
//!
//! [[analysis]]                 # a value: a series of values
//! metric = "cost"
//! method = "value-window-rule"
//! n = 10
//! limit = 0.5
//!
//! [[analysis]]                 # two groups: the groups of an experiment
//! experiment = "new-prompt"
//! method = "newcombe"
//!
//! [[analysis]]                 # factors: the units of a rate with their factors
//! metric = "review-pass"
//! method = "by-factor"
//! keys = ["model"]
//! split = ["cost"]
//! ```
//!
//! The analyses were added to version 1 as an optional table: a file without
//! them reads as before, and a value metric may name any value.
//!
//! A parameter given on the command line (`--param KEY=VALUE`) is read by
//! [`command_line_param`] with the same conversion of a TOML value into a
//! parameter, so `--param 'reference={first=100}'` is the table a file
//! would give.
//!
//! # Charts
//!
//! The method of a chart is read from the chart's own keys, and from nothing
//! else: with `p1` it is the Bernoulli CUSUM, with none of `p0`, `p1` and
//! `arl0` it is XmR, and `p0` or `arl0` without `p1` is refused. `scale` is a
//! key of XmR only (`"linear"` or `"log"`, read by
//! [`Scale::from_name`](crate::domain::chart::Scale::from_name)); with `p1`
//! it is refused. Whether that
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
//! - an analysis that names an unknown method, or gives a method a key it
//!   does not read, is refused with the name;
//! - the definitions are checked against each other by
//!   [`Definitions::new`] before they are handed over.
//!
//! Errors are [`SourceError::Invalid`], with the reason: the TOML parser's
//! message (with the line), the metric, chart, experiment or analysis and
//! what is wrong with it, or the check of [`Definitions::new`]. Fix the file.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::time;
use crate::app::ports::{DefinitionSource, SourceError};
use crate::domain::analysis::Param;
use crate::domain::chart::{CusumSpec, ReferencePeriod, Scale};
use crate::domain::compare::{Experiment, ExperimentName};
use crate::domain::definitions::{
    AnalysisDefinition, ChartDefinition, ChartMethod, Definitions, Target,
};
use crate::domain::estimate::Baseline;
use crate::domain::fact::{Cell, ConditionKey, Lens, Rate};
use crate::domain::metric::{Metric, MetricId, MetricKind, ValueOf, Version, Which};
use crate::domain::period::DerivedKey;
use crate::domain::slice::Slice;

/// The version of the form this adapter reads.
pub const VERSION: u32 = 1;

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
    #[serde(default)]
    analysis: Vec<toml::Table>,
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
    scale: Option<String>,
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
    let analyses = file
        .analysis
        .into_iter()
        .enumerate()
        .map(|(index, table)| analysis(index + 1, table))
        .collect::<Result<Vec<_>, _>>()?;
    Definitions::new(metrics, charts, experiments, analyses).map_err(|error| error.to_string())
}

/// Takes a key of text out of an analysis table.
fn take_text(table: &mut toml::Table, key: &str) -> Result<Option<String>, String> {
    match table.remove(key) {
        None => Ok(None),
        Some(toml::Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(format!("{key:?} is text")),
    }
}

/// The value of a parameter given on the command line (`--param KEY=VALUE`):
/// read as a TOML value when it parses as one (`10`, `true`, `"text"`,
/// `["model", "week"]`, `{first = 100}`), turned into a parameter by the
/// same function as a value of the definitions file; otherwise a number when
/// it reads as a finite one (`.5`), and otherwise the text as it is. `key`
/// names the parameter, for the error.
///
/// A quoted value loses its quotes (`"x"` is the text `x`). `nan` and `inf`
/// are TOML numbers that are not finite: they become numbers here, which a
/// method refuses where it reads a number
/// ([`Params::number`](crate::domain::analysis::Params::number)).
///
/// # Errors
///
/// The value parses as TOML and is not a parameter: a date or a time, or a
/// whole number too large to be held exactly. The error names the key.
pub fn command_line_param(key: &str, text: &str) -> Result<Param, String> {
    match text.parse::<toml::Value>() {
        Ok(value) => param(key, value),
        Err(_) => Ok(match text.parse::<f64>() {
            Ok(number) if number.is_finite() => Param::Number(number),
            _ => Param::Text(text.to_owned()),
        }),
    }
}

/// A TOML value as a parameter of a method: the one conversion, for the
/// definitions file and for the command line. `key` names where it is, for
/// the error.
fn param(key: &str, value: toml::Value) -> Result<Param, String> {
    Ok(match value {
        toml::Value::String(text) => Param::Text(text),
        toml::Value::Integer(number) => {
            // 2^53: every whole number up to it is held exactly as a number.
            const MOST: u64 = 1 << 53;
            if number.unsigned_abs() > MOST {
                return Err(format!(
                    "{key:?} holds the whole number {number}, which is too large to be held exactly; the largest is 2^53 ({MOST})"
                ));
            }
            Param::Number(number as f64)
        }
        toml::Value::Float(number) => Param::Number(number),
        toml::Value::Boolean(flag) => Param::Flag(flag),
        toml::Value::Datetime(_) => {
            return Err(format!(
                "{key:?} holds a date or a time, which is not a parameter; write a moment as text"
            ));
        }
        toml::Value::Array(items) => Param::List(
            items
                .into_iter()
                .map(|item| param(key, item))
                .collect::<Result<_, _>>()?,
        ),
        toml::Value::Table(table) => Param::Table(
            table
                .into_iter()
                .map(|(inner, item)| {
                    let at = format!("{key}.{inner}");
                    param(&at, item).map(|item| (inner, item))
                })
                .collect::<Result<_, _>>()?,
        ),
    })
}

/// An `[[analysis]]` table, the `number`th of the file.
fn analysis(number: usize, mut table: toml::Table) -> Result<AnalysisDefinition, String> {
    let named = |problem: String| format!("analysis {number}: {problem}");
    let metric = take_text(&mut table, "metric").map_err(named)?;
    let experiment = take_text(&mut table, "experiment").map_err(named)?;
    let method = take_text(&mut table, "method")
        .map_err(named)?
        .ok_or_else(|| named("no \"method\"".to_owned()))?;
    let named = |problem: String| format!("analysis {number} ({method}): {problem}");
    let target = match (metric, experiment) {
        (Some(metric), None) => {
            Target::Metric(MetricId::new(metric).map_err(|e| named(e.to_string()))?)
        }
        (None, Some(experiment)) => {
            Target::Experiment(ExperimentName::new(experiment).map_err(|e| named(e.to_string()))?)
        }
        _ => {
            return Err(named(
                "an analysis takes one of \"metric\" and \"experiment\"".to_owned(),
            ));
        }
    };
    let given = table
        .into_iter()
        .map(|(key, value)| param(&key, value).map(|value| (key, value)))
        .collect::<Result<BTreeMap<_, _>, _>>()
        .map_err(named)?;
    AnalysisDefinition::new(target, method.as_str(), given).map_err(|e| named(e.to_string()))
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
        DerivedKey::check(&key).map_err(|e| named(format!("where: {e}")))?;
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
        ("value", lens, Some(of)) if dto.standing.is_none() && dto.baseline.is_none() => {
            let lens = lens
                .as_deref()
                .map(Lens::new)
                .transpose()
                .map_err(|e| named(e.to_string()))?;
            MetricKind::Value {
                of: ValueOf::from_name(of, lens).map_err(|e| {
                    named(format!(
                        "\"of\" is \"cost\", \"duration\", \"@trials\", \"@judgements\" with \"lens\", or a value name: {e}"
                    ))
                })?,
            }
        }
        ("rate", _, _) => return Err(named("a rate takes \"lens\" and no \"of\"".to_owned())),
        ("value", _, _) => {
            return Err(named(
                "a value takes \"of\" and no \"standing\" or \"baseline\"; \"lens\" only with of = \"@judgements\"".to_owned(),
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
        (None, None, None) => ChartMethod::Xmr(scale(dto.scale.as_deref()).map_err(named)?),
        (_, None, _) => {
            return Err(named("\"p0\" and \"arl0\" need \"p1\"".to_owned()));
        }
        (_, Some(_), _) if dto.scale.is_some() => {
            return Err(named(
                "\"scale\" is a key of a chart of a value (XmR), not of one with \"p1\"".to_owned(),
            ));
        }
        (p0, Some(p1), arl0) => {
            let rate = |value: f64| Rate::new(value).map_err(|e| named(e.to_string()));
            let p0 = p0.map(&rate).transpose()?;
            let spec = CusumSpec::from_definition(p0, rate(p1)?, arl0)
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

/// The scale of an XmR chart as the file names it: `"linear"` (the default)
/// or `"log"`, read by [`Scale::from_name`]; only the error is this
/// adapter's.
fn scale(name: Option<&str>) -> Result<Scale, String> {
    match name {
        None => Ok(Scale::default()),
        Some(name) => Scale::from_name(name)
            .ok_or_else(|| format!("\"scale\" is \"linear\" or \"log\", not {name:?}")),
    }
}

fn experiment(dto: ExperimentDto) -> Result<Experiment, String> {
    let named = |problem: String| format!("experiment {:?}: {problem}", dto.name);
    let condition = ConditionKey::new(dto.condition.as_str()).map_err(|e| named(e.to_string()))?;
    DerivedKey::check(&condition).map_err(|e| named(format!("condition: {e}")))?;
    let experiment = Experiment::new(
        ExperimentName::new(dto.name.as_str()).map_err(|e| e.to_string())?,
        condition,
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
    use crate::domain::fact::ValueName;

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
        assert!(matches!(
            charts[1].0.method,
            ChartMethod::Xmr(Scale::Linear)
        ));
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
            (
                "v = 1\n[[metric]]\nid = \"c\"\nversion = 1\nkind = \"value\"\nof = \"cost\"\n[[chart]]\nmetric = \"c\"\nreference = { first = 8 }\nscale = \"square\"",
                "\"scale\" is \"linear\" or \"log\", not \"square\"",
            ),
            (
                "v = 1\n[[metric]]\nid = \"a\"\nversion = 1\nkind = \"rate\"\nlens = \"l\"\n[[chart]]\nmetric = \"a\"\nreference = { first = 0 }\np0 = 0.2\np1 = 0.4\nscale = \"log\"",
                "\"scale\" is a key of a chart of a value",
            ),
            (
                "v = 1\n[[metric]]\nid = \"a\"\nversion = 1\nkind = \"rate\"\nlens = \"l\"\nwhere = { \"@weeek\" = \"2026-W50\" }",
                "metric \"a\": where: \"@weeek\"",
            ),
            (
                "v = 1\n[[metric]]\nid = \"a\"\nversion = 1\nkind = \"rate\"\nlens = \"l\"\n[[experiment]]\nname = \"e\"\ncondition = \"@weeek\"\nreference = \"r\"\nother = \"o\"\nmetric = \"a\"\nneeded = 5",
                "experiment \"e\": condition: \"@weeek\"",
            ),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(part), "{text:?} gave {error:?}");
        }
    }

    #[test]
    fn a_value_metric_counts_trials_or_the_judgements_of_a_lens() {
        let head = "v = 1\n[[metric]]\nid = \"n\"\nversion = 1\nkind = \"value\"\n";
        let read = |rest: &str| parse(&format!("{head}{rest}"));
        let trials = read("of = \"@trials\"").unwrap();
        assert_eq!(
            trials.metrics()[0].kind,
            MetricKind::Value {
                of: ValueOf::Trials
            }
        );
        let judged = read("of = \"@judgements\"\nlens = \"review\"").unwrap();
        assert_eq!(
            judged.metrics()[0].kind,
            MetricKind::Value {
                of: ValueOf::Judgements(Lens::new("review").unwrap())
            }
        );
        for (rest, part) in [
            ("of = \"@judgements\"", "give the lens"),
            (
                "of = \"cost\"\nlens = \"review\"",
                "only with \"@judgements\"",
            ),
        ] {
            let error = read(rest).unwrap_err();
            assert!(error.contains(part), "{rest:?} gave {error:?}");
        }
        // Only the two exact names are reserved: `@runs` is a named value.
        let named = read("of = \"@runs\"").unwrap();
        assert_eq!(
            named.metrics()[0].kind,
            MetricKind::Value {
                of: ValueOf::Named(ValueName::new("@runs").unwrap())
            }
        );
    }

    #[test]
    fn a_chart_of_a_value_takes_the_log_scale() {
        let text = "v = 1\n[[metric]]\nid = \"c\"\nversion = 1\nkind = \"value\"\nof = \"cost\"\n[[chart]]\nmetric = \"c\"\nreference = { first = 8 }\nscale = \"log\"";
        let definitions = parse(text).unwrap();
        let charts: Vec<_> = definitions.charts().collect();
        assert!(matches!(charts[0].0.method, ChartMethod::Xmr(Scale::Log)));
    }

    const ANALYSES: &str = r#"
v = 1

[[metric]]
id = "pass"
version = 1
kind = "rate"
lens = "review"

[[metric]]
id = "wait"
version = 1
kind = "value"
of = "queue_wait"

[[experiment]]
name = "new-prompt"
condition = "group"
reference = "control"
other = "treatment"
metric = "pass"
needed = 10

[[analysis]]
metric = "pass"
method = "window-rule"
n = 5
rule = "none-bad"

[[analysis]]
metric = "wait"
method = "value-window-rule"
limit = 3

[[analysis]]
experiment = "new-prompt"
method = "newcombe"

[[analysis]]
metric = "pass"
method = "by-factor"
keys = ["model"]
split = ["cost"]

[[analysis]]
metric = "pass"
method = "cusum"
p1 = 0.4
reference = { first = 20 }
"#;

    #[test]
    fn analyses_and_a_named_value_are_read() {
        let definitions = parse(ANALYSES).unwrap();
        assert!(matches!(
            &definitions.metrics()[1].kind,
            MetricKind::Value { of: ValueOf::Named(name) } if name.as_str() == "queue_wait"
        ));
        let methods: Vec<&str> = definitions
            .analyses()
            .iter()
            .map(AnalysisDefinition::method)
            .collect();
        assert_eq!(
            methods,
            [
                "window-rule",
                "value-window-rule",
                "newcombe",
                "by-factor",
                "cusum"
            ]
        );
        let first = &definitions.analyses()[0];
        assert_eq!(first.given().get("n"), Some(&Param::Number(5.0)));
        assert!(matches!(
            definitions.analyses()[2].target(),
            Target::Experiment(name) if name.as_str() == "new-prompt"
        ));
    }

    #[test]
    fn an_analysis_not_of_the_form_is_refused_with_its_name() {
        let head = "v = 1\n[[metric]]\nid = \"pass\"\nversion = 1\nkind = \"rate\"\nlens = \"l\"\n";
        for (analysis, part) in [
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"no-such\"",
                "no method named \"no-such\"",
            ),
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"wilson\"\ntypo = 1",
                "\"typo\"",
            ),
            ("[[analysis]]\nmetric = \"pass\"", "no \"method\""),
            (
                "[[analysis]]\nmethod = \"wilson\"",
                "one of \"metric\" and \"experiment\"",
            ),
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"window-rule\"\nn = 1979-05-27",
                "date or a time",
            ),
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"window-rule\"\nn = 9007199254740993",
                "\"n\" holds the whole number 9007199254740993, which is too large",
            ),
            (
                "[[analysis]]\nmetric = \"missing\"\nmethod = \"wilson\"",
                "missing",
            ),
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"summary\"",
                "reads a value metric",
            ),
        ] {
            let text = format!("{head}{analysis}");
            let error = parse(&text).unwrap_err();
            assert!(error.contains(part), "{text:?} gave {error:?}");
        }
    }

    #[test]
    fn a_parameter_of_the_command_line_is_read_as_toml_or_kept_as_text() {
        let read = |text: &str| command_line_param("k", text).unwrap();
        assert_eq!(read("10"), Param::Number(10.0));
        assert_eq!(read("0.5"), Param::Number(0.5));
        assert_eq!(read("true"), Param::Flag(true));
        assert_eq!(read("none-bad"), Param::Text("none-bad".to_owned()));
        assert_eq!(read("\"quoted\""), Param::Text("quoted".to_owned()));
        // Not TOML, and a number as before.
        assert_eq!(read(".5"), Param::Number(0.5));
        assert_eq!(
            read("{first=100}"),
            Param::Table(BTreeMap::from([("first".to_owned(), Param::Number(100.0))]))
        );
        assert_eq!(
            read(r#"["model","week"]"#),
            Param::List(vec![
                Param::Text("model".to_owned()),
                Param::Text("week".to_owned())
            ])
        );
        // Not TOML: the text it was.
        assert_eq!(read("{first="), Param::Text("{first=".to_owned()));
        assert!(
            command_line_param("k", "1979-05-27")
                .unwrap_err()
                .contains("date or a time")
        );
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
