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
use clap::{Args, Parser, Subcommand, ValueEnum};
use runchart::app::ports::{CostSource, DefinitionSource, EventSource};
use runchart::app::usecase::{self, Input, InputSummary, Split, SplitPoint};
use runchart::domain::analysis::{METHODS, Param};
use runchart::domain::chart::{DEFAULT_EPISODE_GAP, ReferencePeriod};
use runchart::domain::definitions::Definitions;
use runchart::domain::event::DEFAULT_DISTANCE;
use runchart::domain::fact::{Cell, ConditionKey, Lens, Reason, Timestamp, Verdict};
use runchart::domain::metric::MetricId;
use runchart::domain::period::{DerivedKey, UtcOffset};
use runchart::domain::slice::{Judged, Slice, ValueBound};
use runchart::infra::definitions::{TomlDefinitions, command_line_param};
use runchart::infra::events::TomlEvents;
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
    /// Each defined chart's state: in control, a signal, or too short; or
    /// the chart of one metric named with --metric.
    Chart(ChartArgs),
    /// Two groups side by side: the defined experiments, groups split after
    /// the fact with --by, or the units before and after a moment with
    /// --around or --split-at.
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
    /// derived from the time (@day, @week, @month, @hour, @weekday) is read
    /// at the unit's latest trial.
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
    /// Only units whose value is on this side of a bound. BOUND is a name,
    /// a comparison and a number: NAME>=N, NAME>N, NAME<=N or NAME<N, in
    /// quotes for the shell ('cost>=10'). NAME is cost, duration, @trials
    /// or the name of a value, summed over the unit's trials as a metric
    /// of it reads it (@trials is their count); may be given several
    /// times. A unit without the value is left out, and the output says
    /// how many.
    // The value name holds no `<` or `>`: the help puts it between angle
    // brackets, and `<NAME>=N>` read as a form the option does not take.
    #[arg(long = "where-value", value_name = "BOUND")]
    values: Vec<String>,
    /// Only units whose latest trial is at or after this moment (RFC 3339)
    /// or the start of this date (YYYY-MM-DD, at --utc-offset).
    #[arg(long, value_name = "MOMENT|DATE")]
    since: Option<String>,
    /// Only units whose latest trial is before this moment or the start of
    /// this date (excluded).
    #[arg(long, value_name = "MOMENT|DATE")]
    until: Option<String>,
    /// The offset from UTC the derived keys and the dates are read at and
    /// the moments of the output are written at (`+09:00`, `-05:00`, `Z`);
    /// UTC by default.
    #[arg(long, value_name = "OFFSET", allow_hyphen_values = true)]
    utc_offset: Option<String>,
    /// Print one JSON document instead of text.
    #[arg(long)]
    json: bool,
    /// How the lines not read are listed on the error stream: `first`, for
    /// each kind of fault its count and its first 3 lines; `all`, every line.
    #[arg(long, value_enum, value_name = "first|all", default_value = "first")]
    unread: UnreadArg,
}

/// The values of `--unread`.
#[derive(Clone, Copy, ValueEnum)]
enum UnreadArg {
    /// For each reason, its count and its first lines.
    First,
    /// Every line.
    All,
}

