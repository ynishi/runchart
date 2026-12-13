//! The `runchart` command: parses arguments, calls the library,
//! prints the result. It is built only with the `cli` feature (on by default).
//!
//! The argument parser's definition (the clap derive types below, an optional
//! dependency of the `cli` feature) is the only description of the commands:
//! help, the command list and validation come from it, not from a second
//! hand-kept table. Structured input is read from a file argument, not pasted
//! into the command line.
//!
//! How the command is used (the commands, the output, the exit codes) is the
//! "Command line" section of the crate doc in `src/lib.rs`. A long-running
//! process of the same user (a daemon, a watcher) is a subcommand of this
//! command. A server that someone hosts for others is a package of its own,
//! `runchart-server`, with its own binary, added when it is needed.
//!
//! The command builds the adapters, calls a use case and prints what a view
//! gives. It computes and judges nothing itself.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, bail};
use clap::{Args, Parser, Subcommand};
use runchart::app::ports::{CostSource, DefinitionSource};
use runchart::app::usecase::{self, Input, InputSummary, Split};
use runchart::domain::analysis::{METHODS, Param};
use runchart::domain::definitions::Definitions;
use runchart::domain::fact::{Cell, ConditionKey};
use runchart::domain::metric::MetricId;
use runchart::domain::slice::Slice;
use runchart::infra::definitions::TomlDefinitions;
use runchart::infra::facts_jsonl::JsonlFacts;
use runchart::infra::tokenprobe_export::CostExport;
use runchart::infra::usage_prices::UsagePrices;
use runchart::infra::view;

/// Every line of the input was read.
const EXIT_OK: u8 = 0;
/// The command could not give a result.
const EXIT_FAILED: u8 = 1;
/// A result was printed, and some lines of the input were not read.
const EXIT_UNREAD: u8 = 3;

/// Statistical process control for agent work.
#[derive(Parser)]
#[command(name = "runchart", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Each metric's figure: a rate with its interval and its standing
    /// against the baseline, or the summary of a value.
    Report(Common),
    /// Each defined chart's state: in control, a signal, or too short.
    Chart(Common),
    /// Two groups side by side: the defined experiments, or groups split
    /// after the fact with --by.
    Compare(CompareArgs),
    /// The analyses of the definitions, or one method run ad hoc with
    /// --method and --metric.
    Analyse(AnalyseArgs),
    /// The methods an analysis can name: what each reads and answers.
    Methods,
}

#[derive(Args)]
struct Common {
    /// Records files (JSON Lines, version 1), read in order.
    #[arg(required = true, value_name = "RECORDS")]
    records: Vec<PathBuf>,
    /// The definitions file (TOML, version 1). Without it, a rate for each
    /// lens in the records and the values cost and duration.
    #[arg(long, value_name = "FILE")]
    definitions: Option<PathBuf>,
    /// An export of costs (JSON Lines, version 1), joined to trials by the
    /// run key.
    #[arg(long, value_name = "FILE")]
    costs: Option<PathBuf>,
    /// The key of an export line that holds its cost.
    #[arg(long, value_name = "KEY", default_value = "cost_usd")]
    cost_key: String,
    /// A usage export (JSON Lines, version 1): the tokens of each run by
    /// model, priced with --prices and joined to trials by the run key.
    #[arg(
        long,
        value_name = "FILE",
        requires = "prices",
        conflicts_with = "costs"
    )]
    usage: Option<PathBuf>,
    /// The price table (JSON, version 1) the usage export is priced with.
    #[arg(
        long,
        value_name = "FILE",
        requires = "usage",
        conflicts_with = "costs"
    )]
    prices: Option<PathBuf>,
    /// Only trials of this cell.
    #[arg(long, value_name = "CELL")]
    cell: Option<String>,
    /// Only trials with this condition; may be given several times.
    #[arg(long = "where", value_name = "KEY=VALUE")]
    conditions: Vec<String>,
    /// Print one JSON document instead of text.
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct CompareArgs {
    #[command(flatten)]
    common: Common,
    /// Only the experiment of this name.
    #[arg(long, value_name = "NAME", conflicts_with = "by")]
    experiment: Option<String>,
    /// Split after the fact by this condition (needs --reference, --other
    /// and --metric). Such groups get figures and no verdict.
    #[arg(long, value_name = "KEY", requires_all = ["reference", "other", "metric"])]
    by: Option<String>,
    /// The value of the condition in the reference group.
    #[arg(long, value_name = "VALUE", requires = "by")]
    reference: Option<String>,
    /// The value of the condition in the other group.
    #[arg(long, value_name = "VALUE", requires = "by")]
    other: Option<String>,
    /// The metric the two groups are compared on.
    #[arg(long, value_name = "ID", requires = "by")]
    metric: Option<String>,
    /// The value metric whose ratio of medians between the two groups is
    /// shown beside the difference.
    #[arg(long, value_name = "ID", requires = "by")]
    cost: Option<String>,
}

