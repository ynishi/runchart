//! Views: a result of a use case as text for a person, or as one JSON
//! document for another tool.
//!
//! Both views are built from the same result value, so they carry the same
//! figures. A view decides nothing: every state and verdict it prints was
//! made by the domain, and every `match` on one is exhaustive, so a new
//! variant does not compile until the views print it.
//!
//! The JSON form has a version (`"v"`, [`JSON_VERSION`]): each figure with
//! its counts, each state and verdict as its name, the versions of the
//! definitions used, and the account of the input (lines read, lines unread,
//! costs that reached no trial).
//!
//! ```text
//! result value ──(mapper functions)──► private DTO types ──(serde_json)──► JSON text
//! ```
//!
//! The DTO types of this module, serialised with `serde`, are the one
//! definition of the JSON form: a key or a name of a state is written there
//! and nowhere else. The types of the domain carry no `serde` derive, so a
//! change inside the domain changes the JSON only through a mapper here.
//!
//! Added to version 1, each as keys and lines added to what was there:
//!
//! - a chart that was drawn prints, after its lines as before, one line
//!   `signals: N, latest at point …; at the end: …` and its JSON row gains
//!   `signals` (`count`, `latest`, `at_end`); the state and its first signal
//!   are as before. The end state uses the words of the chart's own state: a
//!   rate chart is `in control, statistic 0.250` or `in a signal at point
//!   …: <rule>` at the end (JSON `at_end.state` `in_control` or `signal`, and
//!   `signals.end_statistic`, the CUSUM statistic at the last point), a value
//!   chart `in control` or `a point to look at at point …: <rule>` (JSON
//!   `in_control` or `look_at`; a value chart never says `signal`);
//! - an XmR chart prints `(held at 0: a value cannot be negative)` after a
//!   lower limit held at 0 and names the log scale with the values of 0 left
//!   out; on the log scale it prints the limit of the range as the factor it
//!   is (`limit of the range ×3.000`). Its JSON row gains `scale`,
//!   `left_out_at_zero`, `limits.lower_held_at_zero` and
//!   `limits.lower_computed`. The one change to a key of version 1: `lower`
//!   is now held at 0 when it was computed below it, and `lower_computed`
//!   carries the value `lower` had before;
//! - a comparison with costs prints, after the line of the ratio of the
//!   median costs, a line `change of the mean cost (<other> against
//!   <reference>): +x.x%`, and its JSON row gains `cost_mean_change` (in
//!   percent);
//! - the summary of a value prints `sum`, `mean` and `p90` after `max`, and
//!   from 10 units `share of the largest tenth`; its JSON row gains `sum`,
//!   `mean`, `p90` and `largest_tenth_share` (null below 10 units);
//! - a comparison with costs reads them over the units with both a verdict
//!   and the cost (a correction: the numbers can change), and prints after
//!   its cost lines `cost over the units with both a verdict and the cost:
//!   <reference> n of j judged and c carrying the cost; <other> …`; its JSON
//!   row gains `cost_units` (`reference` and `other`, each `judged`,
//!   `carrying`, `with_both`; the key is left out without a cost, so the
//!   row without `--cost` is as before);
//! - with `--signals` (only then), each drawn chart prints every signal on
//!   a line and its episodes, and its JSON row gains `signal_list` and
//!   `episodes` (`gap`, `items` of `first`, `last`, `count`); a value chart
//!   says `point to look at` and its row gains `points_to_look_at` instead,
//!   never a key or a word `signal`;
//! - when a trial was left out for its id (a second trial of an id is an
//!   unread line), the line `input:` and the count of unread lines on the
//!   error stream add `(of them r the same trial again, c another trial
//!   under a used id)`, and `input` gains `repeated_trials` and
//!   `conflicting_trials`; both keys are left out when 0, so an input
//!   without such lines prints as before;
//! - every chart prints a line `baseline: N points, from <first> to <last>;
//!   centre <c>` (the window of its reference and the centre it gave: `p0`
//!   of a CUSUM, the centre line of XmR, the pooled share of a p chart), and
//!   its JSON row gains `baseline` (`points`, `first`, `last`, `centre`). A
//!   default baseline says after its count how the count was chosen (`(a
//!   tenth of the series)`, `(a tenth of the series, at least 100)`, `(a
//!   tenth of the series, at most 1000)`, `(the default)`), and `baseline`
//!   gains `chosen` (`tenth`, `tenth_below_least`, `tenth_above_most`,
//!   `fixed`; left out for a baseline the user gave, whose line says
//!   nothing more). A default baseline shortened to half the series adds to
//!   the line `; shortened from <count> to <N>: the series has <n> points;
//!   fix it with --baseline-first or --baseline-until`, and `baseline` gains
//!   `shortened_from` (left out otherwise); a chart too short for half its
//!   series to reach the floor of its method adds to its state `; the
//!   default baseline is half the series and needs at least <f> points:
//!   give one with --baseline-first or --baseline-until`. A default baseline
//!   of a CUSUM whose centre is far from the rest of the series is followed
//!   by the line `the default baseline is far from the rest of the series:
//!   the <rate> after it, r, lies outside the 99% interval of the
//!   baseline's, [l, u]; give a baseline with --baseline-first or
//!   --baseline-until`, and `baseline` gains `far_from_rest` (`rest`,
//!   `interval`; left out otherwise, and always for XmR and a p chart).
//!   Every way to fix a chart is named where
//!   the chart came from: the options for `chart --metric`, the keys
//!   (`"reference"`, `"period"`, …) for a chart of the definitions file; a
//!   reference too short says `change it with --baseline-first or
//!   --baseline-until` (of a p chart `…, or --param period=`) or `change
//!   "reference" of the chart in the definitions file` where it said
//!   `change the period in the definition`, and a chart that cannot be
//!   drawn for a reason of its baseline or its limits ends its reason (JSON
//!   `reason` too) with the same words;
//! - a rate chart prints, before its line of signals, `false signals
//!   expected by chance at the average run length reached: e in n points
//!   looked at, at most m at 99%; c counted: within what chance gives` (or
//!   `more than chance gives`), and its JSON row gains `false_signals`
//!   (`points`, `expected`, `at_most`, `count`, `reading` `within` or
//!   `above`) and `sides`, one entry a side watched (`design` with its
//!   `side`, `statistic`, `signals`, `end_statistic`, `false_signals`). A
//!   chart of the lower side prints `lower Bernoulli CUSUM (a fall of the
//!   rate of failure, p1 below p0)`, and its signals the rule
//!   `lower_above_limit`; a chart of both sides adds a line for each side
//!   with its own signals. `statistic`, `design` and `signals.end_statistic`
//!   stay those of the first side watched, so a chart of the upper side
//!   reads as before;
//! - a p chart (JSON `kind` `period`, `method` `p_chart`) prints its
//!   period, its limits rule, its baseline and one line a period (`key:
//!   good/units  rate r  limits [l, u]: within`, `SIGNAL above its upper
//!   limit`, `SIGNAL below its lower limit`, `not judged (too few units)` or
//!   `reference`); its points are periods (`period N looked at`). With
//!   Laney's p′ limits the rule reads `Laney's p′ limits of a period of n
//!   units p ± 3 s sqrt(p (1 - p) / n)` and a line follows it, `limits:
//!   laney, scale s <s> from <k> judged reference periods` (with `; chosen
//!   by auto: …` when `limits` was auto); binomial limits chosen by auto
//!   add `limits: binomial, chosen by auto: the reference holds <k> judged
//!   periods, and laney takes 6 or more`, and binomial limits asked for add
//!   `limits: binomial, asked; <k> judged reference periods`, so the count
//!   of judged reference periods is in the text as in the JSON. While the
//!   chart has no centre, no limits were used yet: the rule is that of the
//!   limits asked for, and under auto it says that the limits are chosen
//!   once the reference is drawn. Its JSON row gains `limits_used`
//!   (`limits` `binomial` or `laney`, `chosen_by` `auto` or `asked`,
//!   `judged_periods`, and `scale` for laney; null while the chart has no
//!   centre);
//! - with `--events`, each chart prints `events in the series: …` and, when
//!   it signalled, `events within <distance> before the first signal: …`
//!   (of a value chart: the first point to look at); with `--signals` too,
//!   each signal and episode of the listing is followed by `events within
//!   <distance> before it: …`. Its JSON row gains `events`. Without
//!   `--events` nothing changes;
//! - a comparison with costs prints `units judged left out for want of the
//!   cost: <reference> n units, b of them bad; <other> …` and, for a group
//!   the rule of the units left out finds a problem in, `the change of the
//!   cost does not stand for the group: <reason>`; its JSON row gains
//!   `cost_units.*.left_out`, `cost_units.*.left_out_bad` and
//!   `cost_problems` (left out when there is none);
//! - an experiment whose groups do not overlap in time is printed with its
//!   figures, the time range of each group and a note, and no verdict; its
//!   JSON row has the assignment `apart_in_time`, the state `not_judged` and
//!   `time_ranges`;
//! - a finding whose units leave out units in a way that can change the
//!   answer has the evidence `not representative: <reason>; no conclusion`
//!   (JSON `unrepresentative`, with `reason`).
//!
//! `compare --around` and `compare --split-at` print a before/after reading
//! a moment, in the envelope of `compare` with rows of their own form: the
//! moment (`point`, `kind` `event` with the event's `name`, `at`, `note` and
//! `scope`, or `moment`), the assignment `after_the_fact`, and `before` and
//! `after` each with its `estimate` and the `first` and `last` moment of its
//! units, then the difference and the cost as a comparison has them. Its
//! text says on every reading that the records were split after the fact at
//! a moment, not an experiment, and gives no verdict.
//!
//! `agree` prints in the envelope of the other commands (`command`
//! `agree`) one row: the two lenses under `lenses` (`first`, `second`),
//! `counts`, and its finding with the keys of the finding of an `analyse`
//! row (`method`, `evidence`, `figures`, `parts`, `conclusion`, `notes`).
//! Its text is the title `lenses <first> and <second> <method>` and the
//! finding as `analyse` prints one.
//!
//! `report --by` is a document of its own form in the same envelope: under
//! `by` the condition, `min_units`, the assignment (`after_the_fact`) and
//! the groups in their order; a row for each metric and group, with the
//! group (`kind` `value`, `not_recorded` or `folded`, and its heading) and
//! the figure of a row of `report`. Its text says that the groups were split
//! after the fact.
//!
//! A slice that selects by judgement (`judged <lens>=bad`, `reason
//! <lens>=<reason>`) names its conditions in the line `slice:`. In the text
//! of `report` (and `report --by`), each condition the result lists as held
//! by no unit of the slice adds the line `no unit of the slice was judged
//! so: <condition>` after the header.
//!
//! A metric with no counted unit in the whole slice is left out of the text
//! of `report` (of `report --by`: no counted unit in any group), and one
//! closing line names the metrics left out, `metrics left out, no unit of
//! the slice counted: <metric>, … (--json gives them)`. The JSON keeps
//! their rows. On files of many lines such a metric (a cost or a duration
//! that is not recorded) printed a full line for every group, every time.
//!
//! The notice of unread lines on the error stream gives, by default, a line
//! a reason: `<n> lines not read: <reason> (at <source>:<line>, …)`, the
//! first [`UNREAD_SHOWN`] lines of the reason and `and <m> more`, the
//! reasons in the order first met, then the count of every unread line;
//! [`UnreadListing::All`] (`--unread all`) lists every line as
//! `<source>:<line>: not read: <reason>`. A reason is its text word for
//! word, as `input.unread[].reason` of the JSON holds it, so the count of a
//! reason is the count of the JSON lines with that text; a reason that
//! names something of its own line (the id and line of the first trial of
//! an id, a column of a line that is not JSON) is a reason of its own.
//!
//! `report --by --compact` is a second text form of a report by a key: the
//! header and the heading of the long form, a table of one row a group with
//! the metrics as columns (a rate: `good/total`, `rate`, `95%`; a value:
//! `n`, `median`, `p90`, `sum`), each figure printed as the long form prints
//! it, then the line `over every group: <metric> units …; …` with the counts
//! of each metric added over its groups. That line has no key in the JSON:
//! it is the sum of the per-group counts the JSON gives in each group's
//! row. The standing against the baseline
//! and the other figures of a value are in the long form and the JSON.
//!
//! `analyse --compact` is a second text form of an analysis, built from the
//! [`Finding`] alone as the first is: the conclusion and the finding's own
//! figures on one line (`label value, label value`), each part on one line
//! (`<heading>: label value, …`), then the notes and the counts.
//!
//! A row of `analyse` on a rate, and the row of `agree`, read the units of
//! every cell of the slice, and a lens is often judged on the units of one
//! cell only. When the units lie in several cells and the lens judges no
//! unit of some of them ([`NeverJudged`]), a line under the counts says so:
//! `of the <n> with no judgement, <m> are units of a cell where the lens of
//! the metric judges no unit: <cell> <units>, …` (for `agree`, `one of the
//! two lenses`), and when those are more than half of the units of the row,
//! `most units of the slice are in such cells: give --cell to read the cell
//! that is judged`. The JSON row gains `never_judged_cells` (`cell`,
//! `units`), left out when there is none. The counts themselves are
//! unchanged, and a slice of one cell prints as before.
//!
//! A value of a metric (the median, the largest, the sum, the mean and the
//! 90th percentile of `report`, the centre and the limits of an XmR chart,
//! and the total of the costs that reached no trial) is printed with three
//! decimals, and a value that rounds to less than 0.1 with as many
//! decimals, up to 12, as show three significant figures (`0.00400`,
//! `0.000400`), so two small values that differ do not both read `0.000`.
//! A value at or above 0.1 and a value of 0 print as before. The JSON
//! holds the number as it is.
//!
//! Wording kept on purpose:
//!
//! - a chart in control says so, and that nothing calls for action;
//! - a signal on a value is "a point to look at", not a call to act;
//! - groups assigned by an experiment and groups split after the fact are
//!   named differently, because only the first supports a claim about cause.
//!
//! An analysis is printed from its [`Finding`] alone, whatever its method:
//! the method's name, the evidence, each figure by its [`Quantity`] and
//! [`Unit`], the parts, the conclusion's code and words, and the notes. No
//! code here names a method. In text:
//!
//! | unit | printed |
//! |---|---|
//! | proportion, number | 3 decimals |
//! | ratio | 3 decimals; a ratio that is not 1 and would print `1.000` takes the fewest decimals, up to 12, that show which side of 1 it is on |
//! | probability | 4 decimals |
//! | points | signed, 1 decimal, `pt` |
//! | percent | signed, 1 decimal, `%` |
//!
//! The decimals of each unit are [`Unit::decimals`], the one place they are
//! written. An interval is printed as `95% [a, b]`, each end by the same
//! rule. A number is
//! printed by its unit and by nothing else: no figure changes how another is
//! printed. Where a method needs a figure told from the line it is read
//! against, the method says so in a note.
//!
//! In the JSON of `analyse`, a figure of the kind `point` holds the id of its
//! unit of work under `unit_id`; the key `unit` of a figure always means the
//! unit of measure.
//!
//! The runs a source of costs could give no cost for are printed in the
//! header and in `input.unpriced_runs` only when there are some, so a result
//! without them prints as before.
//!
//! Errors: a `*_json` function fails only when `serde_json` cannot write the
//! document; the error is handed back as it is.

use std::collections::HashMap;

use serde::Serialize;

use super::time;
use crate::app::ports::Unread;
use crate::app::usecase::{
    AgreementReport, AnalysisReport, AnalysisRow, BeforeAfterReport, BeforeAfterRow, ByReport,
    ByRow, ChartReport, CompareKind, CompareReport, CompareRow, Episodes, InputSummary, Report,
    RowEvents, SplitPoint,
};
use crate::domain::analysis::classic::chance_words;
use crate::domain::analysis::{Evidence, Finding, Labelled, Method, Quantity, Unit};
use crate::domain::chart::{
    AtEnd, Chart, ChartOrigin, Chosen, CusumDesign, DefaultBaseline, Episode, FalseSignals,
    LANEY_AUTO_PERIODS, LimitsChoice, LimitsUsed, PChart, PERIOD_REFERENCE_SETTINGS, PeriodRow,
    PeriodStanding, REFERENCE_SETTINGS, Raised, RateChart, RateRule, RateState, Scale, Setting,
    Side, SideChart, SignalPoint, Signals, Spread, ValueChart, ValueRule, ValueState, Watch,
    XmrLimits,
};
use crate::domain::compare::{
    APART_IN_TIME, Comparison, CostUnits, Difference, ExperimentState, LeftOutProblem, Outcome,
};
use crate::domain::definitions::{Drawn, Target};
use crate::domain::estimate::{Interval, RateEstimate, Standing};
use crate::domain::event::{Distance, Event};
use crate::domain::group::Group;
use crate::domain::metric::{Counts, Figure, Measurement, NeverJudged, SeriesKey};
use crate::domain::period::TimeRange;
use crate::domain::slice::Judged;

/// The version of the JSON form.
pub const JSON_VERSION: u32 = 1;

fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| format!("{value:.3}"))
}

/// The decimals a value of a metric is printed with at or above 0.1, and
/// the significant figures it keeps below.
const VALUE_FIGURES: usize = 3;
/// The most decimals a small value of a metric is printed with.
const MAX_VALUE_DECIMALS: usize = 12;

/// A value of a metric (a cost, a time, a count of tokens): three decimals,
/// and a value that rounds to less than 0.1 as many decimals as show three
/// significant figures, so that two small values that differ do not both
/// print as `0.000`. A value of 0 prints as `0.000`.
///
/// The decimals are read from the value rounded to three significant
/// figures (its exponent in the form `d.dde-n`), so a value just under a
/// power of ten prints with three figures like the others (`0.09996` as
/// `0.100`).
fn amount_text(value: f64) -> String {
    let rounded = format!("{:.*e}", VALUE_FIGURES - 1, value.abs());
    let exponent = rounded
        .rsplit_once('e')
        .and_then(|(_, exponent)| exponent.parse::<i32>().ok())
        .unwrap_or(0);
    let decimals = if exponent >= -1 {
        VALUE_FIGURES
    } else {
        let leading = usize::try_from(exponent.unsigned_abs()).unwrap_or(MAX_VALUE_DECIMALS);
        (leading + VALUE_FIGURES - 1).min(MAX_VALUE_DECIMALS)
    };
    format!("{value:.decimals$}")
}

/// A value of a metric that may be missing: [`amount_text`], or `-`.
fn amount(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), amount_text)
}

fn interval_text(interval: Option<Interval>) -> String {
    interval.map_or_else(
        || "[-, -]".to_owned(),
        |interval| format!("[{:.3}, {:.3}]", interval.lower, interval.upper),
    )
}

fn counts_text(counts: Counts) -> String {
    format!(
        "units {}: counted {}, no judgement {}, absent value {}",
        counts.selected, counts.counted, counts.no_judgement, counts.absent_value
    )
}

fn standing_text(standing: Standing) -> &'static str {
    match standing {
        Standing::AtOrAbove => "at or above",
        Standing::Below => "below",
        Standing::CannotTell => "cannot tell",
    }
}

/// The trials left out for their id among the unread lines, in words:
/// ` (of them 1 the same trial again, 1 another trial under a used id)`, or
/// nothing when there is none.
fn seen_again_text(input: &InputSummary) -> String {
    if input.repeated_trials == 0 && input.conflicting_trials == 0 {
        return String::new();
    }
    format!(
        " (of them {} the same trial again, {} another trial under a used id)",
        input.repeated_trials, input.conflicting_trials
    )
}

fn header(slice: &impl std::fmt::Display, input: &InputSummary) -> String {
    let mut text = format!(
        "slice: {slice}\ninput: {} lines read, {} unread{}",
        input.lines_read,
        input.unread.len(),
        seen_again_text(input)
    );
    if !input.unattributed.is_empty() {
        let total: f64 = input
            .unattributed
            .iter()
            .map(|cost| cost.amount.get())
            .sum();
        text.push_str(&format!(
            ", {} costs reached no trial (total {})",
            input.unattributed.len(),
            amount_text(total)
        ));
    }
    text.push('\n');
    for run in &input.unpriced {
        text.push_str(&format!(
            "no cost for the run {}: {}\n",
            run.run, run.reason
        ));
    }
    text
}