impl From<UnreadArg> for view::UnreadListing {
    fn from(arg: UnreadArg) -> Self {
        match arg {
            UnreadArg::First => Self::First,
            UnreadArg::All => Self::All,
        }
    }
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
    /// With --by: print one row a group, the metrics as columns, and the
    /// counts of units in a closing line.
    #[arg(long, requires = "by", conflicts_with = "json")]
    compact: bool,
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
    /// Draw the default chart of this metric instead of the defined charts:
    /// the CUSUM of the upper side for a rate, XmR for a value.
    #[arg(long, value_name = "ID")]
    metric: Option<String>,
    /// What a definition would set for the chart of --metric (p0, p1,
    /// p1_lower, side, arl0, period, min_units, limits, scale); may be given
    /// several times, read as for `analyse --param`.
    #[arg(long = "param", value_name = "KEY=VALUE", requires = "metric")]
    params: Vec<String>,
    /// The baseline of --metric: the points strictly before this moment (RFC
    /// 3339) or before the start of this date (YYYY-MM-DD, at --utc-offset),
    /// as --until reads it; of a p chart, the periods that end at or before
    /// it.
    #[arg(
        long,
        value_name = "MOMENT|DATE",
        requires = "metric",
        conflicts_with = "baseline_first"
    )]
    baseline_until: Option<String>,
    /// The baseline of --metric: its first N points (of a p chart: periods).
    /// Without it or --baseline-until: a tenth of the series, 100 to 1000
    /// points of a CUSUM and 20 to 100 of XmR, 12 periods of a p chart, or
    /// half a shorter series.
    #[arg(long, value_name = "N", requires = "metric")]
    baseline_first: Option<usize>,
    /// An events file (TOML, version 1): each chart lists the events in its
    /// series and those shortly before its signals.
    #[arg(long, value_name = "FILE")]
    events: Option<PathBuf>,
    /// With --events: how far before a signal an event is listed beside it
    /// (7d, 12h, 30m; default 7d).
    #[arg(long, value_name = "SPAN", requires = "events")]
    event_window: Option<String>,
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
    /// The metric the two groups (or the two sides of a moment) are
    /// compared on; with --by, --around or --split-at.
    #[arg(long, value_name = "ID")]
    metric: Option<String>,
    /// The value metric whose ratio of medians between the two groups is
    /// shown beside the difference.
    #[arg(long, value_name = "ID", requires = "metric")]
    cost: Option<String>,
    /// The units before this event of --events against the units from it
    /// on, records split after the fact; may be given several times, one
    /// reading each.
    #[arg(
        long,
        value_name = "NAME",
        requires_all = ["events", "metric"],
        conflicts_with_all = ["by", "experiment"]
    )]
    around: Vec<String>,
    /// The units before this moment (RFC 3339, or the start of a date at
    /// --utc-offset) against the units from it on, as --around reads an
    /// event; may be given several times.
    #[arg(
        long,
        value_name = "MOMENT|DATE",
        requires = "metric",
        conflicts_with_all = ["by", "experiment"]
    )]
    split_at: Vec<String>,
    /// An events file (TOML, version 1), for --around.
    #[arg(long, value_name = "FILE")]
    events: Option<PathBuf>,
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
    /// date (2026-12-01) or a date and time with an offset
    /// (2026-12-01T09:00:00+09:00) is a moment, as `split` of the window
    /// methods takes; nan or inf read as numbers that are not finite, which
    /// a method refuses as a number.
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
                    } else if args.compact {
                        view::report_by_compact_text(&report)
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
            let mut report = match &args.metric {
                Some(metric) => {
                    let baseline = match (&args.baseline_until, args.baseline_first) {
                        (Some(text), _) => Some(ReferencePeriod::Until(moment(
                            "baseline-until",
                            text,
                            slice.offset(),
                        )?)),
                        (None, Some(count)) => Some(ReferencePeriod::First(count)),
                        (None, None) => None,
                    };
                    usecase::chart_of_metric(
                        &input,
                        &definitions,
                        &slice,
                        &MetricId::new(metric.as_str())?,
                        baseline,
                        params(&args.params)?,
                    )?
                }
                None => usecase::chart(&input, &definitions, &slice),
            };
            if args.signals {
                let gap = args.episode_gap.unwrap_or(DEFAULT_EPISODE_GAP);
                report = usecase::with_signals(report, gap);
            }
            if let Some(path) = &args.events {
                let events = TomlEvents::new(path.clone(), slice.offset()).events()?;
                let distance = match &args.event_window {
                    Some(text) => time::parse_duration(text).with_context(|| {
                        format!("--event-window takes a span such as 7d, 12h or 30m, not {text:?}")
                    })?,
                    None => DEFAULT_DISTANCE,
                };
                report = usecase::with_events(report, &events, distance);
            }
            let output = if common.json {
                view::chart_json(&report)?
            } else {
                view::chart_text(&report)
            };
            (input.summary, output)
        }
        Command::Compare(args) if !args.around.is_empty() || !args.split_at.is_empty() => {
            let (input, definitions, slice) = prepare(&args.common)?;
            // clap gives --metric with --around and --split-at, and --events
            // with --around.
            let metric = args
                .metric
                .as_deref()
                .context("--around and --split-at need --metric")?;
            let mut points = Vec::new();
            if let Some(path) = &args.events
                && !args.around.is_empty()
            {
                let events = TomlEvents::new(path.clone(), slice.offset()).events()?;
                points.extend(usecase::split_points(&events, &args.around)?);
            }
            for text in &args.split_at {
                points.push(SplitPoint::Moment(moment(
                    "split-at",
                    text,
                    slice.offset(),
                )?));
            }
            let cost = args.cost.as_deref().map(MetricId::new).transpose()?;
            let report = usecase::compare_before_after(
                &input,
                &definitions,
                &slice,
                &points,
                &MetricId::new(metric)?,
                cost.as_ref(),
            )?;
            let output = if args.common.json {
                view::before_after_json(&report)?
            } else {
                view::before_after_text(&report)
            };
            (input.summary, output)
        }
        Command::Compare(args) => {
            if args.by.is_none() && (args.metric.is_some() || args.cost.is_some()) {
                bail!("--metric and --cost name what --by, --around or --split-at compare");
            }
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
    Ok(finish(&summary, cli.command.unread()))
}

impl Command {
    /// How the notice lists the unread lines: the `--unread` of a command
    /// that reads records.
    fn unread(&self) -> view::UnreadListing {
        let common = match self {
            Self::Report(args) => &args.common,
            Self::Chart(args) => &args.common,
            Self::Compare(args) => &args.common,
            Self::Analyse(args) => &args.common,
            Self::Agree(args) => &args.common,
            Self::Methods => return view::UnreadListing::First,
        };
        common.unread.into()
    }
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

/// Reads a moment of the command line: an RFC 3339 moment, or the start of
/// a date at the offset given. `flag` names the option, for the error.
fn moment(flag: &str, text: &str, offset: UtcOffset) -> anyhow::Result<Timestamp> {
    time::parse_bound(text, offset).with_context(|| {
        format!("--{flag} takes an RFC 3339 moment or a date YYYY-MM-DD, not {text:?}")
    })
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

/// Reports the unread lines on the error stream, listed as `--unread`
/// asks, and picks the exit code, whatever the listing.
fn finish(summary: &InputSummary, listing: view::UnreadListing) -> u8 {
    if summary.unread.is_empty() {
        EXIT_OK
    } else {
        eprint!("{}", view::unread_text(summary, listing));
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
    for given in &common.values {
        let bound = ValueBound::read(given).with_context(|| {
            format!("--where-value takes NAME>=N, NAME>N, NAME<=N or NAME<N, not {given:?}")
        })?;
        slice = slice.with_value(bound);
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