#[derive(Args)]
struct AnalyseArgs {
    #[command(flatten)]
    common: Common,
    /// Run this method only, ad hoc (needs --metric); `runchart methods`
    /// lists them.
    #[arg(long, value_name = "NAME", requires = "metric")]
    method: Option<String>,
    /// The metric the method is run on; for a group method, the rate
    /// compared.
    #[arg(long, value_name = "ID", requires = "method")]
    metric: Option<String>,
    /// A parameter of the method; may be given several times. The value is
    /// read as a number, as true or false, or else as text. Lists and tables
    /// are given in the definitions file.
    #[arg(long = "param", value_name = "KEY=VALUE", requires = "method")]
    params: Vec<String>,
    /// For a group method: split the units after the fact by this condition
    /// (needs --reference and --other).
    #[arg(long, value_name = "KEY", requires_all = ["reference", "other", "method"])]
    by: Option<String>,
    /// The value of the condition in the reference group.
    #[arg(long, value_name = "VALUE", requires = "by")]
    reference: Option<String>,
    /// The value of the condition in the other group.
    #[arg(long, value_name = "VALUE", requires = "by")]
    other: Option<String>,
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("runchart: {error:#}");
            ExitCode::from(EXIT_FAILED)
        }
    }
}

fn run(cli: Cli) -> anyhow::Result<u8> {
    let (summary, output) = match &cli.command {
        Command::Report(common) => {
            let (input, definitions, slice) = prepare(common)?;
            let report = usecase::report(&input, &definitions, &slice);
            let output = if common.json {
                view::report_json(&report)?
            } else {
                view::report_text(&report)
            };
            (input.summary, output)
        }
        Command::Chart(common) => {
            let (input, definitions, slice) = prepare(common)?;
            let report = usecase::chart(&input, &definitions, &slice);
            let output = if common.json {
                view::chart_json(&report)?
            } else {
                view::chart_text(&report)
            };
            (input.summary, output)
        }
        Command::Compare(args) => {
            let (input, definitions, slice) = prepare(&args.common)?;
            let split = split(
                args.by.as_deref(),
                args.reference.as_deref(),
                args.other.as_deref(),
                args.cost.as_deref(),
            )?;
            // clap gives --metric whenever --by is given.
            let report = match split.zip(args.metric.as_ref()) {
                Some((split, metric)) => {
                    let metric = MetricId::new(metric.as_str())?;
                    usecase::compare_groups(&input, &definitions, &slice, &split, &metric)?
                }
                None => usecase::compare_experiments(
                    &input,
                    &definitions,
                    &slice,
                    args.experiment.as_deref(),
                )?,
            };
            let output = if args.common.json {
                view::compare_json(&report)?
            } else {
                view::compare_text(&report)
            };
            (input.summary, output)
        }
        Command::Analyse(args) => {
            let (input, definitions, slice) = prepare(&args.common)?;
            // clap gives --method and --metric together, or neither.
            let report = match args.method.as_ref().zip(args.metric.as_ref()) {
                Some((method, metric)) => {
                    let split = split(
                        args.by.as_deref(),
                        args.reference.as_deref(),
                        args.other.as_deref(),
                        None,
                    )?;
                    usecase::analyse_one(
                        &input,
                        &definitions,
                        &slice,
                        method,
                        params(&args.params)?,
                        &MetricId::new(metric.as_str())?,
                        split.as_ref(),
                    )?
                }
                None => usecase::analyse(&input, &definitions, &slice)?,
            };
            let output = if args.common.json {
                view::analysis_json(&report)?
            } else {
                view::analysis_text(&report)
            };
            (input.summary, output)
        }
        Command::Methods => {
            print!("{}", view::methods_text(METHODS));
            return Ok(EXIT_OK);
        }
    };
    print!("{output}");
    Ok(finish(&summary))
}