/// How the notice of unread lines lists them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnreadListing {
    /// A line for each reason: its count, its first [`UNREAD_SHOWN`] lines
    /// and how many more there are.
    First,
    /// Every line, one a line.
    All,
}

/// How many lines of one reason the notice names before it counts the rest
/// ([`UnreadListing::First`]).
pub const UNREAD_SHOWN: usize = 3;

/// The unread lines grouped by their reason, word for word as the line of
/// JSON `input.unread` holds it, in the order each reason was first met;
/// the lines of a reason keep their order.
fn unread_by_reason(input: &InputSummary) -> Vec<(&str, Vec<&Unread>)> {
    let mut groups: Vec<(&str, Vec<&Unread>)> = Vec::new();
    let mut index: HashMap<&str, usize> = HashMap::new();
    for unread in &input.unread {
        let reason = unread.reason.as_str();
        let at = *index.entry(reason).or_insert_with(|| {
            groups.push((reason, Vec::new()));
            groups.len() - 1
        });
        if let Some((_, lines)) = groups.get_mut(at) {
            lines.push(unread);
        }
    }
    groups
}

/// Where an unread line is: `<source>:<line>`.
fn unread_at(unread: &Unread) -> String {
    format!("{}:{}", unread.source, unread.line)
}

/// The notice of the unread lines of the input, for the error stream, closed
/// by their count. Empty when every line was read.
///
/// [`UnreadListing::First`] gives a line a reason, `<n> lines not read:
/// <reason> (at <source>:<line>, …)`, naming the first [`UNREAD_SHOWN`]
/// lines and then `and <m> more`; when it left lines out, the closing line
/// adds `; --unread all lists every line`. [`UnreadListing::All`] gives
/// every line as `<source>:<line>: not read: <reason>`.
#[must_use]
pub fn unread_text(input: &InputSummary, listing: UnreadListing) -> String {
    if input.unread.is_empty() {
        return String::new();
    }
    let mut text = String::new();
    let mut cut = false;
    match listing {
        UnreadListing::All => {
            for unread in &input.unread {
                text.push_str(&format!(
                    "{}: not read: {}\n",
                    unread_at(unread),
                    unread.reason
                ));
            }
        }
        UnreadListing::First => {
            for (reason, lines) in unread_by_reason(input) {
                let shown: Vec<String> = lines
                    .iter()
                    .take(UNREAD_SHOWN)
                    .map(|unread| unread_at(unread))
                    .collect();
                let more = lines.len().saturating_sub(shown.len());
                let more = if more == 0 {
                    String::new()
                } else {
                    cut = true;
                    format!(" and {more} more")
                };
                let count = if lines.len() == 1 {
                    "1 line".to_owned()
                } else {
                    format!("{} lines", lines.len())
                };
                text.push_str(&format!(
                    "{count} not read: {reason} (at {}{more})\n",
                    shown.join(", ")
                ));
            }
        }
    }
    let total = if input.unread.len() == 1 {
        "1 line was".to_owned()
    } else {
        format!("{} lines were", input.unread.len())
    };
    text.push_str(&format!(
        "{total} not read{}{}\n",
        seen_again_text(input),
        if cut {
            "; --unread all lists every line"
        } else {
            ""
        }
    ));
    text
}

/// Whether a metric is left out of the text: no unit of the slice was
/// counted for it, in any of the rows given (the one row of `report`, or
/// every group of `report --by`). The JSON keeps its rows.
fn counted_by_none(counts: impl IntoIterator<Item = Counts>) -> bool {
    counts.into_iter().all(|counts| counts.counted == 0)
}

/// The closing line naming the metrics left out of the text by
/// [`counted_by_none`], or nothing when there is none.
fn left_out_text<'a>(keys: impl IntoIterator<Item = &'a SeriesKey>) -> String {
    let names: Vec<String> = keys.into_iter().map(ToString::to_string).collect();
    if names.is_empty() {
        return String::new();
    }
    format!(
        "metrics left out, no unit of the slice counted: {} (--json gives them)\n",
        names.join(", ")
    )
}

/// One line for each judgement condition of the slice that no unit holds,
/// as the result lists them.
fn unheld_text(unheld: &[Judged]) -> String {
    unheld
        .iter()
        .map(|judged| format!("no unit of the slice was judged so: {judged}\n"))
        .collect()
}

/// A report as text.
#[must_use]
pub fn report_text(report: &Report) -> String {
    let mut text = header(&report.slice, &report.input);
    text.push_str(&unheld_text(&report.unheld));
    if report.rows.is_empty() {
        text.push_str("no metric is defined\n");
    }
    let mut left_out = Vec::new();
    for row in &report.rows {
        if counted_by_none([row.counts]) {
            left_out.push(&row.key);
        } else {
            text.push_str(&report_row_text(row));
        }
    }
    text.push_str(&left_out_text(left_out));
    text
}

fn report_row_text(row: &Measurement) -> String {
    format!("{}: {}\n", row.key, figure_text(row))
}

/// The figure of a measurement with its counts, as `report` prints it after
/// the metric.
fn figure_text(row: &Measurement) -> String {
    match row.figure {
        Figure::Rate {
            estimate,
            baseline,
            standing,
        } => format!(
            "{}/{}  rate {}  95% {}  baseline {:.3}: {}  ({})",
            estimate.good,
            estimate.total,
            number(estimate.rate),
            interval_text(estimate.interval),
            baseline.get(),
            standing_text(standing),
            counts_text(row.counts),
        ),
        Figure::Value(summary) => {
            let share = summary
                .largest_tenth_share
                .map_or_else(String::new, |share| {
                    format!("  share of the largest tenth {share:.3}")
                });
            format!(
                "n {}  median {}  max {}  sum {}  mean {}  p90 {}{share}  ({})",
                summary.count,
                amount(summary.median),
                amount(summary.max),
                amount(summary.sum),
                amount(summary.mean),
                amount(summary.p90),
                counts_text(row.counts),
            )
        }
    }
}

/// The heading of `report --by`: the key, that the groups were split after
/// the fact, and the folding.
fn by_heading_text(report: &ByReport) -> String {
    let folded = if report.min_units > 1 {
        format!(
            "; values of fewer than {} units are folded into one row",
            report.min_units
        )
    } else {
        String::new()
    };
    format!(
        "by {} ({}){folded}\n",
        report.key,
        kind_text(&CompareKind::AfterTheFact)
    )
}

/// The rows of `report --by` a metric at a time, each metric's rows in the
/// order of the groups ([`ByReport::rows`]).
fn by_metric(report: &ByReport) -> Vec<&[ByRow]> {
    if report.groups.is_empty() {
        return Vec::new();
    }
    report.rows.chunks(report.groups.len()).collect()
}

/// Whether no group of a metric of `report --by` has a counted unit.
fn by_counted_by_none(rows: &[ByRow]) -> bool {
    counted_by_none(rows.iter().map(|row| row.measurement.counts))
}

/// The metrics of `report --by` that [`counted_by_none`] leaves out.
fn by_left_out<'a>(metrics: &[&'a [ByRow]]) -> Vec<&'a SeriesKey> {
    metrics
        .iter()
        .copied()
        .filter(|rows| by_counted_by_none(rows))
        .filter_map(<[ByRow]>::first)
        .map(|row| &row.measurement.key)
        .collect()
}

/// A report by a key as text: one line a metric and group, every group of a
/// metric together.
#[must_use]
pub fn report_by_text(report: &ByReport) -> String {
    let mut text = header(&report.slice, &report.input);
    text.push_str(&unheld_text(&report.unheld));
    text.push_str(&by_heading_text(report));
    if report.rows.is_empty() {
        text.push_str("no metric is defined\n");
    }
    let metrics = by_metric(report);
    for rows in metrics.iter().filter(|rows| !by_counted_by_none(rows)) {
        for row in *rows {
            text.push_str(&format!(
                "{}, {}: {}\n",
                row.measurement.key,
                row.group.heading(report.key.as_str()),
                figure_text(&row.measurement)
            ));
        }
    }
    text.push_str(&left_out_text(by_left_out(&metrics)));
    text
}

/// The figures of a row of `report --by --compact`, as the long form prints
/// them: a rate's good/total, rate and interval; a value's count, median,
/// 90th percentile and sum.
fn compact_cells(figure: &Figure) -> Vec<String> {
    match figure {
        Figure::Rate { estimate, .. } => vec![
            format!("{}/{}", estimate.good, estimate.total),
            number(estimate.rate),
            interval_text(estimate.interval),
        ],
        Figure::Value(summary) => vec![
            summary.count.to_string(),
            amount(summary.median),
            amount(summary.p90),
            amount(summary.sum),
        ],
    }
}

/// The names of the columns [`compact_cells`] gives for a figure.
fn compact_columns(figure: &Figure) -> &'static [&'static str] {
    match figure {
        Figure::Rate { .. } => &["good/total", "rate", "95%"],
        Figure::Value(_) => &["n", "median", "p90", "sum"],
    }
}

/// Rows of cells as a table: each column as wide as its widest cell, two
/// spaces between columns, as [`methods_text`] aligns its list.
fn table_text(table: &[Vec<String>]) -> String {
    let columns = table.iter().map(Vec::len).max().unwrap_or(0);
    let widths: Vec<usize> = (0..columns)
        .map(|column| {
            table
                .iter()
                .filter_map(|row| row.get(column))
                .map(|cell| cell.chars().count())
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut text = String::new();
    for row in table {
        let cells: Vec<String> = row
            .iter()
            .zip(&widths)
            .map(|(cell, &width)| format!("{cell:<width$}"))
            .collect();
        text.push_str(cells.join("  ").trim_end());
        text.push('\n');
    }
    text
}

/// A report by a key in the compact form: the header and the heading of
/// the long form, then a table of one row a group, the metrics as columns
/// (a line of the metrics and a line of the names of their columns above
/// it), then a line of the counts of each metric over every group. Every
/// figure in it is printed as the long form prints it. A metric with no
/// counted unit in any group is left out as in the long form.
#[must_use]
pub fn report_by_compact_text(report: &ByReport) -> String {
    let mut text = header(&report.slice, &report.input);
    text.push_str(&unheld_text(&report.unheld));
    text.push_str(&by_heading_text(report));
    if report.rows.is_empty() {
        text.push_str("no metric is defined\n");
    }
    let metrics = by_metric(report);
    let shown: Vec<&[ByRow]> = metrics
        .iter()
        .copied()
        .filter(|rows| !by_counted_by_none(rows))
        .collect();
    if !shown.is_empty() {
        let mut names = vec![String::new()];
        let mut columns = vec![String::new()];
        for first in shown.iter().filter_map(|rows| rows.first()) {
            for (index, column) in compact_columns(&first.measurement.figure)
                .iter()
                .enumerate()
            {
                names.push(if index == 0 {
                    first.measurement.key.to_string()
                } else {
                    String::new()
                });
                columns.push((*column).to_owned());
            }
        }
        let mut table = vec![names, columns];
        for (index, group) in report.groups.iter().enumerate() {
            let mut cells = vec![group.heading(report.key.as_str())];
            for row in shown.iter().filter_map(|rows| rows.get(index)) {
                cells.extend(compact_cells(&row.measurement.figure));
            }
            table.push(cells);
        }
        text.push_str(&table_text(&table));
        let counts: Vec<String> = shown
            .iter()
            .filter_map(|rows| {
                let first = rows.first()?;
                let counts = rows
                    .iter()
                    .fold(Counts::default(), |sum, row| sum + row.measurement.counts);
                Some(format!("{} {}", first.measurement.key, counts_text(counts)))
            })
            .collect();
        text.push_str(&format!("over every group: {}\n", counts.join("; ")));
    }
    text.push_str(&left_out_text(by_left_out(&metrics)));
    text
}

fn point_text(point: &SignalPoint) -> String {
    format!(
        "point {} looked at (unit {}, {})",
        point.number,
        point.unit,
        time::format(point.at)
    )
}

fn too_short_text(have: usize, need: usize) -> String {
    format!("too short to chart: it has {have} points and needs {need}")
}

/// The state of a chart whose reference holds too few points, with how to
/// change it where the chart came from.
fn reference_too_short_text(have: usize, need: usize, origin: ChartOrigin) -> String {
    format!(
        "the reference period holds {have} points and needs {need}; {}",
        origin.change(REFERENCE_SETTINGS)
    )
}

fn design_text(design: &CusumDesign) -> String {
    format!(
        "p0 {:.3}, p1 {:.3}, k {:.4} (used {:.4}), h {:.3}, average run to a false signal {:.1} (target {:.1})",
        design.p0,
        design.p1,
        design.k,
        design.k_used,
        design.h,
        design.arl0_reached,
        design.arl0_target
    )
}

/// The limits of an XmR chart. On the log scale the limit of the range is a
/// factor between two values that follow each other, and is printed as one
/// (`×3.000`); on the linear scale it is an amount of the value.
fn limits_text(limits: &XmrLimits, scale: Scale) -> String {
    let held = if limits.lower_held_at_zero {
        " (held at 0: a value cannot be negative)"
    } else {
        ""
    };
    let factor = match scale {
        Scale::Linear => "",
        Scale::Log => "×",
    };
    format!(
        "centre {}, limits {}{held} to {}, limit of the range {factor}{}",
        amount_text(limits.centre),
        amount_text(limits.lower),
        amount_text(limits.upper),
        amount_text(limits.range_upper)
    )
}

/// The scale of an XmR chart in words, with what was left out.
fn scale_text(chart: &ValueChart) -> String {
    match chart.scale {
        Scale::Linear => String::new(),
        Scale::Log => format!(
            " on the log scale (limits given back on the values' own scale; {} values of 0 left out)",
            chart.left_out_at_zero
        ),
    }
}

/// How a rate chart names its end state in a signal.
const RATE_AT_END: &str = "in a signal";
/// How a value chart names its end state in a signal, in its own words: a
/// point to look at, never a signal.
const VALUE_AT_END: &str = "a point to look at";

/// The line of the signals of a chart that goes on after each: how many,
/// the latest, and the state at the end in the chart's own words
/// (`in_signal`, with `rule_text` for the rule); a rate chart in control at
/// the end adds its statistic there (`end_statistic`).
fn signals_text<R: Copy>(
    signals: &Signals<R>,
    rule_text: fn(R) -> &'static str,
    in_signal: &str,
    end_statistic: Option<f64>,
    point: fn(&SignalPoint) -> String,
) -> String {
    let latest = signals.latest.as_ref().map_or_else(String::new, |raised| {
        format!(", latest at {}", point(&raised.point))
    });
    let at_end = match (&signals.at_end, end_statistic) {
        (AtEnd::InControl, None) => "in control".to_owned(),
        (AtEnd::InControl, Some(statistic)) => format!("in control, statistic {statistic:.3}"),
        (AtEnd::InSignal(raised), _) => format!(
            "{in_signal} at {}: {}",
            point(&raised.point),
            rule_text(raised.rule)
        ),
    };
    format!(
        "\n    signals: {}{latest}; at the end: {at_end}",
        signals.count
    )
}

/// A span of time: `from <first> to <last>`.
fn range_text(range: TimeRange) -> String {
    format!(
        "from {} to {}",
        time::format(range.first()),
        time::format(range.last())
    )
}

/// The default baseline as it was fitted, when it was shortened to half the
/// series (and not refused); `None` otherwise.
fn shortened(fitted: Option<DefaultBaseline>) -> Option<DefaultBaseline> {
    fitted.filter(|fitted| fitted.shortened() && !fitted.refused())
}

/// How the count of a default baseline was chosen, in words after its
/// count: ` (a tenth of the series)`; nothing for a baseline the user gave.
fn chosen_text(fitted: Option<DefaultBaseline>) -> String {
    fitted.map_or_else(String::new, |fitted| {
        let how = match fitted.chosen() {
            Chosen::Tenth => "a tenth of the series".to_owned(),
            Chosen::Least => format!("a tenth of the series, at least {}", fitted.count()),
            Chosen::Most => format!("a tenth of the series, at most {}", fitted.count()),
            Chosen::Fixed => "the default".to_owned(),
        };
        format!(" ({how})")
    })
}

/// The line of the baseline of a chart: the window it covers (with how a
/// default count was chosen) and the centre it gave, and, for a default
/// baseline shortened to half the series, by how much, why, and how to fix
/// it; then, for a default baseline of a CUSUM far from the rest of the
/// series, a line that says so (`rate_of` names the rate) and how to give a
/// baseline. How to fix it is named where the chart came from.
fn baseline_text(
    (points, noun): (usize, &str),
    range: Option<TimeRange>,
    centre: &str,
    fitted: Option<DefaultBaseline>,
    origin: ChartOrigin,
    rate_of: &str,
) -> String {
    let chosen = chosen_text(fitted);
    let window = match range {
        Some(range) => format!("{points} {noun}{chosen}, {}", range_text(range)),
        None => format!("no {noun}{chosen}"),
    };
    let give = origin.name(Setting::Baseline);
    let note = shortened(fitted).map_or_else(String::new, |fitted| {
        format!(
            "; shortened from {} to {}: the series has {} {noun}; fix it with {give}",
            fitted.count(),
            fitted.used(),
            fitted.series()
        )
    });
    let far = fitted
        .and_then(|fitted| fitted.far())
        .map_or_else(String::new, |far| {
            format!(
                "\n    the default baseline is far from the rest of the series: the {rate_of} after it, {:.3}, lies outside the 99% interval of the baseline's, [{:.3}, {:.3}]; give a baseline with {give}",
                far.rest(),
                far.interval().lower,
                far.interval().upper
            )
        });
    format!("\n    baseline: {window}; centre {centre}{note}{far}")
}

/// What a default baseline adds to the state of a chart too short for it:
/// the floor half the series did not reach, and how to give a baseline
/// where the chart came from.
fn refused_text(fitted: Option<DefaultBaseline>, noun: &str, origin: ChartOrigin) -> String {
    match fitted {
        Some(fitted) if fitted.refused() => format!(
            "; the default baseline is half the series and needs at least {} {noun}: give one with {}",
            fitted.floor(),
            origin.name(Setting::Baseline)
        ),
        _ => String::new(),
    }
}

/// The line of the count of signals read against chance.
fn chance_text(false_signals: &FalseSignals) -> String {
    format!(
        "\n    false signals expected by chance at the average run length reached: {:.3} in {} points looked at, at most {} at 99%; {} counted: {}",
        false_signals.expected(),
        false_signals.points(),
        false_signals.at_most(),
        false_signals.count(),
        chance_words(false_signals.reading())
    )
}

/// The line of one side's design and statistic. The upper side keeps the
/// wording of a chart that watched one side only.
fn side_text(side: &SideChart) -> String {
    let name = match side.design.side {
        Side::Upper => "Bernoulli CUSUM of the rate of failure",
        Side::Lower => "lower Bernoulli CUSUM (a fall of the rate of failure, p1 below p0)",
    };
    format!(
        "\n    {name}: {}; statistic {:.3}",
        design_text(&side.design),
        side.statistic
    )
}

/// The line of a side's own signals, for a chart that watches both.
fn side_signals_text(side: &SideChart) -> String {
    let signals = side.signals.as_ref().map_or(0, |signals| signals.count);
    let end = side.end_statistic.map_or_else(String::new, |statistic| {
        format!(", statistic at the end {statistic:.3}")
    });
    let chance = side
        .false_signals
        .as_ref()
        .map_or_else(String::new, |found| {
            format!(
                ", {:.3} expected by chance (at most {}): {}",
                found.expected(),
                found.at_most(),
                chance_words(found.reading())
            )
        });
    format!(
        "\n    {} side: signals {signals}{end}{chance}",
        side.design.side.name()
    )
}

fn rate_chart_text(chart: &RateChart, origin: ChartOrigin) -> String {
    let state = match chart.state() {
        RateState::InControl => format!(
            "in control. Nothing calls for action. ({} points looked at after a reference of {})",
            chart.looked_at(),
            chart.reference_points()
        ),
        RateState::Signal { point, rule } => {
            format!("SIGNAL at {}: {}", point_text(point), rule.words())
        }
        RateState::TooShort { have, need } => format!(
            "{}{}",
            too_short_text(*have, *need),
            refused_text(chart.default_baseline(), "points", origin)
        ),
        RateState::ReferenceTooShort { have, need } => {
            reference_too_short_text(*have, *need, origin)
        }
    };
    let mut text = state;
    let mut end_statistic = None;
    if let Some(sides) = chart.sides() {
        for (_, side) in sides.sides() {
            text.push_str(&side_text(side));
        }
        match sides {
            Watch::Both { upper, lower } => {
                if upper.signals.is_some() {
                    text.push_str(&side_signals_text(upper));
                    text.push_str(&side_signals_text(lower));
                }
            }
            Watch::Upper(side) | Watch::Lower(side) => end_statistic = side.end_statistic,
        }
        let p0 = sides.first().design.p0;
        text.push_str(&baseline_text(
            (chart.reference_points(), "points"),
            chart.reference_range(),
            &format!("p0 {p0:.3} (the rate of failure)"),
            chart.default_baseline(),
            origin,
            "rate of failure",
        ));
    }
    if let Some(false_signals) = chart.false_signals() {
        text.push_str(&chance_text(false_signals));
    }
    match chart.signals() {
        Some(signals) => format!(
            "{text}{}",
            signals_text(
                signals,
                RateRule::words,
                RATE_AT_END,
                end_statistic,
                point_text
            )
        ),
        None => text,
    }
}

/// A point of a p chart: a period.
fn period_point_text(point: &SignalPoint) -> String {
    format!(
        "period {} looked at (its last unit {}, {})",
        point.number,
        point.unit,
        time::format(point.at)
    )
}

fn standing_words(standing: PeriodStanding) -> &'static str {
    match standing {
        PeriodStanding::Reference => "reference",
        PeriodStanding::NotJudged => "not judged (too few units)",
        PeriodStanding::Within => "within",
        PeriodStanding::Above => "SIGNAL above its upper limit",
        PeriodStanding::Below => "SIGNAL below its lower limit",
    }
}

fn period_row_text(row: &PeriodRow) -> String {
    let limits = row.limits.map_or_else(
        || "limits -".to_owned(),
        |limits| format!("limits [{:.3}, {:.3}]", limits.lower(), limits.upper()),
    );
    format!(
        "\n    {}: {}/{}  rate {:.3}  {limits}: {}",
        row.key,
        row.good,
        row.units,
        row.rate(),
        standing_words(row.standing)
    )
}

/// The rule of the limits of a p chart, as the line of its period says it:
/// that of the limits used, or, while none were used (the chart has no
/// centre), that of the limits asked for; `auto` then says that the limits
/// are chosen once the reference is drawn.
fn period_limits_rule(used: Option<&LimitsUsed>, asked: LimitsChoice) -> String {
    const LANEY: &str =
        "Laney's p′ limits of a period of n units p ± 3 s sqrt(p (1 - p) / n), clipped to [0, 1]";
    const BINOMIAL: &str =
        "limits of a period of n units p ± 3 sqrt(p (1 - p) / n), clipped to [0, 1]";
    match used.map(LimitsUsed::spread) {
        Some(Spread::Laney { .. }) => LANEY.to_owned(),
        Some(Spread::Binomial) => BINOMIAL.to_owned(),
        None => match asked {
            LimitsChoice::Laney => LANEY.to_owned(),
            LimitsChoice::Binomial => BINOMIAL.to_owned(),
            LimitsChoice::Auto => format!(
                "limits chosen by auto once the reference is drawn (laney from {LANEY_AUTO_PERIODS} judged reference periods, binomial below)"
            ),
        },
    }
}

/// The line of the limits a p chart took: the scale of Laney's limits, why
/// auto chose, or that binomial limits were asked for; each with the count
/// of judged reference periods the JSON gives.
fn limits_used_text(used: Option<&LimitsUsed>) -> String {
    let Some(used) = used else {
        return String::new();
    };
    let auto = used.asked() == LimitsChoice::Auto;
    match used.spread() {
        Spread::Laney { scale } => {
            let why = if auto {
                format!(
                    "; chosen by auto: the reference holds {} judged periods, {LANEY_AUTO_PERIODS} or more",
                    used.judged()
                )
            } else {
                String::new()
            };
            format!(
                "\n    limits: laney, scale s {scale:.3} from {} judged reference periods{why}",
                used.judged()
            )
        }
        Spread::Binomial if auto => format!(
            "\n    limits: binomial, chosen by auto: the reference holds {} judged periods, and laney takes {LANEY_AUTO_PERIODS} or more",
            used.judged()
        ),
        Spread::Binomial => format!(
            "\n    limits: binomial, asked; {} judged reference periods",
            used.judged()
        ),
    }
}

fn period_chart_text(chart: &PChart, origin: ChartOrigin) -> String {
    let period = chart.spec.period().name();
    let state = match &chart.state {
        RateState::InControl => format!(
            "in control. Nothing calls for action. ({} periods looked at after a reference of {})",
            chart.looked_at, chart.reference_periods
        ),
        RateState::Signal { point, rule } => {
            format!("SIGNAL at {}: {}", period_point_text(point), rule.words())
        }
        RateState::TooShort { have, need } => format!(
            "too short to chart: it has {have} periods and needs {need}{}",
            refused_text(chart.default_baseline, "periods", origin)
        ),
        RateState::ReferenceTooShort { have, need } => format!(
            "the reference periods hold {have} units and need {need}; {}",
            origin.change(PERIOD_REFERENCE_SETTINGS)
        ),
    };
    let used = chart.limits_used.as_ref();
    let mut text = format!(
        "{state}\n    p chart of the share judged good by {period} (read at {}): {}; a period of fewer than {} units is not judged{}",
        chart.offset,
        period_limits_rule(used, chart.spec.limits()),
        chart.spec.min_units(),
        limits_used_text(used)
    );
    let centre = chart.centre.map_or_else(
        || "-".to_owned(),
        |centre| format!("{centre:.3} (the share judged good)"),
    );
    text.push_str(&baseline_text(
        (chart.reference_periods, "periods"),
        chart.reference_range,
        &format!("{centre}, over {} units", chart.reference_units),
        chart.default_baseline,
        origin,
        "share judged good",
    ));
    for row in &chart.rows {
        text.push_str(&period_row_text(row));
    }
    match &chart.signals {
        Some(signals) => format!(
            "{text}{}",
            signals_text(
                signals,
                RateRule::words,
                RATE_AT_END,
                None,
                period_point_text
            )
        ),
        None => text,
    }
}

fn value_chart_text(chart: &ValueChart, origin: ChartOrigin) -> String {
    let state = match &chart.state {
        ValueState::InControl => format!(
            "in control. Nothing calls for action. ({} points looked at after a reference of {})",
            chart.looked_at, chart.reference_points
        ),
        ValueState::LookAt { point, rule } => format!(
            "a point to look at, not a call to act: {}: {}",
            point_text(point),
            rule.words()
        ),
        ValueState::TooShort { have, need } => format!(
            "{}{}",
            too_short_text(*have, *need),
            refused_text(chart.default_baseline, "points", origin)
        ),
        ValueState::ReferenceTooShort { have, need } => {
            reference_too_short_text(*have, *need, origin)
        }
    };
    let text = match &chart.limits {
        Some(limits) => format!(
            "{state}\n    XmR{}: {}{}",
            scale_text(chart),
            limits_text(limits, chart.scale),
            baseline_text(
                (chart.reference_points, "points"),
                chart.reference_range,
                &amount_text(limits.centre),
                chart.default_baseline,
                origin,
                "mean",
            )
        ),
        None => state,
    };
    match &chart.signals {
        Some(signals) => format!(
            "{text}{}",
            signals_text(signals, ValueRule::words, VALUE_AT_END, None, point_text)
        ),
        None => text,
    }
}

/// An event in words: its name, its moment, and its scope and note when it
/// has them.
fn event_text(event: &Event) -> String {
    let mut text = format!("{} ({}", event.name, time::format(event.at));
    if let Some(scope) = &event.scope {
        text.push_str(&format!(", only {scope}"));
    }
    if let Some(note) = &event.note {
        text.push_str(&format!(": {note}"));
    }
    text.push(')');
    text
}

/// A list of events on one line, or `none`.
fn events_text(events: &[Event]) -> String {
    if events.is_empty() {
        return "none".to_owned();
    }
    events.iter().map(event_text).collect::<Vec<_>>().join("; ")
}

/// The lines of the events of a chart: those in its series and, when it
/// signalled, those before its first signal.
fn row_events_text(row: &Drawn, events: &RowEvents, distance: Distance) -> String {
    let mut text = format!(
        "    events in the series: {}\n",
        events_text(&events.in_series)
    );
    // A value chart names its signals points to look at, here too.
    let first = match &row.chart {
        Ok(Chart::Rate(chart)) if matches!(chart.state(), RateState::Signal { .. }) => {
            Some("signal")
        }
        Ok(Chart::Period(PChart {
            state: RateState::Signal { .. },
            ..
        })) => Some("signal"),
        Ok(Chart::Value(ValueChart {
            state: ValueState::LookAt { .. },
            ..
        })) => Some("point to look at"),
        _ => None,
    };
    if let Some(first) = first {
        text.push_str(&format!(
            "    events within {distance} before the first {first}: {}\n",
            events_text(&events.before_first)
        ));
    }
    text
}

fn chart_row_text(row: &Drawn) -> String {
    let body = match &row.chart {
        Ok(Chart::Rate(chart)) => rate_chart_text(chart, row.origin),
        Ok(Chart::Period(chart)) => period_chart_text(chart, row.origin),
        Ok(Chart::Value(chart)) => value_chart_text(chart, row.origin),
        Err(error) => format!("cannot be charted: {}", error.words(row.origin)),
    };
    format!("{}: {body}\n    ({})\n", row.key, counts_text(row.counts))
}

/// The words a chart names its signals with: a rate's `signal`, a value's
/// `point to look at` (never a signal), one and many.
const RATE_WORDS: (&str, &str) = ("signal", "signals");
const VALUE_WORDS: (&str, &str) = ("point to look at", "points to look at");

/// The events listed under one signal or episode of a listing: within the
/// distance before it.
type Beside<'a> = Option<(&'a [Vec<Event>], Distance)>;

