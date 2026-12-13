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
use runchart::domain::chart::DEFAULT_EPISODE_GAP;
use runchart::domain::definitions::Definitions;
use runchart::domain::fact::{Cell, ConditionKey, Lens, Reason, Verdict};
use runchart::domain::metric::MetricId;
use runchart::domain::period::{DerivedKey, UtcOffset};
use runchart::domain::slice::{Judged, Slice};
use runchart::infra::definitions::{TomlDefinitions, command_line_param};
use runchart::infra::facts_jsonl::JsonlFacts;
use runchart::infra::time;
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
    /// against the baseline, or the summary of a value; with --by, for each
    /// value of a condition.
    Report(ReportArgs),
    /// Each defined chart's state: in control, a signal, or too short.
    Chart(ChartArgs),
    /// Two groups side by side: the defined experiments, or groups split
    /// after the fact with --by.
    Compare(CompareArgs),
    /// The analyses of the definitions, or one method run ad hoc with
    /// --method and --metric.
    Analyse(AnalyseArgs),
    /// Two lenses over the units both judged: their table, the observed
    /// agreement, Cohen's kappa, and the agreement on good and on bad apart.
    ///
    /// The verdict of a lens for a unit is its last judgement of the unit and
    /// of its trials: the last judgement of each lens stands, the same rule
    /// --judged and --reason use. A rate metric defined with standing =
    /// "first" is not followed.
    Agree(AgreeArgs),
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
    /// Only trials with this condition; may be given several times. A key
    /// derived from the time (@day, @week, @month) is read at the unit's
    /// latest trial.
    #[arg(long = "where", value_name = "KEY=VALUE")]
    conditions: Vec<String>,
    /// Only units whose standing judgement of the lens (always the latest of
    /// its judgements of the unit, whatever rule a metric gives) has this
    /// verdict; may be given several times.
    #[arg(long, value_name = "LENS=good|bad")]
    judged: Vec<String>,
    /// Only units whose standing judgement of the lens (always the latest)
    /// is bad with this reason; may be given several times.
    #[arg(long, value_name = "LENS=REASON")]
    reason: Vec<String>,
    /// Only units whose latest trial is at or after this moment (RFC 3339)
    /// or the start of this date (YYYY-MM-DD, at --utc-offset).
    #[arg(long, value_name = "MOMENT|DATE")]
    since: Option<String>,
    /// Only units whose latest trial is before this moment or the start of
    /// this date (excluded).
    #[arg(long, value_name = "MOMENT|DATE")]
    until: Option<String>,
    /// The offset from UTC the derived keys and the dates are read at
    /// (`+09:00`, `-05:00`, `Z`); UTC by default.
    #[arg(long, value_name = "OFFSET", allow_hyphen_values = true)]
    utc_offset: Option<String>,
    /// Print one JSON document instead of text.
    #[arg(long)]
    json: bool,
}

#[derive(Args)]
struct ReportArgs {
    #[command(flatten)]
    common: Common,
    /// Give every metric for each value of this condition (or derived key),
    /// a line a value and metric. The groups are split after the fact.
    #[arg(long, value_name = "KEY")]
    by: Option<String>,
    /// With --by: fold the values with fewer units than this into one row.
    #[arg(long, value_name = "N", requires = "by", value_parser = clap::value_parser!(u64).range(1..))]
    min_units: Option<u64>,
}