/// The groups split by hand: `--by`, `--reference` and `--other`, which clap
/// gives together or not at all, with the value metric of `--cost` when one
/// is given. `None` when the groups are not split by hand.
fn split(
    by: Option<&str>,
    reference: Option<&str>,
    other: Option<&str>,
    cost: Option<&str>,
) -> anyhow::Result<Option<Split>> {
    let Some(((by, reference), other)) = by.zip(reference).zip(other) else {
        return Ok(None);
    };
    Ok(Some(Split {
        condition: ConditionKey::new(by)?,
        reference: reference.to_owned(),
        other: other.to_owned(),
        cost: cost.map(MetricId::new).transpose()?,
    }))
}

/// Reads `--param KEY=VALUE`: a number, `true` or `false`, or else text.
fn params(given: &[String]) -> anyhow::Result<BTreeMap<String, Param>> {
    let mut params = BTreeMap::new();
    for pair in given {
        let (key, value) = pair
            .split_once('=')
            .with_context(|| format!("--param takes KEY=VALUE, not {pair:?}"))?;
        let param = match value {
            "true" => Param::Flag(true),
            "false" => Param::Flag(false),
            _ => match value.parse::<f64>() {
                Ok(number) if number.is_finite() => Param::Number(number),
                _ => Param::Text(value.to_owned()),
            },
        };
        if params.insert(key.to_owned(), param).is_some() {
            bail!("--param gives {key:?} twice");
        }
    }
    Ok(params)
}

/// Reports the unread lines on the error stream and picks the exit code.
fn finish(summary: &InputSummary) -> u8 {
    if summary.unread.is_empty() {
        EXIT_OK
    } else {
        eprint!("{}", view::unread_text(summary));
        EXIT_UNREAD
    }
}

/// Builds the adapters and reads the input, the definitions and the slice.
fn prepare(common: &Common) -> anyhow::Result<(Input, Definitions, Slice)> {
    let facts = JsonlFacts::new(common.records.clone());
    let export = common
        .costs
        .clone()
        .map(|path| CostExport::new(path, common.cost_key.as_str()));
    // clap gives --usage and --prices together, or neither.
    let usage = common
        .usage
        .as_ref()
        .zip(common.prices.as_ref())
        .map(|(usage, prices)| UsagePrices::new(usage.clone(), prices.clone()));
    let costs: Option<&dyn CostSource> = match (&export, &usage) {
        (Some(export), _) => Some(export),
        (None, Some(usage)) => Some(usage),
        (None, None) => None,
    };
    let input = usecase::load(&facts, costs)?;
    let source = common.definitions.clone().map(TomlDefinitions::new);
    let definitions = usecase::definitions(
        source
            .as_ref()
            .map(|source| source as &dyn DefinitionSource),
        &input.records,
    )?;
    Ok((input, definitions, slice(common)?))
}

fn slice(common: &Common) -> anyhow::Result<Slice> {
    let mut slice = Slice::whole();
    if let Some(cell) = &common.cell {
        slice = slice.with_cell(Cell::new(cell.as_str())?);
    }
    for condition in &common.conditions {
        let (key, value) = condition
            .split_once('=')
            .with_context(|| format!("--where takes KEY=VALUE, not {condition:?}"))?;
        slice = slice.with_condition(ConditionKey::new(key)?, value);
    }
    Ok(slice)
}