/// The line of the events before one signal or episode of a listing, or
/// nothing when no events were given.
fn beside_text(beside: Beside<'_>, index: usize) -> String {
    match beside {
        Some((lists, distance)) => {
            let found = lists.get(index).map_or(&[][..], Vec::as_slice);
            format!(
                "      events within {distance} before it: {}\n",
                events_text(found)
            )
        }
        None => String::new(),
    }
}

/// How a listing names its points and its signals.
struct ListingWords {
    /// One signal and many: `signal`/`signals`, or `point to look at`.
    names: (&'static str, &'static str),
    /// A point of the chart: a point looked at, or a period.
    point: fn(&SignalPoint) -> String,
    /// What lies between two signals: `points` or `periods`.
    between: &'static str,
}

/// The list of a chart's signals, one a line, then its episodes, one a
/// line, in the chart's own words, each with the events before it when
/// events were given.
fn listing_text<R: Copy>(
    signals: &Signals<R>,
    episodes: &[Episode<R>],
    gap: usize,
    rule_text: fn(R) -> &'static str,
    words: &ListingWords,
    (before_signals, before_episodes): (Beside<'_>, Beside<'_>),
) -> String {
    let (one, many) = words.names;
    let mut text = String::new();
    for (index, raised) in signals.list.iter().enumerate() {
        text.push_str(&format!(
            "    {one} {}: {}: {}\n",
            index + 1,
            (words.point)(&raised.point),
            rule_text(raised.rule)
        ));
        text.push_str(&beside_text(before_signals, index));
    }
    text.push_str(&format!(
        "    episodes of {many} fewer than {gap} {} apart: {}\n",
        words.between,
        episodes.len()
    ));
    for (index, episode) in episodes.iter().enumerate() {
        text.push_str(&format!(
            "    episode {}: from {} to {}, {} {many}\n",
            index + 1,
            (words.point)(&episode.first.point),
            (words.point)(&episode.last.point),
            episode.count
        ));
        text.push_str(&beside_text(before_episodes, index));
    }
    text
}

const RATE_LISTING: ListingWords = ListingWords {
    names: RATE_WORDS,
    point: point_text,
    between: "points",
};
const PERIOD_LISTING: ListingWords = ListingWords {
    names: RATE_WORDS,
    point: period_point_text,
    between: "periods",
};
const VALUE_LISTING: ListingWords = ListingWords {
    names: VALUE_WORDS,
    point: point_text,
    between: "points",
};

/// The listing of one row, when its chart was drawn.
fn row_listing_text(
    row: &Drawn,
    episodes: Option<&Episodes>,
    gap: usize,
    events: Option<(&RowEvents, Distance)>,
) -> String {
    let beside = (
        events.map(|(found, distance)| (found.before_signals.as_slice(), distance)),
        events.map(|(found, distance)| (found.before_episodes.as_slice(), distance)),
    );
    match (&row.chart, episodes) {
        (Ok(Chart::Rate(chart)), Some(Episodes::Rate(found))) => {
            chart.signals().map_or_else(String::new, |signals| {
                listing_text(signals, found, gap, RateRule::words, &RATE_LISTING, beside)
            })
        }
        (Ok(Chart::Period(chart)), Some(Episodes::Rate(found))) => {
            chart.signals.as_ref().map_or_else(String::new, |signals| {
                listing_text(
                    signals,
                    found,
                    gap,
                    RateRule::words,
                    &PERIOD_LISTING,
                    beside,
                )
            })
        }
        (Ok(Chart::Value(chart)), Some(Episodes::Value(found))) => {
            chart.signals.as_ref().map_or_else(String::new, |signals| {
                listing_text(
                    signals,
                    found,
                    gap,
                    ValueRule::words,
                    &VALUE_LISTING,
                    beside,
                )
            })
        }
        _ => String::new(),
    }
}

/// A chart report as text. Every chart has a line of its own with its state.
/// With the listing (`--signals`), each drawn chart is followed by every
/// signal and its episodes. With events (`--events`), each chart is
/// followed by the events in its series and those before its first signal,
/// and each signal and episode of the listing by the events before it.
#[must_use]
pub fn chart_text(report: &ChartReport) -> String {
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no chart is defined\n");
    }
    for (index, row) in report.rows.iter().enumerate() {
        text.push_str(&chart_row_text(row));
        let events = report
            .events
            .as_ref()
            .and_then(|events| events.rows.get(index).map(|found| (found, events.distance)));
        if let Some((found, distance)) = events {
            text.push_str(&row_events_text(row, found, distance));
        }
        if let Some(listing) = &report.listing {
            let episodes = listing.episodes.get(index).and_then(Option::as_ref);
            text.push_str(&row_listing_text(row, episodes, listing.gap, events));
        }
    }
    text
}

fn kind_text(kind: &CompareKind) -> &'static str {
    match kind {
        CompareKind::Experiment { .. } => "groups assigned by the experiment",
        CompareKind::ApartInTime { .. } => {
            "the groups of the experiment do not overlap in time: read as groups split after the fact"
        }
        CompareKind::AfterTheFact => {
            "groups split after the fact: a difference here says nothing about cause"
        }
    }
}

/// The lines of the cost of a comparison: the ratio of the medians, the
/// change of the mean, the units each rests on, the units left out for want
/// of the cost, and what the rule of the units left out says.
fn cost_lines_text(comparison: &Comparison, reference: &str, other: &str) -> String {
    let mut text = String::new();
    if let Some(ratio) = comparison.cost_ratio() {
        text.push_str(&format!(
            "    median cost ({other} / {reference}): {ratio:.3}\n"
        ));
    }
    if let Some(change) = comparison.cost_mean_change() {
        text.push_str(&format!(
            "    change of the mean cost ({other} against {reference}): {}\n",
            scalar_text(change, Unit::Percent)
        ));
    }
    if let Some((reference_units, other_units)) = comparison.cost_units() {
        let group = |name: &str, units: CostUnits| {
            format!(
                "{name} {} of {} judged and {} carrying the cost",
                units.with_both, units.judged, units.carrying
            )
        };
        text.push_str(&format!(
            "    cost over the units with both a verdict and the cost: {}; {}\n",
            group(reference, reference_units),
            group(other, other_units)
        ));
        let left = |name: &str, units: CostUnits| {
            format!(
                "{name} {} units, {} of them bad",
                units.left_out, units.left_out_bad
            )
        };
        text.push_str(&format!(
            "    units judged left out for want of the cost: {}; {}\n",
            left(reference, reference_units),
            left(other, other_units)
        ));
    }
    if let Some((reference_problem, other_problem)) = comparison.cost_problems() {
        for (name, problem) in [(reference, reference_problem), (other, other_problem)] {
            if let Some(problem) = problem {
                text.push_str(&format!(
                    "    the change of the cost does not stand for the group: {}\n",
                    problem.words(name)
                ));
            }
        }
    }
    text
}

fn outcome_text(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Effect => "an effect: the rate of the other group is above the reference group's",
        Outcome::NoEffect => "no effect shown: the interval of the difference holds 0",
        Outcome::Opposite => {
            "an effect the other way: the rate of the other group is below the reference group's"
        }
    }
}

fn group_text(name: &str, estimate: &RateEstimate) -> String {
    format!(
        "    {name}: {}/{}  rate {}  95% {}\n",
        estimate.good,
        estimate.total,
        number(estimate.rate),
        interval_text(estimate.interval)
    )
}

fn compare_row_text(row: &CompareRow) -> String {
    let title = match &row.kind {
        CompareKind::Experiment { name, .. } | CompareKind::ApartInTime { name, .. } => {
            format!("experiment {name}")
        }
        CompareKind::AfterTheFact => "comparison".to_owned(),
    };
    let mut text = format!(
        "{title} on {}, by {}: {} against {} ({})\n",
        row.comparison.key(),
        row.split.condition,
        row.split.other,
        row.split.reference,
        kind_text(&row.kind)
    );
    text.push_str(&group_text(
        &row.split.reference,
        row.comparison.reference(),
    ));
    text.push_str(&group_text(&row.split.other, row.comparison.other()));
    match row.comparison.difference() {
        Some(difference) => text.push_str(&format!(
            "    difference ({} - {}): {:+.3}  95% [{:+.3}, {:+.3}]\n",
            row.split.other,
            row.split.reference,
            difference.value,
            difference.lower,
            difference.upper
        )),
        None => text.push_str("    difference: -  (a group has nothing counted)\n"),
    }
    text.push_str(&cost_lines_text(
        &row.comparison,
        &row.split.reference,
        &row.split.other,
    ));
    match &row.kind {
        CompareKind::Experiment {
            state:
                ExperimentState::Collecting {
                    missing_reference,
                    missing_other,
                },
            ..
        } => text.push_str(&format!(
            "    no verdict yet: {} needs {missing_reference} more, {} needs {missing_other} more\n",
            row.split.reference, row.split.other
        )),
        CompareKind::Experiment {
            state: ExperimentState::Judged(outcome),
            ..
        } => {
            text.push_str(&format!("    verdict: {}\n", outcome_text(*outcome)));
        }
        CompareKind::ApartInTime {
            reference, other, ..
        } => {
            text.push_str(&format!(
                "    {}: {}; {}: {}\n    note: {APART_IN_TIME}\n",
                row.split.reference,
                range_text(*reference),
                row.split.other,
                range_text(*other)
            ));
        }
        CompareKind::AfterTheFact => {}
    }
    text
}

/// The heading of a before/after reading: the moment, what it is, and that
/// the records were split after the fact.
fn split_point_text(point: &SplitPoint) -> String {
    match point {
        SplitPoint::Event(event) => format!("the event {}", event_text(event)),
        SplitPoint::Moment(at) => format!("the moment {}", time::format(*at)),
    }
}

