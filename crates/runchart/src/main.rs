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

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Context, bail};
use clap::{Args, Parser, Subcommand};
use runchart::app::ports::{CostSource, DefinitionSource};
use runchart::app::usecase::{self, Input, InputSummary, Split};
use runchart::domain::definitions::Definitions;
use runchart::domain::fact::{Cell, ConditionKey};
use runchart::domain::metric::MetricId;
use runchart::domain::slice::Slice;
use runchart::infra::definitions::TomlDefinitions;
use runchart::infra::facts_jsonl::JsonlFacts;
use runchart::infra::tokenprobe_export::CostExport;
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
            let report = match (&args.by, &args.reference, &args.other, &args.metric) {
                (Some(by), Some(reference), Some(other), Some(metric)) => {
                    let split = Split {
                        condition: ConditionKey::new(by.as_str())?,
                        reference: reference.clone(),
                        other: other.clone(),
                        cost: args.cost.as_deref().map(MetricId::new).transpose()?,
                    };
                    let metric = MetricId::new(metric.as_str())?;
                    usecase::compare_groups(&input, &definitions, &slice, &split, &metric)?
                }
                (None, _, _, _) => usecase::compare_experiments(
                    &input,
                    &definitions,
                    &slice,
                    args.experiment.as_deref(),
                )?,
                _ => bail!("--by needs --reference, --other and --metric"),
            };
            let output = if args.common.json {
                view::compare_json(&report)?
            } else {
                view::compare_text(&report)
            };
            (input.summary, output)
        }
    };
    print!("{output}");
    Ok(finish(&summary))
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
    let costs = common
        .costs
        .clone()
        .map(|path| CostExport::new(path, common.cost_key.as_str()));
    let input = usecase::load(&facts, costs.as_ref().map(|costs| costs as &dyn CostSource))?;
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