#[derive(Args)]
struct ChartArgs {
    #[command(flatten)]
    common: Common,
    /// List every signal of each chart (of a value chart: every point to
    /// look at) with its point, unit, time and rule, and the episodes.
    #[arg(long)]
    signals: bool,
    /// With --signals: two signals are in one episode when fewer points
    /// than this lie between them (default 20).
    #[arg(long, value_name = "N", requires = "signals")]
    episode_gap: Option<usize>,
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
    /// read as a TOML value when it parses as one (a number, true or false,
    /// "text", a list `["a","b"]`, a table `{first=100}`), and as text
    /// otherwise. A quoted value loses its quotes ("x" is the text x); a
    /// date (1979-05-27) is refused, and nan or inf read as numbers that
    /// are not finite, which a method refuses as a number.
    #[arg(long = "param", value_name = "KEY=VALUE", requires = "method")]
    params: Vec<String>,
    /// Print each finding and each of its parts on one line.
    #[arg(long, conflicts_with = "json")]
    compact: bool,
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

#[derive(Args)]
struct AgreeArgs {
    #[command(flatten)]
    common: Common,
    /// A lens: give it twice, the first lens and then the second.
    #[arg(long = "lens", value_name = "LENS", required = true)]
    lenses: Vec<String>,
    /// The method that compares the two lenses; `runchart methods` lists
    /// those that read two lenses.
    #[arg(long, value_name = "NAME", default_value = "agreement")]
    method: String,
    /// A parameter of the method (such as min_units=10); may be given
    /// several times, read as for `analyse --param`.
    #[arg(long = "param", value_name = "KEY=VALUE")]
    params: Vec<String>,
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
        Command::Report(args) => {
            let common = &args.common;
            let (input, definitions, slice) = prepare(common)?;
            let output = match &args.by {
                Some(by) => {
                    let key = condition_key(by)?;
                    let min_units = args.min_units.unwrap_or(1);
                    let report = usecase::report_by(&input, &definitions, &slice, &key, min_units)?;
                    if common.json {
                        view::report_by_json(&report)?
                    } else {
                        view::report_by_text(&report)
                    }
                }
                None => {
                    let report = usecase::report(&input, &definitions, &slice);
                    if common.json {
                        view::report_json(&report)?
                    } else {
                        view::report_text(&report)
                    }
                }
            };
            (input.summary, output)
        }
        Command::Chart(args) => {
            let common = &args.common;
            let (input, definitions, slice) = prepare(common)?;
            let report = if args.signals {
                let gap = args.episode_gap.unwrap_or(DEFAULT_EPISODE_GAP);
                usecase::chart_with_signals(&input, &definitions, &slice, gap)
            } else {
                usecase::chart(&input, &definitions, &slice)
            };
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
            } else if args.compact {
                view::analysis_compact_text(&report)
            } else {
                view::analysis_text(&report)
            };
            (input.summary, output)
        }
        Command::Agree(args) => {
            let [first, second] = args.lenses.as_slice() else {
                bail!(
                    "--lens is given twice, the first lens and then the second, not {} times",
                    args.lenses.len()
                );
            };
            let (first, second) = (Lens::new(first.as_str())?, Lens::new(second.as_str())?);
            let (input, _, slice) = prepare(&args.common)?;
            let report = usecase::agree(
                &input,
                &slice,
                &args.method,
                params(&args.params)?,
                &first,
                &second,
            )?;
            let output = if args.common.json {
                view::agreement_json(&report)?
            } else {
                view::agreement_text(&report)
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
        condition: condition_key(by)?,
        reference: reference.to_owned(),
        other: other.to_owned(),
        cost: cost.map(MetricId::new).transpose()?,
    }))
}

/// A condition key of the command line: a recorded key, or one of the keys
/// derived from the time.
fn condition_key(text: &str) -> anyhow::Result<ConditionKey> {
    let key = ConditionKey::new(text)?;
    DerivedKey::check(&key)?;
    Ok(key)
}

/// Reads `--param KEY=VALUE`, the value by the definitions adapter: a TOML
/// value when it parses as one, else text.
fn params(given: &[String]) -> anyhow::Result<BTreeMap<String, Param>> {
    let mut params = BTreeMap::new();
    for pair in given {
        let (key, value) = pair
            .split_once('=')
            .with_context(|| format!("--param takes KEY=VALUE, not {pair:?}"))?;
        let param =
            command_line_param(key, value).map_err(|reason| anyhow::anyhow!("--param {reason}"))?;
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
    let offset = match &common.utc_offset {
        Some(text) => time::parse_offset(text).with_context(|| {
            format!("--utc-offset takes +hh:mm, -hh:mm or Z (at most 23:59), not {text:?}")
        })?,
        None => UtcOffset::UTC,
    };
    let bound = |flag: &str, text: &Option<String>| -> anyhow::Result<_> {
        text.as_ref()
            .map(|text| {
                time::parse_bound(text, offset).with_context(|| {
                    format!("--{flag} takes an RFC 3339 moment or a date YYYY-MM-DD, not {text:?}")
                })
            })
            .transpose()
    };
    let mut slice = Slice::whole().with_offset(offset).within(
        bound("since", &common.since)?,
        bound("until", &common.until)?,
    )?;
    if let Some(cell) = &common.cell {
        slice = slice.with_cell(Cell::new(cell.as_str())?);
    }
    for condition in &common.conditions {
        let (key, value) = condition
            .split_once('=')
            .with_context(|| format!("--where takes KEY=VALUE, not {condition:?}"))?;
        slice = slice.with_condition(condition_key(key)?, value);
    }
    for given in &common.judged {
        slice = slice.with_judged(judged_verdict(given)?);
    }
    for given in &common.reason {
        slice = slice.with_judged(judged_reason(given)?);
    }
    Ok(slice)
}

/// Reads `--judged LENS=good|bad`.
fn judged_verdict(text: &str) -> anyhow::Result<Judged> {
    let usage = || format!("--judged takes LENS=good or LENS=bad, not {text:?}");
    let (lens, verdict) = text.split_once('=').with_context(usage)?;
    let verdict = match verdict {
        "good" => Verdict::Good,
        "bad" => Verdict::Bad,
        _ => bail!(usage()),
    };
    Ok(Judged::Verdict {
        lens: Lens::new(lens).with_context(usage)?,
        verdict,
    })
}

/// Reads `--reason LENS=REASON`.
fn judged_reason(text: &str) -> anyhow::Result<Judged> {
    let usage = || format!("--reason takes LENS=REASON, not {text:?}");
    let (lens, reason) = text.split_once('=').with_context(usage)?;
    Ok(Judged::Reason {
        lens: Lens::new(lens).with_context(usage)?,
        reason: Reason::new(reason).with_context(usage)?,
    })
}