/// The words every before/after reading carries.
const BEFORE_AFTER: &str = "records split after the fact at a moment, not an experiment: a difference here says nothing about cause";

fn before_after_row_text(row: &BeforeAfterRow) -> String {
    let at = time::format(row.point.at());
    let window = |range: Option<TimeRange>| range.map_or_else(|| "no unit".to_owned(), range_text);
    let mut text = format!(
        "before/after {} on {}: the units from {at} on against the units before it ({BEFORE_AFTER})\n",
        split_point_text(&row.point),
        row.comparison.key()
    );
    let before = row.comparison.reference();
    let after = row.comparison.other();
    text.push_str(group_text("before", before).trim_end());
    text.push_str(&format!(
        "  ({} units, {})\n",
        before.total,
        window(row.before)
    ));
    text.push_str(group_text("from it on", after).trim_end());
    text.push_str(&format!(
        "  ({} units, {})\n",
        after.total,
        window(row.after)
    ));
    match row.comparison.difference() {
        Some(difference) => text.push_str(&format!(
            "    difference (from it on - before): {:+.3}  95% [{:+.3}, {:+.3}]\n",
            difference.value, difference.lower, difference.upper
        )),
        None => text.push_str("    difference: -  (a side has nothing counted)\n"),
    }
    text.push_str(&cost_lines_text(&row.comparison, "before", "from it on"));
    text
}

/// A before/after report as text: one reading a moment, each saying that
/// the records were split after the fact, with the units and the time each
/// side covers.
#[must_use]
pub fn before_after_text(report: &BeforeAfterReport) -> String {
    let mut text = header(&report.slice, &report.input);
    for row in &report.rows {
        text.push_str(&before_after_row_text(row));
    }
    text
}

/// A compare report as text.
#[must_use]
pub fn compare_text(report: &CompareReport) -> String {
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no experiment is defined\n");
    }
    for row in &report.rows {
        text.push_str(&compare_row_text(row));
    }
    text
}

/// The most decimals a ratio near 1 is printed with.
const MAX_RATIO_DECIMALS: usize = 12;

/// A ratio: the decimals of [`Unit::Ratio`], unless that prints it as 1 for
/// a ratio that is not exactly 1; then the fewest decimals, up to
/// [`MAX_RATIO_DECIMALS`], that show which side of 1 it is on, and the
/// number as it is when even those do not.
fn ratio_text(value: f64) -> String {
    let decimals = Unit::Ratio.decimals();
    let plain = format!("{value:.decimals$}");
    if plain.trim_end_matches('0') != "1." || value == 1.0 {
        return plain;
    }
    (decimals + 1..=MAX_RATIO_DECIMALS)
        .map(|decimals| format!("{value:.decimals$}"))
        .find(|text| text.trim_end_matches('0') != "1.")
        .unwrap_or_else(|| format!("{value}"))
}

/// A number by its unit, with the decimals of [`Unit::decimals`].
fn scalar_text(value: f64, unit: Unit) -> String {
    let decimals = unit.decimals();
    match unit {
        Unit::Ratio => ratio_text(value),
        Unit::Proportion | Unit::Number | Unit::Probability => format!("{value:.decimals$}"),
        Unit::Points => format!("{value:+.decimals$}pt"),
        Unit::Percent => format!("{value:+.decimals$}%"),
    }
}

fn level_text(level: f64) -> String {
    let percent = level * 100.0;
    if (percent - percent.round()).abs() < 1e-9 {
        format!("{percent:.0}%")
    } else {
        format!("{percent:.1}%")
    }
}

fn quantity_text(quantity: &Quantity) -> String {
    match quantity {
        Quantity::Count(count) => count.to_string(),
        Quantity::Fraction { part, whole } => format!("{part}/{whole}"),
        Quantity::Scalar { value, unit } => scalar_text(*value, *unit),
        Quantity::Interval {
            lower,
            upper,
            level,
            unit,
        } => format!(
            "{} [{}, {}]",
            level_text(*level),
            scalar_text(*lower, *unit),
            scalar_text(*upper, *unit)
        ),
        Quantity::Point { number, unit, at } => format!(
            "point {number} looked at (unit {unit}, {})",
            time::format(*at)
        ),
        Quantity::Text(text) => text.clone(),
        Quantity::Missing(why) => format!("- ({why})"),
    }
}

fn figures_text(figures: &[Labelled], indent: &str) -> String {
    let mut text = String::new();
    for figure in figures {
        text.push_str(&format!(
            "{indent}{}: {}\n",
            figure.label,
            quantity_text(&figure.quantity)
        ));
    }
    text
}

fn finding_state_text(finding: &Finding) -> Option<String> {
    match (finding.evidence(), finding.conclusion()) {
        (Evidence::Unavailable(why), _) => Some(why.clone()),
        (Evidence::TooFew { have, need }, _) => Some(format!(
            "too few: {have} of the {need} needed; no conclusion"
        )),
        (Evidence::Unrepresentative(why), _) => {
            Some(format!("not representative: {why}; no conclusion"))
        }
        (Evidence::Enough, Some(conclusion)) => {
            Some(format!("{} ({})", conclusion.words, conclusion.code))
        }
        (Evidence::Enough, None) => None,
    }
}

/// What the units of a cell the lens never judges are, as the lines under
/// the counts of `analyse` and `agree`: how many of the units with no
/// judgement lie in such cells, each cell with its units, and, when they are
/// most of the units, that `--cell` narrows the reading. Nothing when there
/// is no such cell. `lens` says whose judgement is missing.
fn never_judged_text(never: &NeverJudged, lens: &str, counts: Counts) -> String {
    if never.is_empty() {
        return String::new();
    }
    let cells: Vec<String> = never
        .cells()
        .map(|(cell, units)| format!("{cell} {units}"))
        .collect();
    let mut text = format!(
        "    of the {} with no judgement, {} are units of a cell where {lens} judges no unit: {}\n",
        counts.no_judgement,
        never.units(),
        cells.join(", ")
    );
    if never.most_of(counts.selected) {
        text.push_str(
            "    most units of the slice are in such cells: give --cell to read the cell that is judged\n",
        );
    }
    text
}

/// Whose judgement is missing in the line of [`never_judged_text`], for a
/// row of `analyse`.
const THE_LENS: &str = "the lens of the metric";
/// The same for `agree`.
const ONE_OF_THE_LENSES: &str = "one of the two lenses";

/// A finding under its title: the title with the conclusion or why there
/// is none, the figures, the parts, the notes and the counts.
fn finding_text(title: &str, finding: &Finding, counts: Counts) -> String {
    let mut text = match finding_state_text(finding) {
        Some(state) => format!("{title}: {state}\n"),
        None => format!("{title}\n"),
    };
    text.push_str(&figures_text(finding.figures(), "    "));
    for part in finding.parts() {
        text.push_str(&format!("    {}:\n", part.heading));
        text.push_str(&figures_text(&part.figures, "        "));
    }
    for note in finding.notes() {
        text.push_str(&format!("    note: {note}\n"));
    }
    text.push_str(&format!("    ({})\n", counts_text(counts)));
    text
}

fn analysis_row_text(row: &AnalysisRow) -> String {
    let mut text = finding_text(&analysis_title(row), &row.finding, row.counts);
    text.push_str(&never_judged_text(&row.never_judged, THE_LENS, row.counts));
    text
}

/// The title of an agreement: its two lenses and its method.
fn agreement_title(report: &AgreementReport) -> String {
    format!(
        "lenses {} and {} {}",
        report.first,
        report.second,
        report.finding.method()
    )
}

/// An agreement report as text: the title with the state, the figures, the
/// parts (one a lens), the notes, and the counts (the units of the slice,
/// those both lenses judged as counted).
#[must_use]
pub fn agreement_text(report: &AgreementReport) -> String {
    let mut text = header(&report.slice, &report.input);
    text.push_str(&finding_text(
        &agreement_title(report),
        &report.finding,
        report.counts,
    ));
    text.push_str(&never_judged_text(
        &report.never_judged,
        ONE_OF_THE_LENSES,
        report.counts,
    ));
    text
}

/// Figures on one line, in their order: `label value, label value`.
fn compact_figures(figures: &[Labelled]) -> String {
    figures
        .iter()
        .map(|figure| format!("{} {}", figure.label, quantity_text(&figure.quantity)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// One analysis in the compact form: the title with the conclusion (or why
/// there is none) and the finding's own figures on one line; each part on a
/// line of its own with its figures; then the notes and the counts.
fn analysis_row_compact(row: &AnalysisRow) -> String {
    let finding = &row.finding;
    let mut line = analysis_title(row);
    let state = finding_state_text(finding);
    let figures = compact_figures(finding.figures());
    if let Some(state) = &state {
        line.push_str(&format!(": {state}"));
    }
    if !figures.is_empty() {
        line.push_str(if state.is_some() { "; " } else { ": " });
        line.push_str(&figures);
    }
    let mut text = format!("{line}\n");
    for part in finding.parts() {
        text.push_str(&format!(
            "    {}: {}\n",
            part.heading,
            compact_figures(&part.figures)
        ));
    }
    for note in finding.notes() {
        text.push_str(&format!("    note: {note}\n"));
    }
    text.push_str(&format!("    ({})\n", counts_text(row.counts)));
    text.push_str(&never_judged_text(&row.never_judged, THE_LENS, row.counts));
    text
}

/// An analysis report in the compact form: a finding's conclusion and its
/// own figures on one line, and each part on one line with its figures in
/// the order the method gives them. Built from the finding alone, as the
/// default text is, and carrying every figure the default text carries.
#[must_use]
pub fn analysis_compact_text(report: &AnalysisReport) -> String {
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no analysis is defined\n");
    }
    for row in &report.rows {
        text.push_str(&analysis_row_compact(row));
    }
    text
}

/// The title of an analysis: its series and method, the experiment, and the
/// groups with how they came to be.
fn analysis_title(row: &AnalysisRow) -> String {
    let finding = &row.finding;
    let mut title = format!("{} {}", row.key, finding.method());
    match &row.target {
        Target::Experiment(name) => title.push_str(&format!(" (experiment {name})")),
        Target::Metric(_) => {}
    }
    if let Some(groups) = &row.groups {
        let how = if groups.assigned {
            "groups assigned by the experiment"
        } else {
            "groups split after the fact"
        };
        title.push_str(&format!(
            ", by {}: {} against {} ({how})",
            groups.split.condition, groups.split.other, groups.split.reference
        ));
    }
    title
}

/// An analysis report as text: for each analysis, its series and method,
/// the conclusion or why there is none, the figures, the parts and the notes.
#[must_use]
pub fn analysis_text(report: &AnalysisReport) -> String {
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no analysis is defined\n");
    }
    for row in &report.rows {
        text.push_str(&analysis_row_text(row));
    }
    text
}

/// The methods an analysis can name, one a line: the name, what it reads and
/// what it answers.
#[must_use]
pub fn methods_text(methods: &[Method]) -> String {
    let shapes: Vec<String> = methods
        .iter()
        .map(|method| method.shape.to_string())
        .collect();
    let name_width = methods
        .iter()
        .map(|method| method.name.len())
        .max()
        .unwrap_or(0);
    let shape_width = shapes.iter().map(String::len).max().unwrap_or(0);
    let mut text = String::new();
    for (method, shape) in methods.iter().zip(&shapes) {
        text.push_str(&format!(
            "{:<name_width$}  {:<shape_width$}  {}\n",
            method.name, shape, method.summary
        ));
    }
    text
}

// The JSON form. Every type below is private: it exists to be serialised,
// and a mapper function fills it from a result value.

#[derive(Serialize)]
struct DocumentDto<'a, R> {
    v: u32,
    command: &'static str,
    slice: String,
    input: InputDto<'a>,
    rows: Vec<R>,
}

#[derive(Serialize)]
struct InputDto<'a> {
    lines_read: usize,
    unread: Vec<UnreadDto<'a>>,
    /// Of the unread lines, the trials repeated exactly; added to version 1,
    /// left out when 0.
    #[serde(skip_serializing_if = "is_zero")]
    repeated_trials: usize,
    /// Of the unread lines, the other trials under a used id; added to
    /// version 1, left out when 0.
    #[serde(skip_serializing_if = "is_zero")]
    conflicting_trials: usize,
    unattributed_costs: Vec<UnattributedDto<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    unpriced_runs: Vec<UnpricedDto<'a>>,
}

#[derive(Serialize)]
struct UnpricedDto<'a> {
    run: &'a str,
    reason: &'a str,
}

#[derive(Serialize)]
struct UnreadDto<'a> {
    source: &'a str,
    line: usize,
    reason: &'a str,
}

#[derive(Serialize)]
struct UnattributedDto<'a> {
    run: &'a str,
    amount: f64,
}

#[derive(Serialize)]
struct CountsDto {
    selected: u64,
    counted: u64,
    no_judgement: u64,
    absent_value: u64,
}

#[derive(Serialize)]
struct EstimateDto {
    good: u64,
    total: u64,
    rate: Option<f64>,
    interval: Option<[f64; 2]>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum StandingDto {
    AtOrAbove,
    Below,
    CannotTell,
}

#[derive(Serialize)]
struct ReportRowDto<'a> {
    metric: &'a str,
    version: u32,
    counts: CountsDto,
    #[serde(flatten)]
    figure: FigureDto,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum FigureDto {
    Rate {
        estimate: EstimateDto,
        baseline: f64,
        standing: StandingDto,
    },
    Value {
        count: u64,
        median: Option<f64>,
        max: Option<f64>,
        /// Added to version 1, with `mean`, `p90` and
        /// `largest_tenth_share` (null below 10 units).
        sum: Option<f64>,
        mean: Option<f64>,
        p90: Option<f64>,
        largest_tenth_share: Option<f64>,
    },
}

/// The document of `report --by`: the envelope of the other commands, with
/// the key it is split by.
#[derive(Serialize)]
struct ByDocumentDto<'a> {
    v: u32,
    command: &'static str,
    slice: String,
    input: InputDto<'a>,
    by: ByDto<'a>,
    rows: Vec<ByRowDto<'a>>,
}

#[derive(Serialize)]
struct ByDto<'a> {
    condition: &'a str,
    min_units: u64,
    assignment: AssignmentDto,
    groups: Vec<ByGroupDto<'a>>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ByGroupDto<'a> {
    Value {
        value: &'a str,
        heading: String,
    },
    NotRecorded {
        heading: String,
    },
    Folded {
        values: Vec<&'a str>,
        heading: String,
    },
}

#[derive(Serialize)]
struct ByRowDto<'a> {
    metric: &'a str,
    version: u32,
    group: ByGroupDto<'a>,
    counts: CountsDto,
    #[serde(flatten)]
    figure: FigureDto,
}

#[derive(Serialize)]
struct ChartRowDto<'a> {
    metric: &'a str,
    version: u32,
    counts: CountsDto,
    #[serde(flatten)]
    chart: DrawnDto,
    /// The events beside the chart, with `--events` only; added to version
    /// 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    events: Option<RowEventsDto<'a>>,
}

/// The events of one chart.
#[derive(Serialize)]
struct RowEventsDto<'a> {
    /// How far before a signal an event is listed, as `7d`, `12h`, `30m`.
    distance: String,
    in_series: Vec<EventDto<'a>>,
    before_first: Vec<EventDto<'a>>,
    /// One list a signal of the chart, in its order.
    before_signals: Vec<Vec<EventDto<'a>>>,
    /// One list an episode of the listing, in its order; empty without
    /// `--signals`.
    before_episodes: Vec<Vec<EventDto<'a>>>,
}

#[derive(Serialize)]
struct EventDto<'a> {
    name: &'a str,
    at: String,
    note: Option<&'a str>,
    scope: Option<ScopeDto<'a>>,
}

#[derive(Serialize)]
struct ScopeDto<'a> {
    key: &'a str,
    value: &'a str,
}

/// The window of a chart's baseline and the centre it gave; added to
/// version 1.
#[derive(Serialize)]
struct BaselineDto {
    /// The reference points (for a p chart: periods).
    points: usize,
    /// The first and last moment of the reference; null for none.
    first: Option<String>,
    last: Option<String>,
    /// `p0` of a CUSUM (a rate of failure), the centre line of XmR, the
    /// pooled share judged good of a p chart; null when there is none.
    centre: Option<f64>,
    /// The count a default baseline asked for, when it was shortened to
    /// half the series (`points` is the count it took); left out otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    shortened_from: Option<usize>,
    /// How the count of a default baseline was chosen; left out for a
    /// baseline the user gave. Added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    chosen: Option<ChosenDto>,
    /// The centre of a default baseline of a CUSUM far from the rest of the
    /// series; left out otherwise (always for XmR and a p chart). Added to
    /// version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    far_from_rest: Option<FarDto>,
}

/// How the count of a default baseline was chosen.
#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum ChosenDto {
    /// A tenth of the series.
    Tenth,
    /// A tenth was below the least count of the method: the least.
    TenthBelowLeast,
    /// A tenth was above the most count of the method: the most.
    TenthAboveMost,
    /// The fixed count of the method.
    Fixed,
}

/// The rate after a default baseline, outside the 99% Wilson interval of
/// the baseline's rate (of failure for a CUSUM, judged good for a p chart).
#[derive(Serialize)]
struct FarDto {
    rest: f64,
    interval: [f64; 2],
}

/// The limits a p chart took; added to version 1.
#[derive(Serialize)]
struct LimitsUsedDto {
    /// `binomial` or `laney`.
    limits: &'static str,
    /// `auto` when the chart chose, `asked` when the definition named them.
    chosen_by: &'static str,
    /// The judged reference periods (of at least `min_units` units).
    judged_periods: usize,
    /// The scale `σz` of Laney's limits; left out for the binomial.
    #[serde(skip_serializing_if = "Option::is_none")]
    scale: Option<f64>,
}

