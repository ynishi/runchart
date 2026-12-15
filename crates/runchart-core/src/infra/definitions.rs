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
//! metric = "review-pass"
//! reference = { first = 100 }
//! side = "both"                # optional: "upper" (default), "lower" or "both"
//! p1 = 0.4                     # the rate to detect above p0 (upper side)
//! p1_lower = 0.1               # the rate to detect below p0 (lower side);
//!                              # with "side", a rate left out is the odds of
//!                              # failure doubled (upper) or halved (lower)
//!
//! [[chart]]
//! metric = "review-pass"
//! reference = { first = 4 }    # a p chart: the first 4 periods, or the periods
//!                              # that end at or before { until = "..." }
//! period = "@day"              # "@day", "@week" or "@month"
//! min_units = 20               # optional: a period with fewer units is shown,
//!                              # not judged (default 20)
//! limits = "auto"              # optional: "auto" (default), "binomial" or
//!                              # "laney" (Laney's p′, widened by the variation
//!                              # between the reference periods); auto takes
//!                              # laney from 6 judged reference periods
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
//! `true`/`false`, a list and a table are parameters, and so is a moment
//! written without quotes: a date (`split = 2026-12-01`, the start of that
//! day at the offset the records are read at) or a date and time with an
//! offset (`split = 2026-12-01T09:00:00+09:00`). A time alone, and a date
//! and time with no offset, are refused. (The `until` of a chart's
//! `reference` is another form: RFC 3339 text in quotes.) One example of
//! each shape:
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
//! split = ["cost"]                 # at its median
//! bins = { duration = [60, 600] }  # at these cut points: three ranges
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
//! The keys of a `[[chart]]` other than `metric` and `reference` are handed
//! as they are to the one constructor of a chart,
//! [`ChartDefinition::from_keys`](crate::domain::definitions::ChartDefinition::from_keys),
//! which reads the method from them alone and refuses the keys that exclude
//! each other, in the words `chart --metric --param` prints too: with
//! `period` it is the p chart; with `p1`, `p1_lower` or `side` the Bernoulli
//! CUSUM; with none of those nor `p0` and `arl0` it is XmR (here, keys that
//! name no method make XmR,
//! [`NoMethodNamed::Xmr`]).
//! Without `side` a CUSUM watches the upper side and needs `p1`, as before
//! `side` was a key; with `side`, a rate to detect left out on a side
//! watched is the default shift
//! ([`Shift::Default`](crate::domain::chart::Shift::Default)), so
//! `side = "upper"` alone is the default chart of a rate that `chart
//! --metric` draws. `scale` is a key of XmR only (`"linear"` or `"log"`,
//! read by [`Scale::from_name`](crate::domain::chart::Scale::from_name)).
//! Whether that method fits the metric (the Bernoulli CUSUM or the p chart
//! for a rate, XmR for a value) is decided by [`Definitions::new`] alone;
//! this adapter does not look at the metric's kind. The same keys given to
//! `chart --metric --param` build the same chart
//! ([`ChartDefinition::for_metric`](crate::domain::definitions::ChartDefinition::for_metric)).
//! A `reference = { until = ... }` is the units strictly before the moment
//! (of a p chart, the periods that end at or before it), as `--until` reads
//! a moment.
//!
//! An experiment whose condition is a key derived from the time (`@day`,
//! `@week`, `@month`, `@hour`, `@weekday`) is refused by
//! [`Definitions::new`]: its groups came one after the other, or differ by
//! the time a unit was worked at, and were not assigned.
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
use crate::domain::analysis::{Moment, Param, Params};
use crate::domain::chart::{ChartOrigin, ReferencePeriod};
use crate::domain::compare::{Experiment, ExperimentName};
use crate::domain::definitions::{
    AnalysisDefinition, ChartDefinition, Definitions, NoMethodNamed, Target,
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
    p1_lower: Option<f64>,
    side: Option<String>,
    arl0: Option<f64>,
    scale: Option<String>,
    period: Option<String>,
    min_units: Option<u64>,
    limits: Option<String>,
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
/// The value parses as TOML and is not a parameter: a time alone or a date
/// and time with no offset, or a whole number too large to be held exactly.
/// The error names the key.
pub fn command_line_param(key: &str, text: &str) -> Result<Param, String> {
    match text.parse::<toml::Value>() {
        Ok(value) => param(key, value),
        Err(_) => Ok(match text.parse::<f64>() {
            Ok(number) if number.is_finite() => Param::Number(number),
            _ => Param::Text(text.to_owned()),
        }),
    }
}

/// A TOML date or time as a moment: a date alone is the start of that day
/// (at the offset the records are read at, which the method applies), a
/// date and time with an offset is that instant, cut to the millisecond.
/// A time alone, and a date and time with no offset, name no instant and
/// are refused.
fn moment(key: &str, datetime: &toml::value::Datetime) -> Result<Moment, String> {
    time::from_toml(datetime).ok_or_else(|| {
        format!(
            "{key:?} holds {datetime}, which is not a parameter: a moment is a date (2026-12-01) or a date and time with an offset (2026-12-01T09:00:00+09:00)"
        )
    })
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
        toml::Value::Datetime(datetime) => Param::Moment(moment(key, &datetime)?),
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
    // The keys go to the one constructor of a chart, which reads the method
    // from them alone; whether it fits the metric is decided by
    // `Definitions::new`.
    let numbers = [
        ("p0", dto.p0),
        ("p1", dto.p1),
        ("p1_lower", dto.p1_lower),
        ("arl0", dto.arl0),
        ("min_units", dto.min_units.map(|count| count as f64)),
    ];
    let texts = [
        ("side", dto.side),
        ("scale", dto.scale),
        ("period", dto.period),
        ("limits", dto.limits),
    ];
    let given: BTreeMap<String, Param> = numbers
        .into_iter()
        .filter_map(|(key, value)| value.map(|value| (key.to_owned(), Param::Number(value))))
        .chain(
            texts
                .into_iter()
                .filter_map(|(key, value)| value.map(|value| (key.to_owned(), Param::Text(value)))),
        )
        .collect();
    ChartDefinition::from_keys(
        metric,
        reference,
        Params::new("chart", given),
        NoMethodNamed::Xmr,
        ChartOrigin::DefinitionsFile,
    )
    .map_err(|e| named(e.to_string()))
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
    use crate::domain::chart::{LimitsChoice, Scale, Sides};
    use crate::domain::definitions::ChartMethod;
    use crate::domain::fact::{Timestamp, ValueName};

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
                "takes \"linear\" or \"log\" under \"scale\"",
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

    const RATE_HEAD: &str =
        "v = 1\n[[metric]]\nid = \"a\"\nversion = 1\nkind = \"rate\"\nlens = \"l\"\n";

    #[test]
    fn a_chart_of_a_rate_watches_one_side_or_both_or_is_a_p_chart() {
        let read = |chart: &str| parse(&format!("{RATE_HEAD}[[chart]]\nmetric = \"a\"\n{chart}"));
        let both =
            read("reference = { first = 0 }\np0 = 0.2\nside = \"both\"\np1 = 0.4\np1_lower = 0.1")
                .unwrap();
        let method = both.charts().next().unwrap().0.method;
        let ChartMethod::BernoulliCusum(spec) = method else {
            panic!("a CUSUM, not {method:?}");
        };
        assert_eq!(spec.shifts().choice(), Sides::Both);
        // The same keys on the command line build the same chart.
        let given = BTreeMap::from([
            ("p0".to_owned(), Param::Number(0.2)),
            ("side".to_owned(), Param::Text("both".to_owned())),
            ("p1".to_owned(), Param::Number(0.4)),
            ("p1_lower".to_owned(), Param::Number(0.1)),
        ]);
        let named =
            ChartDefinition::for_metric(&both.metrics()[0], ReferencePeriod::First(0), given)
                .unwrap();
        // The same value, but for where it came from.
        let defined = both.charts().next().unwrap().0;
        assert_eq!(defined.origin, ChartOrigin::DefinitionsFile);
        assert_eq!(
            ChartDefinition {
                origin: ChartOrigin::DefinitionsFile,
                ..named
            },
            *defined
        );
        let daily = read("reference = { first = 4 }\nperiod = \"@day\"\nmin_units = 5").unwrap();
        assert!(matches!(
            daily.charts().next().unwrap().0.method,
            ChartMethod::PChart(spec) if spec.min_units() == 5 && spec.limits() == LimitsChoice::Auto
        ));
        let laney =
            read("reference = { first = 4 }\nperiod = \"@day\"\nlimits = \"laney\"").unwrap();
        assert!(matches!(
            laney.charts().next().unwrap().0.method,
            ChartMethod::PChart(spec) if spec.limits() == LimitsChoice::Laney
        ));
        for (chart, part) in [
            (
                "reference = { first = 4 }\nperiod = \"@year\"",
                "takes \"@day\", \"@week\" or \"@month\" under \"period\"",
            ),
            (
                "reference = { first = 4 }\nperiod = \"@day\"\np1 = 0.4",
                "a p chart (with \"period\")",
            ),
            (
                "reference = { first = 30 }\nmin_units = 5",
                "\"min_units\" is a key of a p chart",
            ),
            (
                "reference = { first = 30 }\nlimits = \"laney\"",
                "\"limits\" is a key of a p chart",
            ),
            (
                "reference = { first = 4 }\nperiod = \"@day\"\nlimits = \"wide\"",
                "under \"limits\"",
            ),
            (
                "reference = { first = 30 }\np1_lower = 0.1",
                "\"p1_lower\" is of the lower side",
            ),
            (
                "reference = { first = 30 }\nside = \"left\"",
                "takes \"upper\", \"lower\" or \"both\" under \"side\"",
            ),
            (
                "reference = { first = 30 }\nside = \"lower\"\np1 = 0.4",
                "a side the chart does not watch",
            ),
        ] {
            let error = read(chart).unwrap_err();
            assert!(error.contains(part), "{chart:?} gave {error:?}");
        }
    }

    #[test]
    fn an_experiment_on_a_derived_period_is_refused_at_reading() {
        let text = format!(
            "{RATE_HEAD}[[experiment]]\nname = \"e\"\ncondition = \"@week\"\nreference = \"2026-W49\"\nother = \"2026-W50\"\nmetric = \"a\"\nneeded = 5"
        );
        let error = parse(&text).unwrap_err();
        assert!(
            error.contains("the experiment e splits its groups by @week, a period of time"),
            "{error}"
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
bins = { duration = [60, 600.5] }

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
        // The cut points of a value: a table of lists of numbers, a whole
        // number and a decimal alike.
        assert_eq!(
            definitions.analyses()[3].given().get("bins"),
            Some(&Param::Table(BTreeMap::from([(
                "duration".to_owned(),
                Param::List(vec![Param::Number(60.0), Param::Number(600.5)]),
            )])))
        );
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
                "the method window-rule takes a number under \"n\"",
            ),
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"window-compare\"\nsplit = 07:32:00",
                "\"split\" holds 07:32:00, which is not a parameter",
            ),
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"window-compare\"\nsplit = 1979-05-27T07:32:00",
                "\"split\" holds 1979-05-27T07:32:00, which is not a parameter",
            ),
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"window-compare\"\nsplit = \"1979-05-27\"",
                "the method window-compare takes a date (2026-12-01) or a moment with an offset",
            ),
            (
                "[[analysis]]\nmetric = \"pass\"\nmethod = \"window-compare\"\nsplit = 1979-05-27\nn = 5",
                "a moment with no \"n\" beside it",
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
        // A date is the start of its day; a moment with an offset is that
        // instant, cut to the millisecond.
        assert_eq!(read("1970-01-02"), Param::Moment(Moment::StartOf(1)));
        assert_eq!(
            read("1970-01-01T09:00:01.2345+09:00"),
            Param::Moment(Moment::At(Timestamp::from_millis(1234)))
        );
        assert_eq!(
            read("1970-01-02T00:00:00Z"),
            Param::Moment(Moment::At(Timestamp::from_millis(86_400_000)))
        );
        assert!(
            command_line_param("k", "07:32:00")
                .unwrap_err()
                .contains("\"k\" holds 07:32:00, which is not a parameter")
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