/// The count of signals read against chance; added to version 1.
#[derive(Serialize)]
struct FalseSignalsDto {
    points: usize,
    expected: f64,
    at_most: u64,
    count: usize,
    reading: ChanceDto,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum ChanceDto {
    Within,
    Above,
}

/// One side of a rate chart; added to version 1.
#[derive(Serialize)]
struct SideDto {
    design: DesignDto,
    statistic: f64,
    signals: Option<usize>,
    end_statistic: Option<f64>,
    false_signals: Option<FalseSignalsDto>,
}

#[derive(Serialize)]
struct PChartDto {
    method: MethodDto,
    #[serde(flatten)]
    state: RateStateDto,
    period: &'static str,
    utc_offset: String,
    min_units: u64,
    reference_units: u64,
    baseline: BaselineDto,
    /// The limits taken; null while the chart has no centre. Added to
    /// version 1.
    limits_used: Option<LimitsUsedDto>,
    looked_at: usize,
    periods: Vec<PeriodDto>,
    signals: Option<SignalsDto<RateRuleDto, RateAtEndDto>>,
    /// Every signal, with `--signals` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    signal_list: Option<Vec<RaisedDto<RateRuleDto>>>,
    /// The episodes of the signals, with `--signals` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    episodes: Option<EpisodesDto<RateRuleDto>>,
}

#[derive(Serialize)]
struct PeriodDto {
    key: String,
    units: u64,
    good: u64,
    rate: f64,
    limits: Option<[f64; 2]>,
    standing: PeriodStandingDto,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum PeriodStandingDto {
    Reference,
    NotJudged,
    Within,
    Above,
    Below,
}

#[derive(Serialize)]
#[serde(untagged)]
enum DrawnDto {
    Chart(Box<ChartDto>),
    Cannot(CannotChartDto),
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum CannotChartDto {
    CannotChart { reason: String },
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum ChartDto {
    Rate(RateChartDto),
    /// The p chart of a rate over periods; added to version 1.
    Period(PChartDto),
    Value(ValueChartDto),
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum MethodDto {
    BernoulliCusum,
    PChart,
    Xmr,
}

/// A rate chart. `statistic`, `design` and `signals.end_statistic` are of
/// the first side watched (the upper side when it is watched), so a chart of
/// one side reads as before; `sides` holds every side.
#[derive(Serialize)]
struct RateChartDto {
    method: MethodDto,
    #[serde(flatten)]
    state: RateStateDto,
    reference_points: usize,
    looked_at: usize,
    statistic: f64,
    design: Option<DesignDto>,
    /// Each side watched, the upper side first; added to version 1.
    sides: Vec<SideDto>,
    baseline: BaselineDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    false_signals: Option<FalseSignalsDto>,
    signals: Option<SignalsDto<RateRuleDto, RateAtEndDto>>,
    /// Every signal, with `--signals` only; added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    signal_list: Option<Vec<RaisedDto<RateRuleDto>>>,
    /// The episodes of the signals, with `--signals` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    episodes: Option<EpisodesDto<RateRuleDto>>,
}

/// The episodes of a chart's signals (of a value: points to look at).
#[derive(Serialize)]
struct EpisodesDto<R> {
    gap: usize,
    items: Vec<EpisodeDto<R>>,
}

#[derive(Serialize)]
struct EpisodeDto<R> {
    first: RaisedDto<R>,
    last: RaisedDto<R>,
    count: usize,
}

/// The signals of a chart that goes on after each; added to version 1. The
/// end state `E` is the chart's own: [`RateAtEndDto`] or [`ValueAtEndDto`].
#[derive(Serialize)]
struct SignalsDto<R, E> {
    count: usize,
    latest: Option<RaisedDto<R>>,
    at_end: E,
    /// The CUSUM statistic at the last point; rate charts only.
    #[serde(skip_serializing_if = "Option::is_none")]
    end_statistic: Option<f64>,
}

#[derive(Serialize)]
struct RaisedDto<R> {
    point: PointDto,
    rule: R,
}

/// The end state of a rate chart.
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum RateAtEndDto {
    InControl,
    Signal { point: PointDto, rule: RateRuleDto },
}

/// The end state of a value chart: a point to look at, never a signal.
#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum ValueAtEndDto {
    InControl,
    LookAt { point: PointDto, rule: ValueRuleDto },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum ScaleDto {
    Linear,
    Log,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum RateStateDto {
    InControl,
    Signal { point: PointDto, rule: RateRuleDto },
    TooShort { have: usize, need: usize },
    ReferenceTooShort { have: usize, need: usize },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum RateRuleDto {
    AboveLimit,
    /// Added to version 1, with the two rules of a p chart.
    LowerAboveLimit,
    PeriodAbove,
    PeriodBelow,
}

#[derive(Serialize)]
struct DesignDto {
    /// `upper` or `lower`; added to version 1.
    side: &'static str,
    p0: f64,
    p1: f64,
    k: f64,
    k_used: f64,
    h: f64,
    arl0_target: f64,
    arl0_reached: f64,
}

#[derive(Serialize)]
struct ValueChartDto {
    method: MethodDto,
    #[serde(flatten)]
    state: ValueStateDto,
    reference_points: usize,
    baseline: BaselineDto,
    looked_at: usize,
    limits: Option<LimitsDto>,
    scale: ScaleDto,
    left_out_at_zero: usize,
    signals: Option<SignalsDto<ValueRuleDto, ValueAtEndDto>>,
    /// Every point to look at, with `--signals` only; added to version 1.
    /// A value chart never says signal.
    #[serde(skip_serializing_if = "Option::is_none")]
    points_to_look_at: Option<Vec<RaisedDto<ValueRuleDto>>>,
    /// The episodes of the points to look at, with `--signals` only.
    #[serde(skip_serializing_if = "Option::is_none")]
    episodes: Option<EpisodesDto<ValueRuleDto>>,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum ValueStateDto {
    InControl,
    LookAt { point: PointDto, rule: ValueRuleDto },
    TooShort { have: usize, need: usize },
    ReferenceTooShort { have: usize, need: usize },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum ValueRuleDto {
    BeyondLimits,
    RangeAboveLimit,
    RunOnOneSide,
}

#[derive(Serialize)]
struct LimitsDto {
    centre: f64,
    mean_range: f64,
    lower: f64,
    /// The lower limit as computed, which may be below 0; added to version 1.
    lower_computed: f64,
    upper: f64,
    range_upper: f64,
    lower_held_at_zero: bool,
}

#[derive(Serialize)]
struct PointDto {
    number: usize,
    unit: String,
    at: String,
}

#[derive(Serialize)]
struct CompareRowDto<'a> {
    experiment: Option<&'a str>,
    assignment: AssignmentDto,
    metric: &'a str,
    version: u32,
    condition: &'a str,
    reference: GroupDto<'a>,
    other: GroupDto<'a>,
    difference: Option<DifferenceDto>,
    cost_ratio: Option<f64>,
    /// The change of the mean cost in percent; added to version 1.
    cost_mean_change: Option<f64>,
    /// The units of each group the cost figures rest on (those with both a
    /// verdict and the cost); left out without a cost. Added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_units: Option<CostUnitsDto>,
    /// What the rule of the units left out says of a group's cost, one
    /// entry a group with a problem; left out when there is none. Added to
    /// version 1.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cost_problems: Vec<CostProblemDto<'a>>,
    /// The time range of each group, for an experiment whose groups do not
    /// overlap in time; added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    time_ranges: Option<TimeRangesDto>,
    #[serde(flatten)]
    state: CompareStateDto,
}

#[derive(Serialize)]
struct CostProblemDto<'a> {
    group: &'a str,
    #[serde(flatten)]
    problem: LeftOutProblemDto,
    words: String,
}

#[derive(Serialize)]
#[serde(tag = "problem", rename_all = "snake_case")]
enum LeftOutProblemDto {
    EveryBadLeftOut {
        bad: u64,
    },
    RateShifted {
        judged_rate: f64,
        with_both_rate: f64,
        margin: f64,
    },
}

fn left_out_problem_dto(problem: LeftOutProblem) -> LeftOutProblemDto {
    match problem {
        LeftOutProblem::EveryBadLeftOut { bad } => LeftOutProblemDto::EveryBadLeftOut { bad },
        LeftOutProblem::RateShifted {
            judged_rate,
            with_both_rate,
            margin,
        } => LeftOutProblemDto::RateShifted {
            judged_rate,
            with_both_rate,
            margin,
        },
    }
}

/// The problems of the cost of a comparison, the reference group first.
fn cost_problems_dto<'a>(
    comparison: &Comparison,
    reference: &'a str,
    other: &'a str,
) -> Vec<CostProblemDto<'a>> {
    let Some((reference_problem, other_problem)) = comparison.cost_problems() else {
        return Vec::new();
    };
    [(reference, reference_problem), (other, other_problem)]
        .into_iter()
        .filter_map(|(group, problem)| {
            problem.map(|problem| CostProblemDto {
                group,
                problem: left_out_problem_dto(problem),
                words: problem.words(group),
            })
        })
        .collect()
}

#[derive(Serialize)]
struct TimeRangesDto {
    reference: RangeDto,
    other: RangeDto,
}

#[derive(Serialize)]
struct RangeDto {
    first: String,
    last: String,
}

fn range_dto(range: TimeRange) -> RangeDto {
    RangeDto {
        first: time::format(range.first()),
        last: time::format(range.last()),
    }
}

#[derive(Serialize)]
struct CostUnitsDto {
    reference: GroupCostUnitsDto,
    other: GroupCostUnitsDto,
}

#[derive(Serialize)]
struct GroupCostUnitsDto {
    judged: u64,
    carrying: u64,
    with_both: u64,
    /// The units judged that carry no cost, and the bad ones among them;
    /// added to version 1.
    left_out: u64,
    left_out_bad: u64,
}

fn group_cost_units_dto(units: CostUnits) -> GroupCostUnitsDto {
    GroupCostUnitsDto {
        judged: units.judged,
        carrying: units.carrying,
        with_both: units.with_both,
        left_out: units.left_out,
        left_out_bad: units.left_out_bad,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum AssignmentDto {
    Experiment,
    /// The groups of an experiment that do not overlap in time; added to
    /// version 1.
    ApartInTime,
    AfterTheFact,
}

#[derive(Serialize)]
struct GroupDto<'a> {
    group: &'a str,
    estimate: EstimateDto,
}

#[derive(Serialize)]
struct DifferenceDto {
    value: f64,
    interval: [f64; 2],
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum CompareStateDto {
    Collecting {
        missing_reference: u64,
        missing_other: u64,
    },
    Judged {
        verdict: VerdictDto,
    },
    NotJudged,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum VerdictDto {
    Effect,
    NoEffect,
    Opposite,
}

fn document<R: Serialize>(
    command: &'static str,
    slice: &impl std::fmt::Display,
    input: &InputSummary,
    rows: Vec<R>,
) -> Result<String, serde_json::Error> {
    let document = DocumentDto {
        v: JSON_VERSION,
        command,
        slice: slice.to_string(),
        input: input_dto(input),
        rows,
    };
    let mut text = serde_json::to_string_pretty(&document)?;
    text.push('\n');
    Ok(text)
}

/// Whether a count is 0, for a key left out when it is.
fn is_zero(count: &usize) -> bool {
    *count == 0
}

fn input_dto(input: &InputSummary) -> InputDto<'_> {
    InputDto {
        lines_read: input.lines_read,
        repeated_trials: input.repeated_trials,
        conflicting_trials: input.conflicting_trials,
        unread: input
            .unread
            .iter()
            .map(|unread| UnreadDto {
                source: &unread.source,
                line: unread.line,
                reason: &unread.reason,
            })
            .collect(),
        unattributed_costs: input
            .unattributed
            .iter()
            .map(|cost| UnattributedDto {
                run: cost.run.as_str(),
                amount: cost.amount.get(),
            })
            .collect(),
        unpriced_runs: input
            .unpriced
            .iter()
            .map(|run| UnpricedDto {
                run: run.run.as_str(),
                reason: &run.reason,
            })
            .collect(),
    }
}

fn counts_dto(counts: Counts) -> CountsDto {
    CountsDto {
        selected: counts.selected,
        counted: counts.counted,
        no_judgement: counts.no_judgement,
        absent_value: counts.absent_value,
    }
}

fn estimate_dto(estimate: &RateEstimate) -> EstimateDto {
    EstimateDto {
        good: estimate.good,
        total: estimate.total,
        rate: estimate.rate,
        interval: estimate
            .interval
            .map(|interval| [interval.lower, interval.upper]),
    }
}

fn standing_dto(standing: Standing) -> StandingDto {
    match standing {
        Standing::AtOrAbove => StandingDto::AtOrAbove,
        Standing::Below => StandingDto::Below,
        Standing::CannotTell => StandingDto::CannotTell,
    }
}

fn figure_dto(figure: &Figure) -> FigureDto {
    match *figure {
        Figure::Rate {
            estimate,
            baseline,
            standing,
        } => FigureDto::Rate {
            estimate: estimate_dto(&estimate),
            baseline: baseline.get(),
            standing: standing_dto(standing),
        },
        Figure::Value(summary) => FigureDto::Value {
            count: summary.count,
            median: summary.median,
            max: summary.max,
            sum: summary.sum,
            mean: summary.mean,
            p90: summary.p90,
            largest_tenth_share: summary.largest_tenth_share,
        },
    }
}

fn report_row_dto(row: &Measurement) -> ReportRowDto<'_> {
    ReportRowDto {
        metric: row.key.metric.as_str(),
        version: row.key.version.get(),
        counts: counts_dto(row.counts),
        figure: figure_dto(&row.figure),
    }
}

fn by_group_dto<'a>(group: &'a Group, key: &str) -> ByGroupDto<'a> {
    let heading = group.heading(key);
    match group {
        Group::Value(value) => ByGroupDto::Value {
            value: value.as_str(),
            heading,
        },
        Group::NotRecorded => ByGroupDto::NotRecorded { heading },
        Group::Folded(values) => ByGroupDto::Folded {
            values: values.iter().map(String::as_str).collect(),
            heading,
        },
    }
}

/// A report by a key as one JSON document: a row for each metric and
/// group, under `by` the key, `min_units`, the assignment (`after_the_fact`)
/// and the groups in their order.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn report_by_json(report: &ByReport) -> Result<String, serde_json::Error> {
    let key = report.key.as_str();
    let document = ByDocumentDto {
        v: JSON_VERSION,
        command: "report",
        slice: report.slice.to_string(),
        input: input_dto(&report.input),
        by: ByDto {
            condition: key,
            min_units: report.min_units,
            assignment: AssignmentDto::AfterTheFact,
            groups: report
                .groups
                .iter()
                .map(|group| by_group_dto(group, key))
                .collect(),
        },
        rows: report
            .rows
            .iter()
            .map(|row| ByRowDto {
                metric: row.measurement.key.metric.as_str(),
                version: row.measurement.key.version.get(),
                group: by_group_dto(&row.group, key),
                counts: counts_dto(row.measurement.counts),
                figure: figure_dto(&row.measurement.figure),
            })
            .collect(),
    };
    let mut text = serde_json::to_string_pretty(&document)?;
    text.push('\n');
    Ok(text)
}

/// A report as one JSON document.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn report_json(report: &Report) -> Result<String, serde_json::Error> {
    let rows: Vec<ReportRowDto<'_>> = report.rows.iter().map(report_row_dto).collect();
    document("report", &report.slice, &report.input, rows)
}

fn point_dto(point: &SignalPoint) -> PointDto {
    PointDto {
        number: point.number,
        unit: point.unit.as_str().to_owned(),
        at: time::format(point.at),
    }
}

fn rate_rule_dto(rule: RateRule) -> RateRuleDto {
    match rule {
        RateRule::AboveLimit => RateRuleDto::AboveLimit,
        RateRule::LowerAboveLimit => RateRuleDto::LowerAboveLimit,
        RateRule::PeriodAbove => RateRuleDto::PeriodAbove,
        RateRule::PeriodBelow => RateRuleDto::PeriodBelow,
    }
}

fn baseline_dto(
    points: usize,
    range: Option<TimeRange>,
    centre: Option<f64>,
    fitted: Option<DefaultBaseline>,
) -> BaselineDto {
    BaselineDto {
        points,
        first: range.map(|range| time::format(range.first())),
        last: range.map(|range| time::format(range.last())),
        centre,
        shortened_from: shortened(fitted).map(|fitted| fitted.count()),
        chosen: fitted.map(|fitted| match fitted.chosen() {
            Chosen::Tenth => ChosenDto::Tenth,
            Chosen::Least => ChosenDto::TenthBelowLeast,
            Chosen::Most => ChosenDto::TenthAboveMost,
            Chosen::Fixed => ChosenDto::Fixed,
        }),
        far_from_rest: fitted.and_then(|fitted| fitted.far()).map(|far| FarDto {
            rest: far.rest(),
            interval: [far.interval().lower, far.interval().upper],
        }),
    }
}

fn limits_used_dto(used: &LimitsUsed) -> LimitsUsedDto {
    let (limits, scale) = match used.spread() {
        Spread::Binomial => ("binomial", None),
        Spread::Laney { scale } => ("laney", Some(scale)),
    };
    LimitsUsedDto {
        limits,
        chosen_by: match used.asked() {
            LimitsChoice::Auto => "auto",
            LimitsChoice::Binomial | LimitsChoice::Laney => "asked",
        },
        judged_periods: used.judged(),
        scale,
    }
}

fn false_signals_dto(found: &FalseSignals) -> FalseSignalsDto {
    FalseSignalsDto {
        points: found.points(),
        expected: found.expected(),
        at_most: found.at_most(),
        count: found.count(),
        reading: match found.reading() {
            crate::domain::chart::ChanceReading::Within => ChanceDto::Within,
            crate::domain::chart::ChanceReading::Above => ChanceDto::Above,
        },
    }
}

fn side_dto(side: &SideChart) -> SideDto {
    SideDto {
        design: design_dto(&side.design),
        statistic: side.statistic,
        signals: side.signals.as_ref().map(|signals| signals.count),
        end_statistic: side.end_statistic,
        false_signals: side.false_signals.as_ref().map(false_signals_dto),
    }
}

fn period_standing_dto(standing: PeriodStanding) -> PeriodStandingDto {
    match standing {
        PeriodStanding::Reference => PeriodStandingDto::Reference,
        PeriodStanding::NotJudged => PeriodStandingDto::NotJudged,
        PeriodStanding::Within => PeriodStandingDto::Within,
        PeriodStanding::Above => PeriodStandingDto::Above,
        PeriodStanding::Below => PeriodStandingDto::Below,
    }
}

fn rate_state_dto(state: &RateState) -> RateStateDto {
    match state {
        RateState::InControl => RateStateDto::InControl,
        RateState::Signal { point, rule } => RateStateDto::Signal {
            point: point_dto(point),
            rule: rate_rule_dto(*rule),
        },
        RateState::TooShort { have, need } => RateStateDto::TooShort {
            have: *have,
            need: *need,
        },
        RateState::ReferenceTooShort { have, need } => RateStateDto::ReferenceTooShort {
            have: *have,
            need: *need,
        },
    }
}

fn period_chart_dto(chart: &PChart) -> PChartDto {
    PChartDto {
        method: MethodDto::PChart,
        state: rate_state_dto(&chart.state),
        period: chart.spec.period().name(),
        utc_offset: chart.offset.to_string(),
        min_units: chart.spec.min_units(),
        reference_units: chart.reference_units,
        baseline: baseline_dto(
            chart.reference_periods,
            chart.reference_range,
            chart.centre,
            chart.default_baseline,
        ),
        limits_used: chart.limits_used.as_ref().map(limits_used_dto),
        looked_at: chart.looked_at,
        periods: chart
            .rows
            .iter()
            .map(|row| PeriodDto {
                key: row.key.clone(),
                units: row.units,
                good: row.good,
                rate: row.rate(),
                limits: row.limits.map(|limits| [limits.lower(), limits.upper()]),
                standing: period_standing_dto(row.standing),
            })
            .collect(),
        signals: chart
            .signals
            .as_ref()
            .map(|signals| signals_dto(signals, rate_rule_dto, rate_at_end_dto, None)),
        signal_list: None,
        episodes: None,
    }
}

fn row_events_dto(events: &RowEvents, distance: Distance) -> RowEventsDto<'_> {
    fn list(found: &[Event]) -> Vec<EventDto<'_>> {
        found.iter().map(event_dto).collect()
    }
    RowEventsDto {
        distance: distance.to_string(),
        in_series: list(&events.in_series),
        before_first: list(&events.before_first),
        before_signals: events
            .before_signals
            .iter()
            .map(|found| list(found))
            .collect(),
        before_episodes: events
            .before_episodes
            .iter()
            .map(|found| list(found))
            .collect(),
    }
}

fn value_rule_dto(rule: ValueRule) -> ValueRuleDto {
    match rule {
        ValueRule::BeyondLimits => ValueRuleDto::BeyondLimits,
        ValueRule::RangeAboveLimit => ValueRuleDto::RangeAboveLimit,
        ValueRule::RunOnOneSide => ValueRuleDto::RunOnOneSide,
    }
}

fn design_dto(design: &CusumDesign) -> DesignDto {
    DesignDto {
        side: design.side.name(),
        p0: design.p0,
        p1: design.p1,
        k: design.k,
        k_used: design.k_used,
        h: design.h,
        arl0_target: design.arl0_target,
        arl0_reached: design.arl0_reached,
    }
}

fn limits_dto(limits: &XmrLimits) -> LimitsDto {
    LimitsDto {
        centre: limits.centre,
        mean_range: limits.mean_range,
        lower: limits.lower,
        lower_computed: limits.lower_computed,
        upper: limits.upper,
        range_upper: limits.range_upper,
        lower_held_at_zero: limits.lower_held_at_zero,
    }
}

/// The signals of a chart: `rule_dto` names a rule, `at_end` makes the
/// chart's own end state from the signal it is in (`None`: in control).
fn signals_dto<R: Copy, D, E>(
    signals: &Signals<R>,
    rule_dto: fn(R) -> D,
    at_end: fn(Option<RaisedDto<D>>) -> E,
    end_statistic: Option<f64>,
) -> SignalsDto<D, E> {
    let raised_dto = |raised: &Raised<R>| RaisedDto {
        point: point_dto(&raised.point),
        rule: rule_dto(raised.rule),
    };
    SignalsDto {
        count: signals.count,
        latest: signals.latest.as_ref().map(raised_dto),
        at_end: at_end(match &signals.at_end {
            AtEnd::InControl => None,
            AtEnd::InSignal(raised) => Some(raised_dto(raised)),
        }),
        end_statistic,
    }
}

fn rate_at_end_dto(raised: Option<RaisedDto<RateRuleDto>>) -> RateAtEndDto {
    match raised {
        None => RateAtEndDto::InControl,
        Some(RaisedDto { point, rule }) => RateAtEndDto::Signal { point, rule },
    }
}

fn value_at_end_dto(raised: Option<RaisedDto<ValueRuleDto>>) -> ValueAtEndDto {
    match raised {
        None => ValueAtEndDto::InControl,
        Some(RaisedDto { point, rule }) => ValueAtEndDto::LookAt { point, rule },
    }
}

fn scale_dto(scale: Scale) -> ScaleDto {
    match scale {
        Scale::Linear => ScaleDto::Linear,
        Scale::Log => ScaleDto::Log,
    }
}

fn rate_chart_dto(chart: &RateChart) -> RateChartDto {
    let first = chart.sides().map(Watch::first);
    RateChartDto {
        method: MethodDto::BernoulliCusum,
        state: rate_state_dto(chart.state()),
        reference_points: chart.reference_points(),
        looked_at: chart.looked_at(),
        statistic: first.map_or(0.0, |side| side.statistic),
        design: chart.design().map(design_dto),
        sides: chart
            .sides()
            .map(|sides| {
                sides
                    .sides()
                    .into_iter()
                    .map(|(_, side)| side_dto(side))
                    .collect()
            })
            .unwrap_or_default(),
        baseline: baseline_dto(
            chart.reference_points(),
            chart.reference_range(),
            chart.design().map(|design| design.p0),
            chart.default_baseline(),
        ),
        false_signals: chart.false_signals().map(false_signals_dto),
        signals: rate_signals_dto(chart),
        signal_list: None,
        episodes: None,
    }
}

fn raised_dto<R: Copy, D>(raised: &Raised<R>, rule_dto: fn(R) -> D) -> RaisedDto<D> {
    RaisedDto {
        point: point_dto(&raised.point),
        rule: rule_dto(raised.rule),
    }
}

/// The list of a chart's signals and their episodes.
fn listing_dtos<R: Copy, D>(
    signals: &Signals<R>,
    episodes: &[Episode<R>],
    gap: usize,
    rule_dto: fn(R) -> D,
) -> (Vec<RaisedDto<D>>, EpisodesDto<D>) {
    let list = signals
        .list
        .iter()
        .map(|raised| raised_dto(raised, rule_dto))
        .collect();
    let items = episodes
        .iter()
        .map(|episode| EpisodeDto {
            first: raised_dto(&episode.first, rule_dto),
            last: raised_dto(&episode.last, rule_dto),
            count: episode.count,
        })
        .collect();
    (list, EpisodesDto { gap, items })
}

/// The signals of a rate chart, with the statistic at the end of a chart
/// that watches one side.
fn rate_signals_dto(chart: &RateChart) -> Option<SignalsDto<RateRuleDto, RateAtEndDto>> {
    let end = match chart.sides() {
        Some(Watch::Upper(side) | Watch::Lower(side)) => side.end_statistic,
        Some(Watch::Both { .. }) | None => None,
    };
    let signals = chart.signals()?;
    Some(signals_dto(signals, rate_rule_dto, rate_at_end_dto, end))
}

fn value_chart_dto(chart: &ValueChart) -> ValueChartDto {
    let state = match &chart.state {
        ValueState::InControl => ValueStateDto::InControl,
        ValueState::LookAt { point, rule } => ValueStateDto::LookAt {
            point: point_dto(point),
            rule: value_rule_dto(*rule),
        },
        ValueState::TooShort { have, need } => ValueStateDto::TooShort {
            have: *have,
            need: *need,
        },
        ValueState::ReferenceTooShort { have, need } => ValueStateDto::ReferenceTooShort {
            have: *have,
            need: *need,
        },
    };
    ValueChartDto {
        method: MethodDto::Xmr,
        state,
        reference_points: chart.reference_points,
        baseline: baseline_dto(
            chart.reference_points,
            chart.reference_range,
            chart.limits.map(|limits| limits.centre),
            chart.default_baseline,
        ),
        looked_at: chart.looked_at,
        limits: chart.limits.as_ref().map(limits_dto),
        scale: scale_dto(chart.scale),
        left_out_at_zero: chart.left_out_at_zero,
        signals: chart
            .signals
            .as_ref()
            .map(|signals| signals_dto(signals, value_rule_dto, value_at_end_dto, None)),
        points_to_look_at: None,
        episodes: None,
    }
}

fn chart_row_dto<'a>(
    row: &'a Drawn,
    listing: Option<(Option<&Episodes>, usize)>,
    events: Option<(&'a RowEvents, Distance)>,
) -> ChartRowDto<'a> {
    let chart = match &row.chart {
        Ok(Chart::Rate(chart)) => {
            let mut dto = rate_chart_dto(chart);
            if let (Some((Some(Episodes::Rate(found)), gap)), Some(signals)) =
                (listing, chart.signals())
            {
                let (list, episodes) = listing_dtos(signals, found, gap, rate_rule_dto);
                dto.signal_list = Some(list);
                dto.episodes = Some(episodes);
            }
            DrawnDto::Chart(Box::new(ChartDto::Rate(dto)))
        }
        Ok(Chart::Period(chart)) => {
            let mut dto = period_chart_dto(chart);
            if let (Some((Some(Episodes::Rate(found)), gap)), Some(signals)) =
                (listing, &chart.signals)
            {
                let (list, episodes) = listing_dtos(signals, found, gap, rate_rule_dto);
                dto.signal_list = Some(list);
                dto.episodes = Some(episodes);
            }
            DrawnDto::Chart(Box::new(ChartDto::Period(dto)))
        }
        Ok(Chart::Value(chart)) => {
            let mut dto = value_chart_dto(chart);
            if let (Some((Some(Episodes::Value(found)), gap)), Some(signals)) =
                (listing, &chart.signals)
            {
                let (list, episodes) = listing_dtos(signals, found, gap, value_rule_dto);
                dto.points_to_look_at = Some(list);
                dto.episodes = Some(episodes);
            }
            DrawnDto::Chart(Box::new(ChartDto::Value(dto)))
        }
        Err(error) => DrawnDto::Cannot(CannotChartDto::CannotChart {
            reason: error.words(row.origin),
        }),
    };
    ChartRowDto {
        metric: row.key.metric.as_str(),
        version: row.key.version.get(),
        counts: counts_dto(row.counts),
        chart,
        events: events.map(|(found, distance)| row_events_dto(found, distance)),
    }
}

/// A chart report as one JSON document.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn chart_json(report: &ChartReport) -> Result<String, serde_json::Error> {
    let rows: Vec<ChartRowDto<'_>> = report
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            let listing = report.listing.as_ref().map(|listing| {
                let episodes = listing.episodes.get(index).and_then(Option::as_ref);
                (episodes, listing.gap)
            });
            let events = report
                .events
                .as_ref()
                .and_then(|events| events.rows.get(index).map(|found| (found, events.distance)));
            chart_row_dto(row, listing, events)
        })
        .collect();
    document("chart", &report.slice, &report.input, rows)
}

fn outcome_dto(outcome: Outcome) -> VerdictDto {
    match outcome {
        Outcome::Effect => VerdictDto::Effect,
        Outcome::NoEffect => VerdictDto::NoEffect,
        Outcome::Opposite => VerdictDto::Opposite,
    }
}

fn difference_dto(difference: Difference) -> DifferenceDto {
    DifferenceDto {
        value: difference.value,
        interval: [difference.lower, difference.upper],
    }
}

fn compare_row_dto(row: &CompareRow) -> CompareRowDto<'_> {
    let (experiment, assignment, state) = match &row.kind {
        CompareKind::Experiment { name, state } => (
            Some(name.as_str()),
            AssignmentDto::Experiment,
            match state {
                ExperimentState::Collecting {
                    missing_reference,
                    missing_other,
                } => CompareStateDto::Collecting {
                    missing_reference: *missing_reference,
                    missing_other: *missing_other,
                },
                ExperimentState::Judged(outcome) => CompareStateDto::Judged {
                    verdict: outcome_dto(*outcome),
                },
            },
        ),
        CompareKind::ApartInTime { name, .. } => (
            Some(name.as_str()),
            AssignmentDto::ApartInTime,
            CompareStateDto::NotJudged,
        ),
        CompareKind::AfterTheFact => (
            None,
            AssignmentDto::AfterTheFact,
            CompareStateDto::NotJudged,
        ),
    };
    let time_ranges = match &row.kind {
        CompareKind::ApartInTime {
            reference, other, ..
        } => Some(TimeRangesDto {
            reference: range_dto(*reference),
            other: range_dto(*other),
        }),
        CompareKind::Experiment { .. } | CompareKind::AfterTheFact => None,
    };
    let key = row.comparison.key();
    CompareRowDto {
        experiment,
        assignment,
        metric: key.metric.as_str(),
        version: key.version.get(),
        condition: row.split.condition.as_str(),
        reference: GroupDto {
            group: &row.split.reference,
            estimate: estimate_dto(row.comparison.reference()),
        },
        other: GroupDto {
            group: &row.split.other,
            estimate: estimate_dto(row.comparison.other()),
        },
        difference: row.comparison.difference().map(difference_dto),
        cost_ratio: row.comparison.cost_ratio(),
        cost_mean_change: row.comparison.cost_mean_change(),
        cost_units: row
            .comparison
            .cost_units()
            .map(|(reference, other)| CostUnitsDto {
                reference: group_cost_units_dto(reference),
                other: group_cost_units_dto(other),
            }),
        cost_problems: cost_problems_dto(&row.comparison, &row.split.reference, &row.split.other),
        time_ranges,
        state,
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum SplitPointDto<'a> {
    Event(EventDto<'a>),
    Moment { at: String },
}

#[derive(Serialize)]
struct SideOfMomentDto {
    estimate: EstimateDto,
    first: Option<String>,
    last: Option<String>,
}

#[derive(Serialize)]
struct BeforeAfterRowDto<'a> {
    point: SplitPointDto<'a>,
    assignment: AssignmentDto,
    metric: &'a str,
    version: u32,
    before: SideOfMomentDto,
    after: SideOfMomentDto,
    difference: Option<DifferenceDto>,
    cost_ratio: Option<f64>,
    cost_mean_change: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    cost_units: Option<CostUnitsDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cost_problems: Vec<CostProblemDto<'a>>,
}

fn event_dto(event: &Event) -> EventDto<'_> {
    EventDto {
        name: event.name.as_str(),
        at: time::format(event.at),
        note: event.note.as_ref().map(|note| note.as_str()),
        scope: event.scope.as_ref().map(|scope| ScopeDto {
            key: scope.key.as_str(),
            value: &scope.value,
        }),
    }
}

fn side_of_moment_dto(estimate: &RateEstimate, range: Option<TimeRange>) -> SideOfMomentDto {
    SideOfMomentDto {
        estimate: estimate_dto(estimate),
        first: range.map(|range| time::format(range.first())),
        last: range.map(|range| time::format(range.last())),
    }
}

fn before_after_row_dto(row: &BeforeAfterRow) -> BeforeAfterRowDto<'_> {
    let point = match &row.point {
        SplitPoint::Event(event) => SplitPointDto::Event(event_dto(event)),
        SplitPoint::Moment(at) => SplitPointDto::Moment {
            at: time::format(*at),
        },
    };
    let key = row.comparison.key();
    BeforeAfterRowDto {
        point,
        assignment: AssignmentDto::AfterTheFact,
        metric: key.metric.as_str(),
        version: key.version.get(),
        before: side_of_moment_dto(row.comparison.reference(), row.before),
        after: side_of_moment_dto(row.comparison.other(), row.after),
        difference: row.comparison.difference().map(difference_dto),
        cost_ratio: row.comparison.cost_ratio(),
        cost_mean_change: row.comparison.cost_mean_change(),
        cost_units: row
            .comparison
            .cost_units()
            .map(|(before, after)| CostUnitsDto {
                reference: group_cost_units_dto(before),
                other: group_cost_units_dto(after),
            }),
        cost_problems: cost_problems_dto(&row.comparison, "before", "from it on"),
    }
}

/// A before/after report as one JSON document, in the envelope of the other
/// commands (`command` `compare`): one row a moment, each with its point
/// (`kind` `event` with the event, or `moment`), the assignment
/// `after_the_fact`, and each side's estimate and time range.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn before_after_json(report: &BeforeAfterReport) -> Result<String, serde_json::Error> {
    let rows: Vec<BeforeAfterRowDto<'_>> = report.rows.iter().map(before_after_row_dto).collect();
    document("compare", &report.slice, &report.input, rows)
}

/// A compare report as one JSON document.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn compare_json(report: &CompareReport) -> Result<String, serde_json::Error> {
    let rows: Vec<CompareRowDto<'_>> = report.rows.iter().map(compare_row_dto).collect();
    document("compare", &report.slice, &report.input, rows)
}

#[derive(Serialize)]
struct AnalysisRowDto<'a> {
    target: TargetDto<'a>,
    metric: &'a str,
    version: u32,
    groups: Option<AnalysisGroupsDto<'a>>,
    counts: CountsDto,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    never_judged_cells: Vec<NeverJudgedCellDto<'a>>,
    #[serde(flatten)]
    finding: FindingDto<'a>,
}

/// A cell where the lens judges no unit, and how many units of the row lie
/// in it; each of them is one of the row's `no_judgement`.
#[derive(Serialize)]
struct NeverJudgedCellDto<'a> {
    cell: &'a str,
    units: u64,
}

fn never_judged_dto(never: &NeverJudged) -> Vec<NeverJudgedCellDto<'_>> {
    never
        .cells()
        .map(|(cell, units)| NeverJudgedCellDto {
            cell: cell.as_str(),
            units,
        })
        .collect()
}

/// The keys of a finding, the same in a row of `analyse` and of `agree`.
#[derive(Serialize)]
struct FindingDto<'a> {
    method: &'static str,
    evidence: EvidenceDto<'a>,
    figures: Vec<LabelledDto<'a>>,
    parts: Vec<PartDto<'a>>,
    conclusion: Option<ConclusionDto<'a>>,
    notes: Vec<&'a str>,
}

/// The row of `agree`.
#[derive(Serialize)]
struct AgreementRowDto<'a> {
    lenses: LensesDto<'a>,
    counts: CountsDto,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    never_judged_cells: Vec<NeverJudgedCellDto<'a>>,
    #[serde(flatten)]
    finding: FindingDto<'a>,
}

#[derive(Serialize)]
struct LensesDto<'a> {
    first: &'a str,
    second: &'a str,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum TargetDto<'a> {
    Metric { id: &'a str },
    Experiment { name: &'a str },
}

#[derive(Serialize)]
struct AnalysisGroupsDto<'a> {
    condition: &'a str,
    reference: &'a str,
    other: &'a str,
    assignment: AssignmentDto,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
enum EvidenceDto<'a> {
    Enough,
    TooFew {
        have: u64,
        need: u64,
    },
    Unavailable {
        reason: &'a str,
    },
    /// Added to version 1: the units the figures rest on leave out units in
    /// a way that can change the answer.
    Unrepresentative {
        reason: &'a str,
    },
}

#[derive(Serialize)]
struct LabelledDto<'a> {
    label: &'a str,
    #[serde(flatten)]
    quantity: QuantityDto<'a>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum QuantityDto<'a> {
    Count {
        value: u64,
    },
    Fraction {
        part: u64,
        whole: u64,
    },
    Scalar {
        value: f64,
        unit: UnitDto,
    },
    Interval {
        lower: f64,
        upper: f64,
        level: f64,
        unit: UnitDto,
    },
    /// `unit_id` is the unit of work; the key `unit` means the unit of
    /// measure everywhere in this document.
    Point {
        number: usize,
        unit_id: &'a str,
        at: String,
    },
    Text {
        value: &'a str,
    },
    Missing {
        reason: &'a str,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum UnitDto {
    Proportion,
    Probability,
    Number,
    Points,
    Percent,
    Ratio,
}

#[derive(Serialize)]
struct PartDto<'a> {
    heading: &'a str,
    figures: Vec<LabelledDto<'a>>,
}

#[derive(Serialize)]
struct ConclusionDto<'a> {
    code: &'static str,
    words: &'a str,
}

fn unit_dto(unit: Unit) -> UnitDto {
    match unit {
        Unit::Proportion => UnitDto::Proportion,
        Unit::Probability => UnitDto::Probability,
        Unit::Number => UnitDto::Number,
        Unit::Points => UnitDto::Points,
        Unit::Percent => UnitDto::Percent,
        Unit::Ratio => UnitDto::Ratio,
    }
}

fn quantity_dto(quantity: &Quantity) -> QuantityDto<'_> {
    match quantity {
        Quantity::Count(value) => QuantityDto::Count { value: *value },
        Quantity::Fraction { part, whole } => QuantityDto::Fraction {
            part: *part,
            whole: *whole,
        },
        Quantity::Scalar { value, unit } => QuantityDto::Scalar {
            value: *value,
            unit: unit_dto(*unit),
        },
        Quantity::Interval {
            lower,
            upper,
            level,
            unit,
        } => QuantityDto::Interval {
            lower: *lower,
            upper: *upper,
            level: *level,
            unit: unit_dto(*unit),
        },
        Quantity::Point { number, unit, at } => QuantityDto::Point {
            number: *number,
            unit_id: unit.as_str(),
            at: time::format(*at),
        },
        Quantity::Text(value) => QuantityDto::Text { value },
        Quantity::Missing(reason) => QuantityDto::Missing { reason },
    }
}

fn labelled_dtos(figures: &[Labelled]) -> Vec<LabelledDto<'_>> {
    figures
        .iter()
        .map(|figure| LabelledDto {
            label: &figure.label,
            quantity: quantity_dto(&figure.quantity),
        })
        .collect()
}

fn analysis_row_dto(row: &AnalysisRow) -> AnalysisRowDto<'_> {
    let finding = &row.finding;
    AnalysisRowDto {
        target: match &row.target {
            Target::Metric(id) => TargetDto::Metric { id: id.as_str() },
            Target::Experiment(name) => TargetDto::Experiment {
                name: name.as_str(),
            },
        },
        metric: row.key.metric.as_str(),
        version: row.key.version.get(),
        groups: row.groups.as_ref().map(|groups| AnalysisGroupsDto {
            condition: groups.split.condition.as_str(),
            reference: &groups.split.reference,
            other: &groups.split.other,
            assignment: if groups.assigned {
                AssignmentDto::Experiment
            } else {
                AssignmentDto::AfterTheFact
            },
        }),
        counts: counts_dto(row.counts),
        never_judged_cells: never_judged_dto(&row.never_judged),
        finding: finding_dto(finding),
    }
}

fn finding_dto(finding: &Finding) -> FindingDto<'_> {
    FindingDto {
        method: finding.method(),
        evidence: match finding.evidence() {
            Evidence::Enough => EvidenceDto::Enough,
            Evidence::TooFew { have, need } => EvidenceDto::TooFew {
                have: *have,
                need: *need,
            },
            Evidence::Unavailable(reason) => EvidenceDto::Unavailable { reason },
            Evidence::Unrepresentative(reason) => EvidenceDto::Unrepresentative { reason },
        },
        figures: labelled_dtos(finding.figures()),
        parts: finding
            .parts()
            .iter()
            .map(|part| PartDto {
                heading: &part.heading,
                figures: labelled_dtos(&part.figures),
            })
            .collect(),
        conclusion: finding.conclusion().map(|conclusion| ConclusionDto {
            code: conclusion.code,
            words: &conclusion.words,
        }),
        notes: finding.notes().iter().map(String::as_str).collect(),
    }
}

/// An agreement report as one JSON document, in the envelope of the other
/// commands, with one row: the lenses, the counts and the finding.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn agreement_json(report: &AgreementReport) -> Result<String, serde_json::Error> {
    let row = AgreementRowDto {
        lenses: LensesDto {
            first: report.first.as_str(),
            second: report.second.as_str(),
        },
        counts: counts_dto(report.counts),
        never_judged_cells: never_judged_dto(&report.never_judged),
        finding: finding_dto(&report.finding),
    };
    document("agree", &report.slice, &report.input, vec![row])
}

/// An analysis report as one JSON document, in the same envelope as the
/// other commands (`v`, `command`, `slice`, `input`, `rows`). Each row says
/// which method gave it.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn analysis_json(report: &AnalysisReport) -> Result<String, serde_json::Error> {
    let rows: Vec<AnalysisRowDto<'_>> = report.rows.iter().map(analysis_row_dto).collect();
    document("analyse", &report.slice, &report.input, rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::app::usecase::{self, Input};
    use crate::domain::definitions::Definitions;
    use crate::domain::fact::Records;
    use crate::domain::fact::tests::{judgement, trial};
    use crate::domain::slice::Slice;

    fn input() -> Input {
        let trials = vec![
            trial("t1", "u1", "implement", 1),
            trial("t2", "u2", "implement", 2),
        ];
        let judgements = vec![
            judgement("review", "u1", true, 3),
            judgement("review", "u2", false, 4),
        ];
        Input {
            records: Records::new(trials, judgements).unwrap(),
            summary: InputSummary {
                lines_read: 4,
                ..InputSummary::default()
            },
        }
    }

    #[test]
    fn the_text_and_the_json_of_a_report_carry_the_same_figures() {
        let input = input();
        let definitions = Definitions::defaults_for(&input.records);
        let report = usecase::report(&input, &definitions, &Slice::whole());
        let text = report_text(&report);
        assert!(
            text.starts_with("slice: whole\ninput: 4 lines read, 0 unread\n"),
            "{text}"
        );
        assert!(text.contains("review v1: 1/2  rate 0.500"), "{text}");
        assert!(text.contains("cannot tell"), "{text}");
        let json: Value = serde_json::from_str(&report_json(&report).unwrap()).unwrap();
        assert_eq!(json["v"], 1);
        assert_eq!(json["command"], "report");
        assert_eq!(json["rows"][0]["metric"], "review");
        assert_eq!(json["rows"][0]["kind"], "rate");
        assert_eq!(json["rows"][0]["estimate"]["good"], 1);
        assert_eq!(json["rows"][0]["standing"], "cannot_tell");
        assert_eq!(json["rows"][1]["kind"], "value");
        assert_eq!(json["input"]["lines_read"], 4);
    }

    #[test]
    fn a_report_without_charts_or_experiments_says_so() {
        let input = input();
        let definitions = Definitions::defaults_for(&input.records);
        let charts = usecase::chart(&input, &definitions, &Slice::whole());
        assert!(chart_text(&charts).contains("no chart is defined"));
        let compared =
            usecase::compare_experiments(&input, &definitions, &Slice::whole(), None).unwrap();
        assert!(compare_text(&compared).contains("no experiment is defined"));
        let json: Value = serde_json::from_str(&compare_json(&compared).unwrap()).unwrap();
        assert_eq!(json["rows"], json!([]));
        // No run without a cost: the key is left out, as before.
        assert!(json["input"].get("unpriced_runs").is_none());
    }

    #[test]
    fn an_analysis_is_printed_from_its_finding_alone() {
        let input = input();
        let definitions = Definitions::defaults_for(&input.records);
        let report = usecase::analyse_one(
            &input,
            &definitions,
            &Slice::whole(),
            "wilson",
            std::collections::BTreeMap::new(),
            &crate::domain::metric::MetricId::new("review").unwrap(),
            None,
        )
        .unwrap();
        let text = analysis_text(&report);
        assert!(
            text.contains(
                "review v1 wilson: cannot tell: the interval holds the baseline (cannot_tell)"
            ),
            "{text}"
        );
        assert!(text.contains("    good: 1/2\n"), "{text}");
        assert!(text.contains("    rate: 0.500\n"), "{text}");
        assert!(text.contains("    interval: 95% ["), "{text}");
        let json: Value = serde_json::from_str(&analysis_json(&report).unwrap()).unwrap();
        assert_eq!(json["v"], 1);
        assert_eq!(json["command"], "analyse");
        let row = &json["rows"][0];
        assert_eq!(row["method"], "wilson");
        assert_eq!(row["target"], json!({"kind": "metric", "id": "review"}));
        assert_eq!(row["evidence"]["state"], "enough");
        assert_eq!(
            row["figures"][0],
            json!({"label": "good", "kind": "fraction", "part": 1, "whole": 2})
        );
        assert_eq!(row["figures"][1]["unit"], "proportion");
        assert_eq!(row["conclusion"]["code"], "cannot_tell");
    }

    #[test]
    fn a_number_is_printed_by_its_unit_alone() {
        // Two figures that would print alike are printed by their unit all the
        // same, whatever else is in the list.
        let figures = [
            Labelled {
                label: "median".to_owned(),
                quantity: Quantity::scalar(2.5004, Unit::Number),
            },
            Labelled {
                label: "limit".to_owned(),
                quantity: Quantity::scalar(2.5, Unit::Number),
            },
            Labelled {
                label: "change".to_owned(),
                quantity: Quantity::scalar(2.04, Unit::Points),
            },
            Labelled {
                label: "other change".to_owned(),
                quantity: Quantity::scalar(2.0400000001, Unit::Points),
            },
        ];
        let text = figures_text(&figures, "");
        assert_eq!(
            text,
            "median: 2.500\nlimit: 2.500\nchange: +2.0pt\nother change: +2.0pt\n"
        );
        assert_eq!(
            quantity_text(&Quantity::interval95(-1.24, 3.0, Unit::Percent)),
            "95% [-1.2%, +3.0%]"
        );
    }

    #[test]
    fn a_ratio_near_1_shows_which_side_of_1_it_is_on() {
        assert_eq!(scalar_text(1.0, Unit::Ratio), "1.000");
        assert_eq!(scalar_text(0.937, Unit::Ratio), "0.937");
        assert_eq!(scalar_text(1.0004, Unit::Ratio), "1.0004");
        assert_eq!(scalar_text(0.99996, Unit::Ratio), "0.99996");
        assert_eq!(scalar_text(1.000_000_3, Unit::Ratio), "1.0000003");
        assert_eq!(
            quantity_text(&Quantity::interval95(0.999_98, 1.000_02, Unit::Ratio)),
            "95% [0.99998, 1.00002]"
        );
        // Beyond 12 decimals the number is printed as it is.
        assert_eq!(
            scalar_text(1.0 + 1e-14, Unit::Ratio),
            format!("{}", 1.0 + 1e-14)
        );
        // A proportion or a number near 1 keeps its 3 decimals.
        assert_eq!(scalar_text(0.9999, Unit::Proportion), "1.000");
        assert_eq!(scalar_text(1.0004, Unit::Number), "1.000");
    }

    #[test]
    fn a_small_value_of_a_metric_keeps_three_significant_figures() {
        for (value, text) in [
            // At or above 0.1, and 0: three decimals, as before.
            (0.0, "0.000"),
            (0.1, "0.100"),
            (0.5, "0.500"),
            (1.0, "1.000"),
            (137_998.0, "137998.000"),
            (-2.5, "-2.500"),
            // Below 0.1: the decimals that show three significant figures.
            (0.05, "0.0500"),
            (0.015, "0.0150"),
            (0.004, "0.00400"),
            (0.0004, "0.000400"),
            (-0.004, "-0.00400"),
            // Just under a power of ten: three figures after rounding.
            (0.09996, "0.100"),
            (0.009_999_6, "0.0100"),
            (0.0996, "0.0996"),
            // Never more than 12 decimals.
            (1e-14, "0.000000000000"),
        ] {
            assert_eq!(amount_text(value), text, "{value}");
        }
        assert_ne!(amount_text(0.0004), amount_text(0.004));
        assert_eq!(amount(None), "-");
        assert_eq!(amount(Some(0.004)), "0.00400");
    }

    #[test]
    fn a_run_without_a_cost_is_printed_with_why() {
        let mut input = input();
        input.summary.unpriced.push(crate::app::ports::Unpriced {
            run: crate::domain::fact::RunKey::new("r2").unwrap(),
            reason: "the price table holds no price for the model m".to_owned(),
        });
        let definitions = Definitions::defaults_for(&input.records);
        let report = usecase::report(&input, &definitions, &Slice::whole());
        assert!(
            report_text(&report).contains("no cost for the run r2: the price table holds no price"),
            "{}",
            report_text(&report)
        );
        let json: Value = serde_json::from_str(&report_json(&report).unwrap()).unwrap();
        assert_eq!(json["input"]["unpriced_runs"][0]["run"], "r2");
    }

    /// Every value of a key `state`, at any depth of a JSON value.
    fn states(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                for (key, inner) in map {
                    if let Some(text) = inner.as_str().filter(|_| key == "state") {
                        found.push(text.to_owned());
                    }
                    states(inner, found);
                }
            }
            Value::Array(items) => {
                for item in items {
                    states(item, found);
                }
            }
            _ => {}
        }
    }

    const REFERENCE: [f64; 8] = [10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];

    fn xmr(after: &[f64], scale: Scale) -> ValueChart {
        let mut values = REFERENCE.to_vec();
        values.extend_from_slice(after);
        ValueChart::of(
            &crate::domain::metric::tests::cost_series(&values),
            &crate::domain::chart::ReferencePeriod::First(8),
            scale,
        )
    }

    #[test]
    fn the_json_of_an_xmr_chart_never_says_signal() {
        // 30 is beyond the limits: the first point to look at, the latest and
        // the state at the end.
        let chart = xmr(&[11.0, 30.0], Scale::Linear);
        let json = serde_json::to_value(value_chart_dto(&chart)).unwrap();
        assert_eq!(json["state"], "look_at");
        assert_eq!(json["signals"]["at_end"]["state"], "look_at");
        assert_eq!(json["signals"]["at_end"]["rule"], "beyond_limits");
        assert!(json["signals"].get("end_statistic").is_none());
        let mut found = Vec::new();
        states(&json, &mut found);
        assert_eq!(found.len(), 2, "{json}");
        assert!(found.iter().all(|state| state != "signal"), "{json}");
        let text = value_chart_text(&chart, ChartOrigin::CommandLine);
        assert!(
            text.contains("; at the end: a point to look at at point 2 looked at"),
            "{text}"
        );
        assert!(!text.contains("signal at"), "{text}");
    }

    #[test]
    fn a_rate_chart_gives_its_statistic_at_the_end() {
        use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
        use crate::domain::fact::Rate;
        // One failure in five: each climb of the statistic falls back to 0.
        let verdicts: Vec<bool> = (0..60).map(|i| i % 5 != 0).collect();
        let spec = CusumSpec::new(
            ReferenceRate::Declared(Rate::new(0.2).unwrap()),
            Rate::new(0.4).unwrap(),
            370.0,
        )
        .unwrap();
        let chart = RateChart::of(
            &crate::domain::metric::tests::rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &spec,
        )
        .unwrap();
        let text = rate_chart_text(&chart, ChartOrigin::CommandLine);
        assert!(
            text.ends_with("\n    signals: 0; at the end: in control, statistic 0.000"),
            "{text}"
        );
        let json = serde_json::to_value(rate_chart_dto(&chart)).unwrap();
        assert_eq!(json["signals"]["at_end"]["state"], "in_control");
        assert_eq!(json["signals"]["end_statistic"], 0.0);
    }

    #[test]
    fn a_shortened_default_baseline_says_so_in_both_forms() {
        use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
        use crate::domain::fact::Rate;
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        let default = ReferencePeriod::Default(crate::domain::definitions::DEFAULT_BASELINE_RATE);
        // 74 points: a tenth is held at the least of 100, which takes half,
        // 37.
        let verdicts: Vec<bool> = (0..74).map(|i| i % 5 != 0).collect();
        let chart = RateChart::of(
            &crate::domain::metric::tests::rate_series(&verdicts),
            &default,
            &spec,
        )
        .unwrap();
        let text = rate_chart_text(&chart, ChartOrigin::CommandLine);
        assert!(
            text.contains("\n    baseline: 37 points (a tenth of the series, at least 100), from "),
            "{text}"
        );
        assert!(
            text.contains(
                "; shortened from 100 to 37: the series has 74 points; fix it with --baseline-first or --baseline-until"
            ),
            "{text}"
        );
        let json = serde_json::to_value(rate_chart_dto(&chart)).unwrap();
        assert_eq!(json["baseline"]["points"], 37);
        assert_eq!(json["baseline"]["shortened_from"], 100);
        assert_eq!(json["baseline"]["chosen"], "tenth_below_least");
        assert!(json["baseline"].get("far_from_rest").is_none(), "{json}");
        // 30 points: half is under the 20 a p0 needs.
        let short = RateChart::of(
            &crate::domain::metric::tests::rate_series(&[true; 30]),
            &default,
            &spec,
        )
        .unwrap();
        let text = rate_chart_text(&short, ChartOrigin::CommandLine);
        assert!(
            text.starts_with("too short to chart: it has 30 points and needs 40; the default baseline is half the series and needs at least 20 points: give one with --baseline-first or --baseline-until"),
            "{text}"
        );
        // A baseline given by hand says nothing of how it was chosen.
        let given = RateChart::of(
            &crate::domain::metric::tests::rate_series(&verdicts),
            &ReferencePeriod::First(37),
            &spec,
        )
        .unwrap();
        let text = rate_chart_text(&given, ChartOrigin::CommandLine);
        assert!(text.contains("\n    baseline: 37 points, from "), "{text}");
        let json = serde_json::to_value(rate_chart_dto(&given)).unwrap();
        assert!(json["baseline"].get("chosen").is_none(), "{json}");
    }

    #[test]
    fn a_p_chart_with_no_centre_names_the_rule_of_the_limits_asked_for() {
        use crate::domain::chart::PeriodSpec;
        use crate::domain::period::{DerivedKey, UtcOffset};
        // A chart too short to have a centre: no limits were used yet.
        let short = |limits: LimitsChoice| PChart {
            spec: PeriodSpec::new(DerivedKey::Day, 20)
                .unwrap()
                .with_limits(limits),
            offset: UtcOffset::UTC,
            centre: None,
            reference_periods: 0,
            reference_units: 0,
            reference_range: None,
            looked_at: 0,
            rows: Vec::new(),
            state: RateState::TooShort { have: 1, need: 2 },
            signals: None,
            default_baseline: None,
            limits_used: None,
        };
        let laney = period_chart_text(&short(LimitsChoice::Laney), ChartOrigin::CommandLine);
        assert!(
            laney.contains(": Laney's p′ limits of a period of n units p ± 3 s sqrt(p (1 - p) / n), clipped to [0, 1]; a period of fewer than 20 units is not judged\n"),
            "{laney}"
        );
        assert!(!laney.contains("\n    limits:"), "{laney}");
        let auto = period_chart_text(&short(LimitsChoice::Auto), ChartOrigin::CommandLine);
        assert!(
            auto.contains(": limits chosen by auto once the reference is drawn (laney from 6 judged reference periods, binomial below); a period of fewer than 20 units is not judged\n"),
            "{auto}"
        );
        assert!(!auto.contains("sqrt"), "{auto}");
        let binomial = period_chart_text(&short(LimitsChoice::Binomial), ChartOrigin::CommandLine);
        assert!(
            binomial.contains(
                ": limits of a period of n units p ± 3 sqrt(p (1 - p) / n), clipped to [0, 1];"
            ),
            "{binomial}"
        );
    }

    #[test]
    fn a_reference_too_short_names_the_options_or_the_keys_by_its_origin() {
        use crate::domain::chart::{CusumSpec, ReferencePeriod, ReferenceRate};
        use crate::domain::fact::Rate;
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        // A moment before the fifth point: four reference points of 20.
        let chart = RateChart::of(
            &crate::domain::metric::tests::rate_series(&[true; 30]),
            &ReferencePeriod::Until(crate::domain::fact::Timestamp::from_millis(4001)),
            &spec,
        )
        .unwrap();
        assert_eq!(
            rate_chart_text(&chart, ChartOrigin::CommandLine)
                .lines()
                .next(),
            Some(
                "the reference period holds 4 points and needs 20; change it with --baseline-first or --baseline-until"
            )
        );
        assert_eq!(
            rate_chart_text(&chart, ChartOrigin::DefinitionsFile)
                .lines()
                .next(),
            Some(
                "the reference period holds 4 points and needs 20; change \"reference\" of the chart in the definitions file"
            )
        );
    }

    #[test]
    fn a_rate_chart_gives_its_baseline_and_its_count_against_chance_in_both_forms() {
        use crate::domain::chart::{CusumSpec, ReferencePeriod, Sides};
        use crate::domain::fact::Rate;
        let mut verdicts: Vec<bool> = (0..200).map(|i| i % 5 != 0).collect();
        verdicts.extend(vec![true; 200]);
        let spec = CusumSpec::from_keys(
            Some(Rate::new(0.2).unwrap()),
            Sides::Both,
            Some(Rate::new(0.4).unwrap()),
            Some(Rate::new(0.1).unwrap()),
            None,
        )
        .unwrap();
        let chart = RateChart::of(
            &crate::domain::metric::tests::rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &spec,
        )
        .unwrap();
        let text = rate_chart_text(&chart, ChartOrigin::CommandLine);
        assert!(text.starts_with("SIGNAL at point "), "{text}");
        assert!(text.contains("the rate of failure fell"), "{text}");
        assert!(
            text.contains("\n    lower Bernoulli CUSUM (a fall of the rate of failure, p1 below p0): p0 0.200, p1 0.100,"),
            "{text}"
        );
        assert!(text.contains("\n    upper side: signals 0"), "{text}");
        assert!(
            text.contains("\n    baseline: no points; centre p0 0.200"),
            "{text}"
        );
        assert!(
            text.contains(
                "\n    false signals expected by chance at the average run length reached: "
            ),
            "{text}"
        );
        let json = serde_json::to_value(rate_chart_dto(&chart)).unwrap();
        assert_eq!(json["rule"], "lower_above_limit");
        assert_eq!(json["sides"].as_array().unwrap().len(), 2);
        assert_eq!(json["sides"][1]["design"]["side"], "lower");
        assert_eq!(json["sides"][0]["signals"], 0);
        assert_eq!(json["baseline"]["centre"], 0.2);
        assert!(json["false_signals"]["expected"].is_number(), "{json}");
        let read = chart.false_signals().copied().unwrap();
        assert_eq!(json["false_signals"]["count"], read.count());
        // A declared baseline is never said to be shortened.
        assert!(json["baseline"].get("shortened_from").is_none(), "{json}");
        assert!(!text.contains("shortened from"), "{text}");
        // Two sides: no single statistic at the end.
        assert!(json["signals"].get("end_statistic").is_none());
    }

    #[test]
    fn a_finding_that_is_not_representative_says_why_in_every_form() {
        use crate::app::usecase::Split;
        use crate::domain::metric::MetricId;
        // Two groups of six; in `a` the two bad units carry no cost.
        let key = crate::domain::fact::ConditionKey::new("group").unwrap();
        let mut trials = Vec::new();
        let mut judgements = Vec::new();
        for index in 0..12_i64 {
            let unit = format!("u{index:02}");
            let mut one = trial(&format!("t{index:02}"), &unit, "implement", index * 10);
            let group = if index < 6 { "a" } else { "b" };
            let good = index % 6 < 4;
            one.conditions.insert(key.clone(), group.to_owned());
            if group == "a" && !good {
                one.cost = crate::domain::fact::Measure::Absent(
                    crate::domain::fact::AbsentReason::new("not recorded").unwrap(),
                );
            }
            trials.push(one);
            judgements.push(judgement("review", &unit, good, index * 10 + 1));
        }
        let input = Input {
            records: Records::new(trials, judgements).unwrap(),
            summary: InputSummary::default(),
        };
        let definitions = Definitions::defaults_for(&input.records);
        let split = Split {
            condition: key,
            reference: "a".to_owned(),
            other: "b".to_owned(),
            cost: None,
        };
        let given = std::collections::BTreeMap::from([
            (
                "value_metric".to_owned(),
                crate::domain::analysis::Param::Text("cost".to_owned()),
            ),
            (
                "needed".to_owned(),
                crate::domain::analysis::Param::Number(1.0),
            ),
            (
                "draws".to_owned(),
                crate::domain::analysis::Param::Number(200.0),
            ),
        ]);
        let report = usecase::analyse_one(
            &input,
            &definitions,
            &Slice::whole(),
            "utility",
            given,
            &MetricId::new("review").unwrap(),
            Some(&split),
        )
        .unwrap();
        let full = analysis_text(&report);
        let compact = analysis_compact_text(&report);
        let reason = "every bad unit of the group a (2) carries no value";
        for text in [&full, &compact] {
            assert!(text.contains("not representative: "), "{text}");
            assert!(text.contains(reason), "{text}");
        }
        assert!(
            full.contains("        units left out for the value: 2\n"),
            "{full}"
        );
        assert!(full.contains("        bad among them: 2\n"), "{full}");
        assert!(
            compact.contains("units left out for the value 2, bad among them 2"),
            "{compact}"
        );
        assert!(full.contains("    left-out margin: 0.050\n"), "{full}");
        let json: Value = serde_json::from_str(&analysis_json(&report).unwrap()).unwrap();
        let row = &json["rows"][0];
        assert_eq!(row["evidence"]["state"], "unrepresentative");
        assert!(row["evidence"]["reason"].as_str().unwrap().contains(reason));
        assert!(row["conclusion"].is_null());
    }

    #[test]
    fn the_limits_of_an_xmr_chart_carry_the_lower_limit_as_computed() {
        let chart = xmr(&[11.0], Scale::Linear);
        let json = serde_json::to_value(value_chart_dto(&chart)).unwrap();
        // Mean 11.375, mean moving range 10/7: 11.375 - 2.66 x 10/7.
        let computed = json["limits"]["lower_computed"].as_f64().unwrap();
        assert!((computed - 7.575).abs() < 1e-9, "{json}");
        assert_eq!(json["limits"]["lower"], json["limits"]["lower_computed"]);
    }

    #[test]
    fn the_limit_of_the_range_is_a_factor_on_the_log_scale() {
        // Linear: 3.267 x 10/7 = 4.667, an amount of the value.
        let linear = value_chart_text(&xmr(&[11.0], Scale::Linear), ChartOrigin::CommandLine);
        assert!(linear.contains(", limit of the range 4.667\n"), "{linear}");
        assert!(!linear.contains('×'), "{linear}");
        let log = value_chart_text(&xmr(&[11.0], Scale::Log), ChartOrigin::CommandLine);
        assert!(log.contains(", limit of the range ×"), "{log}");
    }

    /// Twelve units in two groups, `a` (8, 6 good) and `b` (4, 1 good),
    /// costing 1 to 12.
    fn grouped_input() -> Input {
        let key = crate::domain::fact::ConditionKey::new("group").unwrap();
        let mut trials = Vec::new();
        let mut judgements = Vec::new();
        for index in 0..12_i64 {
            let unit = format!("u{index:02}");
            let mut one = trial(&format!("t{index:02}"), &unit, "implement", index * 10);
            let group = if index < 8 { "a" } else { "b" };
            one.conditions.insert(key.clone(), group.to_owned());
            one.cost = crate::domain::fact::Measure::Present(
                crate::domain::fact::Amount::new((index + 1) as f64).unwrap(),
            );
            trials.push(one);
            let good = if index < 8 { index < 6 } else { index == 8 };
            judgements.push(judgement("review", &unit, good, index * 10 + 1));
        }
        Input {
            records: Records::new(trials, judgements).unwrap(),
            summary: InputSummary {
                lines_read: 24,
                ..InputSummary::default()
            },
        }
    }

    #[test]
    fn the_compact_form_carries_every_figure_of_each_shape_on_fewer_lines() {
        use crate::app::usecase::Split;
        use crate::domain::metric::MetricId;
        let input = grouped_input();
        let definitions = Definitions::defaults_for(&input.records);
        let review = MetricId::new("review").unwrap();
        let cost = MetricId::new("cost").unwrap();
        let split = Split {
            condition: crate::domain::fact::ConditionKey::new("group").unwrap(),
            reference: "a".to_owned(),
            other: "b".to_owned(),
            cost: None,
        };
        let shapes: [(&str, &MetricId, Option<&Split>); 4] = [
            ("wilson", &review, None),
            ("summary", &cost, None),
            ("newcombe", &review, Some(&split)),
            ("by-factor", &review, None),
        ];
        for (method, metric, split) in shapes {
            let report = usecase::analyse_one(
                &input,
                &definitions,
                &Slice::whole(),
                method,
                std::collections::BTreeMap::new(),
                metric,
                split,
            )
            .unwrap();
            let full = analysis_text(&report);
            let compact = analysis_compact_text(&report);
            let finding = &report.rows[0].finding;
            let every = finding
                .figures()
                .iter()
                .chain(finding.parts().iter().flat_map(|part| &part.figures));
            for figure in every {
                let value = quantity_text(&figure.quantity);
                assert!(
                    full.contains(&format!("{}: {value}", figure.label)),
                    "{method}: {full}"
                );
                assert!(
                    compact.contains(&format!("{} {value}", figure.label)),
                    "{method}: {compact}"
                );
            }
            for part in finding.parts() {
                assert!(
                    compact.contains(&format!("\n    {}: ", part.heading)),
                    "{method}: {compact}"
                );
            }
            assert!(compact.lines().count() < full.lines().count(), "{method}");
        }
        // The shape of a line: the example of the issue.
        let report = usecase::analyse_one(
            &input,
            &definitions,
            &Slice::whole(),
            "by-factor",
            std::collections::BTreeMap::new(),
            &review,
            None,
        )
        .unwrap();
        let compact = analysis_compact_text(&report);
        assert!(
            compact.contains("\n    group = a: good 6/8, rate 0.750, interval 95% ["),
            "{compact}"
        );
        assert!(
            compact
                .contains("review v1 by-factor: units 12, group: highest minus lowest +50.0pt\n"),
            "{compact}"
        );
    }

    #[test]
    fn a_report_by_a_key_has_a_line_a_metric_and_group_and_says_it_was_split_after_the_fact() {
        let input = grouped_input();
        let definitions = Definitions::defaults_for(&input.records);
        let key = crate::domain::fact::ConditionKey::new("group").unwrap();
        let by = usecase::report_by(&input, &definitions, &Slice::whole(), &key, 1).unwrap();
        let text = report_by_text(&by);
        assert!(
            text.contains(
                "by group (groups split after the fact: a difference here says nothing about cause)\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("review v1, group = a: 6/8  rate 0.750"),
            "{text}"
        );
        assert!(
            text.contains("review v1, group = b: 1/4  rate 0.250"),
            "{text}"
        );
        // a: 1 to 8, sum 36, mean 4.5; p90 at 7 x 0.9 = 6.3: 7.3.
        assert!(
            text.contains("cost v1, group = a: n 8  median 4.500  max 8.000  sum 36.000  mean 4.500  p90 7.300  ("),
            "{text}"
        );
        let json: Value = serde_json::from_str(&report_by_json(&by).unwrap()).unwrap();
        assert_eq!(json["command"], "report");
        assert_eq!(json["by"]["condition"], "group");
        assert_eq!(json["by"]["assignment"], "after_the_fact");
        assert_eq!(json["by"]["groups"][0]["kind"], "value");
        assert_eq!(json["rows"].as_array().unwrap().len(), 6);
        assert_eq!(json["rows"][0]["group"]["value"], "a");
        assert_eq!(json["rows"][0]["kind"], "rate");
        assert_eq!(json["rows"][2]["metric"], "cost");
        assert_eq!(json["rows"][2]["sum"], 36.0);
        // The whole: 1 to 12, sum 78; p90 at 11 x 0.9 = 9.9, between 10 and
        // 11: 10.9; the largest tenth (the 1 unit of 12) carries 12/78.
        let whole = usecase::report(&input, &definitions, &Slice::whole());
        let text = report_text(&whole);
        assert!(
            text.contains(
                "sum 78.000  mean 6.500  p90 10.900  share of the largest tenth 0.154  ("
            ),
            "{text}"
        );
        let json: Value = serde_json::from_str(&report_json(&whole).unwrap()).unwrap();
        assert_eq!(json["rows"][1]["sum"], 78.0);
        assert!(json["rows"][1]["largest_tenth_share"].is_number());
    }

    #[test]
    fn the_trials_left_out_for_their_id_are_counted_apart() {
        let mut input = input();
        let definitions = Definitions::defaults_for(&input.records);
        let plain = usecase::report(&input, &definitions, &Slice::whole());
        let json: Value = serde_json::from_str(&report_json(&plain).unwrap()).unwrap();
        // Without such lines nothing changes.
        assert!(json["input"].get("repeated_trials").is_none());
        assert!(!report_text(&plain).contains("of them"));
        for (line, reason) in [(5, "the same trial again"), (6, "another trial")] {
            input.summary.unread.push(crate::app::ports::Unread {
                source: "records.jsonl".to_owned(),
                line,
                reason: reason.to_owned(),
            });
        }
        input.summary.repeated_trials = 1;
        input.summary.conflicting_trials = 1;
        let report = usecase::report(&input, &definitions, &Slice::whole());
        let text = report_text(&report);
        assert!(
            text.contains(
                "input: 4 lines read, 2 unread (of them 1 the same trial again, 1 another trial under a used id)\n"
            ),
            "{text}"
        );
        let notice = unread_text(&input.summary, UnreadListing::First);
        assert!(
            notice.ends_with(
                "2 lines were not read (of them 1 the same trial again, 1 another trial under a used id)\n"
            ),
            "{notice}"
        );
        let json: Value = serde_json::from_str(&report_json(&report).unwrap()).unwrap();
        assert_eq!(json["input"]["repeated_trials"], 1);
        assert_eq!(json["input"]["conflicting_trials"], 1);
    }

    #[test]
    fn an_agreement_is_printed_from_its_finding() {
        let input = input();
        let review = crate::domain::fact::Lens::new("review").unwrap();
        let report = usecase::agree(
            &input,
            &Slice::whole(),
            "agreement",
            std::collections::BTreeMap::new(),
            &review,
            &review,
        )
        .unwrap();
        let text = agreement_text(&report);
        assert!(
            text.contains("lenses review and review agreement: too few: 2 of the 20 needed"),
            "{text}"
        );
        assert!(text.contains("    first: review:\n"), "{text}");
        assert!(text.contains("(units 2: counted 2, "), "{text}");
        let json: Value = serde_json::from_str(&agreement_json(&report).unwrap()).unwrap();
        assert_eq!(json["command"], "agree");
        let row = &json["rows"][0];
        assert_eq!(
            row["lenses"],
            json!({"first": "review", "second": "review"})
        );
        assert_eq!(row["method"], "agreement");
        assert_eq!(row["evidence"]["state"], "too_few");
        assert_eq!(row["counts"]["counted"], 2);
    }

    /// [`grouped_input`] with no duration recorded, and a cost in the group
    /// `a` only.
    fn input_without_durations() -> Input {
        let mut input = grouped_input();
        let (mut trials, judgements) = input.records.into_parts();
        let absent = || {
            crate::domain::fact::Measure::Absent(
                crate::domain::fact::AbsentReason::new("not recorded").unwrap(),
            )
        };
        for (index, one) in trials.iter_mut().enumerate() {
            one.duration = absent();
            if index >= 8 {
                one.cost = absent();
            }
        }
        input.records = Records::new(trials, judgements).unwrap();
        input
    }

    #[test]
    fn a_metric_with_no_counted_unit_is_left_out_of_the_text_and_named_and_the_json_keeps_it() {
        let input = input_without_durations();
        let definitions = Definitions::defaults_for(&input.records);
        let closing =
            "metrics left out, no unit of the slice counted: duration v1 (--json gives them)\n";
        let whole = usecase::report(&input, &definitions, &Slice::whole());
        let text = report_text(&whole);
        assert!(!text.contains("duration v1:"), "{text}");
        assert!(text.contains("review v1: 7/12"), "{text}");
        assert!(text.contains("cost v1: n 8  "), "{text}");
        assert!(text.ends_with(closing), "{text}");
        let json: Value = serde_json::from_str(&report_json(&whole).unwrap()).unwrap();
        let rows = json["rows"].as_array().unwrap();
        let duration = rows.iter().find(|row| row["metric"] == "duration").unwrap();
        assert_eq!(duration["counts"]["counted"], 0, "{json}");
        assert_eq!(duration["counts"]["absent_value"], 12, "{json}");
        // By a key: the cost has counted units in `a` alone, so both of its
        // rows stay, the row of `b` with n 0; duration has none in any group.
        let key = crate::domain::fact::ConditionKey::new("group").unwrap();
        let by = usecase::report_by(&input, &definitions, &Slice::whole(), &key, 1).unwrap();
        for text in [report_by_text(&by), report_by_compact_text(&by)] {
            let before = text.strip_suffix(closing).unwrap();
            assert!(!before.contains("duration v1"), "{text}");
            assert!(before.contains("cost v1"), "{text}");
        }
        assert!(
            report_by_text(&by).contains("cost v1, group = b: n 0  median -"),
            "{}",
            report_by_text(&by)
        );
        let json: Value = serde_json::from_str(&report_by_json(&by).unwrap()).unwrap();
        // Three metrics, two groups: nothing dropped.
        assert_eq!(json["rows"].as_array().unwrap().len(), 6, "{json}");
        assert_eq!(json["rows"][4]["metric"], "duration", "{json}");
        // Without such a metric there is no closing line.
        let full = grouped_input();
        let report = usecase::report(
            &full,
            &Definitions::defaults_for(&full.records),
            &Slice::whole(),
        );
        assert!(!report_text(&report).contains("left out"));
    }

    /// An input summary with `lines` unread lines of each reason given, the
    /// reasons taking turns, line after line.
    fn unread_summary(reasons: &[(&str, usize)]) -> InputSummary {
        let mut summary = InputSummary {
            lines_read: 10,
            ..InputSummary::default()
        };
        let mut line = 0;
        let most = reasons.iter().map(|(_, count)| *count).max().unwrap_or(0);
        for round in 0..most {
            for (reason, count) in reasons {
                if round < *count {
                    line += 1;
                    summary.unread.push(crate::app::ports::Unread {
                        source: "records.jsonl".to_owned(),
                        line,
                        reason: (*reason).to_owned(),
                    });
                }
            }
        }
        summary
    }

    #[test]
    fn the_unread_lines_are_counted_by_reason_with_the_first_three_of_each() {
        // Lines 1, 3, 5, 6 and 7 are "not JSON", 2 and 4 "no version".
        let summary = unread_summary(&[("not JSON", 5), ("no version (\"v\")", 2)]);
        let notice = unread_text(&summary, UnreadListing::First);
        assert_eq!(
            notice,
            "5 lines not read: not JSON (at records.jsonl:1, records.jsonl:3, records.jsonl:5 and 2 more)\n\
             2 lines not read: no version (\"v\") (at records.jsonl:2, records.jsonl:4)\n\
             7 lines were not read; --unread all lists every line\n"
        );
        let all = unread_text(&summary, UnreadListing::All);
        assert_eq!(all.lines().count(), 8, "{all}");
        assert!(all.starts_with("records.jsonl:1: not read: not JSON\nrecords.jsonl:2: not read: no version (\"v\")\n"), "{all}");
        assert!(all.ends_with("\n7 lines were not read\n"), "{all}");
        // Three of a reason are all named, and nothing says more.
        let three = unread_summary(&[("not JSON", 3)]);
        assert_eq!(
            unread_text(&three, UnreadListing::First),
            "3 lines not read: not JSON (at records.jsonl:1, records.jsonl:2, records.jsonl:3)\n\
             3 lines were not read\n"
        );
        let one = unread_summary(&[("not JSON", 1)]);
        assert_eq!(
            unread_text(&one, UnreadListing::First),
            "1 line not read: not JSON (at records.jsonl:1)\n\
             1 line was not read\n"
        );
        assert!(
            unread_text(&one, UnreadListing::All).ends_with("\n1 line was not read\n"),
            "{}",
            unread_text(&one, UnreadListing::All)
        );
        assert_eq!(
            unread_text(&InputSummary::default(), UnreadListing::First),
            ""
        );
    }

    #[test]
    fn the_compact_form_of_a_report_by_a_key_holds_the_figures_of_the_long_form() {
        let input = grouped_input();
        let definitions = Definitions::defaults_for(&input.records);
        let key = crate::domain::fact::ConditionKey::new("group").unwrap();
        let by = usecase::report_by(&input, &definitions, &Slice::whole(), &key, 1).unwrap();
        let long = report_by_text(&by);
        let compact = report_by_compact_text(&by);
        // One row a group, under two lines of headings.
        let heading = by_heading_text(&by);
        let table: Vec<&str> = compact
            .split_once(heading.as_str())
            .unwrap()
            .1
            .lines()
            .collect();
        assert_eq!(table.len(), 2 + by.groups.len() + 1, "{compact}");
        assert!(
            table[0].contains("review v1") && table[0].contains("cost v1"),
            "{compact}"
        );
        for name in ["good/total", "rate", "95%", "n", "median", "p90", "sum"] {
            assert!(
                table[1].split_whitespace().any(|cell| cell == name),
                "{name}: {compact}"
            );
        }
        for (index, group) in by.groups.iter().enumerate() {
            let heading = group.heading(key.as_str());
            let line = table[2 + index];
            assert!(line.starts_with(&heading), "{compact}");
            let mut cells = Vec::new();
            for row in by.rows.iter().filter(|row| &row.group == group) {
                // The same figures, word for word, in the long form.
                let figures = compact_cells(&row.measurement.figure);
                let long_line = long
                    .lines()
                    .find(|line| line.starts_with(&format!("{}, {heading}: ", row.measurement.key)))
                    .unwrap();
                match row.measurement.figure {
                    Figure::Rate { .. } => assert!(
                        long_line.contains(&format!(
                            "{}  rate {}  95% {}",
                            figures[0], figures[1], figures[2]
                        )),
                        "{long_line}"
                    ),
                    Figure::Value(_) => assert!(
                        long_line.contains(&format!("n {}  median {}", figures[0], figures[1]))
                            && long_line.contains(&format!("sum {}", figures[3]))
                            && long_line.contains(&format!("p90 {}", figures[2])),
                        "{long_line}"
                    ),
                }
                cells.extend(figures);
            }
            // The row holds them in the order of the metrics.
            let row: Vec<&str> = line[heading.len()..]
                .split("  ")
                .map(str::trim)
                .filter(|cell| !cell.is_empty())
                .collect();
            assert_eq!(row, cells, "{compact}");
        }
        // a: 6/8, rate 0.750; b: 1/4; cost of a: 8 units, sum 36.
        assert!(
            table[2].contains("6/8") && table[2].contains("0.750") && table[2].contains("36.000"),
            "{compact}"
        );
        assert!(table[3].contains("1/4"), "{compact}");
        // The counts of each metric over every group: the units of the slice.
        assert_eq!(
            *table.last().unwrap(),
            "over every group: review v1 units 12: counted 12, no judgement 0, absent value 0; \
             cost v1 units 12: counted 12, no judgement 0, absent value 0; \
             duration v1 units 12: counted 12, no judgement 0, absent value 0"
        );
        assert!(compact.lines().count() < long.lines().count(), "{compact}");
    }

    #[test]
    fn the_methods_are_listed_with_their_shape() {
        let text = methods_text(crate::domain::analysis::METHODS);
        assert!(
            text.lines()
                .any(|line| line.starts_with("wilson ") && line.contains("a rate metric"))
        );
        assert!(text.lines().any(|line| line.starts_with("by-factor ")));
    }
}
