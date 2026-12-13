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
//!   without such lines prints as before.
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
//! `analyse --compact` is a second text form of an analysis, built from the
//! [`Finding`] alone as the first is: the conclusion and the finding's own
//! figures on one line (`label value, label value`), each part on one line
//! (`<heading>: label value, …`), then the notes and the counts.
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

use serde::Serialize;

use super::time;
use crate::app::usecase::{
    AgreementReport, AnalysisReport, AnalysisRow, ByReport, ChartReport, CompareKind,
    CompareReport, CompareRow, Episodes, InputSummary, Report,
};
use crate::domain::analysis::{Evidence, Finding, Labelled, Method, Quantity, Unit};
use crate::domain::chart::{
    AtEnd, Chart, CusumDesign, Episode, Raised, RateChart, RateRule, RateState, Scale, SignalPoint,
    Signals, ValueChart, ValueRule, ValueState, XmrLimits,
};
use crate::domain::compare::{CostUnits, Difference, ExperimentState, Outcome};
use crate::domain::definitions::{Drawn, Target};
use crate::domain::estimate::{Interval, RateEstimate, Standing};
use crate::domain::group::Group;
use crate::domain::metric::{Counts, Figure, Measurement};
use crate::domain::slice::Judged;

/// The version of the JSON form.
pub const JSON_VERSION: u32 = 1;

fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| format!("{value:.3}"))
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
            ", {} costs reached no trial (total {total:.3})",
            input.unattributed.len()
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

/// The unread lines of the input, one a line, for the error stream. Empty
/// when every line was read.
#[must_use]
pub fn unread_text(input: &InputSummary) -> String {
    let mut text = String::new();
    for unread in &input.unread {
        text.push_str(&format!(
            "{}:{}: not read: {}\n",
            unread.source, unread.line, unread.reason
        ));
    }
    if !input.unread.is_empty() {
        text.push_str(&format!(
            "{} lines were not read{}\n",
            input.unread.len(),
            seen_again_text(input)
        ));
    }
    text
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
    for row in &report.rows {
        text.push_str(&report_row_text(row));
    }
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
                number(summary.median),
                number(summary.max),
                number(summary.sum),
                number(summary.mean),
                number(summary.p90),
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
    for row in &report.rows {
        text.push_str(&format!(
            "{}, {}: {}\n",
            row.measurement.key,
            row.group.heading(report.key.as_str()),
            figure_text(&row.measurement)
        ));
    }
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

fn reference_too_short_text(have: usize, need: usize) -> String {
    format!(
        "the reference period holds {have} points and needs {need}; change the period in the definition"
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
        "centre {:.3}, limits {:.3}{held} to {:.3}, limit of the range {factor}{:.3}",
        limits.centre, limits.lower, limits.upper, limits.range_upper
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
) -> String {
    let latest = signals.latest.as_ref().map_or_else(String::new, |raised| {
        format!(", latest at {}", point_text(&raised.point))
    });
    let at_end = match (&signals.at_end, end_statistic) {
        (AtEnd::InControl, None) => "in control".to_owned(),
        (AtEnd::InControl, Some(statistic)) => format!("in control, statistic {statistic:.3}"),
        (AtEnd::InSignal(raised), _) => format!(
            "{in_signal} at {}: {}",
            point_text(&raised.point),
            rule_text(raised.rule)
        ),
    };
    format!(
        "\n    signals: {}{latest}; at the end: {at_end}",
        signals.count
    )
}

fn rate_chart_text(chart: &RateChart) -> String {
    let state = match &chart.state {
        RateState::InControl => format!(
            "in control. Nothing calls for action. ({} points looked at after a reference of {})",
            chart.looked_at, chart.reference_points
        ),
        RateState::Signal { point, rule } => {
            format!("SIGNAL at {}: {}", point_text(point), rule.words())
        }
        RateState::TooShort { have, need } => too_short_text(*have, *need),
        RateState::ReferenceTooShort { have, need } => reference_too_short_text(*have, *need),
    };
    let text = match &chart.design {
        Some(design) => format!(
            "{state}\n    Bernoulli CUSUM of the rate of failure: {}; statistic {:.3}",
            design_text(design),
            chart.statistic
        ),
        None => state,
    };
    match &chart.signals {
        Some(signals) => format!(
            "{text}{}",
            signals_text(signals, RateRule::words, RATE_AT_END, chart.end_statistic)
        ),
        None => text,
    }
}

fn value_chart_text(chart: &ValueChart) -> String {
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
        ValueState::TooShort { have, need } => too_short_text(*have, *need),
        ValueState::ReferenceTooShort { have, need } => reference_too_short_text(*have, *need),
    };
    let text = match &chart.limits {
        Some(limits) => format!(
            "{state}\n    XmR{}: {}",
            scale_text(chart),
            limits_text(limits, chart.scale)
        ),
        None => state,
    };
    match &chart.signals {
        Some(signals) => format!(
            "{text}{}",
            signals_text(signals, ValueRule::words, VALUE_AT_END, None)
        ),
        None => text,
    }
}

fn chart_row_text(row: &Drawn) -> String {
    let body = match &row.chart {
        Ok(Chart::Rate(chart)) => rate_chart_text(chart),
        Ok(Chart::Value(chart)) => value_chart_text(chart),
        Err(error) => format!("cannot be charted: {error}"),
    };
    format!("{}: {body}\n    ({})\n", row.key, counts_text(row.counts))
}

/// The words a chart names its signals with: a rate's `signal`, a value's
/// `point to look at` (never a signal), one and many.
const RATE_WORDS: (&str, &str) = ("signal", "signals");
const VALUE_WORDS: (&str, &str) = ("point to look at", "points to look at");

/// The list of a chart's signals, one a line, then its episodes, one a
/// line, in the chart's own words.
fn listing_text<R: Copy>(
    signals: &Signals<R>,
    episodes: &[Episode<R>],
    gap: usize,
    rule_text: fn(R) -> &'static str,
    (one, many): (&str, &str),
) -> String {
    let mut text = String::new();
    for (index, raised) in signals.list.iter().enumerate() {
        text.push_str(&format!(
            "    {one} {}: {}: {}\n",
            index + 1,
            point_text(&raised.point),
            rule_text(raised.rule)
        ));
    }
    text.push_str(&format!(
        "    episodes of {many} fewer than {gap} points apart: {}\n",
        episodes.len()
    ));
    for (index, episode) in episodes.iter().enumerate() {
        text.push_str(&format!(
            "    episode {}: from {} to {}, {} {many}\n",
            index + 1,
            point_text(&episode.first.point),
            point_text(&episode.last.point),
            episode.count
        ));
    }
    text
}

/// The listing of one row, when its chart was drawn.
fn row_listing_text(row: &Drawn, episodes: Option<&Episodes>, gap: usize) -> String {
    match (&row.chart, episodes) {
        (Ok(Chart::Rate(chart)), Some(Episodes::Rate(found))) => {
            chart.signals.as_ref().map_or_else(String::new, |signals| {
                listing_text(signals, found, gap, RateRule::words, RATE_WORDS)
            })
        }
        (Ok(Chart::Value(chart)), Some(Episodes::Value(found))) => {
            chart.signals.as_ref().map_or_else(String::new, |signals| {
                listing_text(signals, found, gap, ValueRule::words, VALUE_WORDS)
            })
        }
        _ => String::new(),
    }
}

/// A chart report as text. Every chart has a line of its own with its state.
/// With the listing (`--signals`), each drawn chart is followed by every
/// signal and its episodes.
#[must_use]
pub fn chart_text(report: &ChartReport) -> String {
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no chart is defined\n");
    }
    for (index, row) in report.rows.iter().enumerate() {
        text.push_str(&chart_row_text(row));
        if let Some(listing) = &report.listing {
            let episodes = listing.episodes.get(index).and_then(Option::as_ref);
            text.push_str(&row_listing_text(row, episodes, listing.gap));
        }
    }
    text
}

fn kind_text(kind: &CompareKind) -> &'static str {
    match kind {
        CompareKind::Experiment { .. } => "groups assigned by the experiment",
        CompareKind::AfterTheFact => {
            "groups split after the fact: a difference here says nothing about cause"
        }
    }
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
        CompareKind::Experiment { name, .. } => format!("experiment {name}"),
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
    if let Some(ratio) = row.comparison.cost_ratio() {
        text.push_str(&format!(
            "    median cost ({} / {}): {ratio:.3}\n",
            row.split.other, row.split.reference
        ));
    }
    if let Some(change) = row.comparison.cost_mean_change() {
        text.push_str(&format!(
            "    change of the mean cost ({} against {}): {}\n",
            row.split.other,
            row.split.reference,
            scalar_text(change, Unit::Percent)
        ));
    }
    if let Some((reference, other)) = row.comparison.cost_units() {
        let group = |name: &str, units: CostUnits| {
            format!(
                "{name} {} of {} judged and {} carrying the cost",
                units.with_both, units.judged, units.carrying
            )
        };
        text.push_str(&format!(
            "    cost over the units with both a verdict and the cost: {}; {}\n",
            group(row.split.reference.as_str(), reference),
            group(row.split.other.as_str(), other)
        ));
    }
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
        CompareKind::AfterTheFact => {}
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
        (Evidence::Enough, Some(conclusion)) => {
            Some(format!("{} ({})", conclusion.words, conclusion.code))
        }
        (Evidence::Enough, None) => None,
    }
}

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
    finding_text(&analysis_title(row), &row.finding, row.counts)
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
    Value(ValueChartDto),
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum MethodDto {
    BernoulliCusum,
    Xmr,
}

#[derive(Serialize)]
struct RateChartDto {
    method: MethodDto,
    #[serde(flatten)]
    state: RateStateDto,
    reference_points: usize,
    looked_at: usize,
    statistic: f64,
    design: Option<DesignDto>,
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
}

#[derive(Serialize)]
struct DesignDto {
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
    #[serde(flatten)]
    state: CompareStateDto,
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
}

fn group_cost_units_dto(units: CostUnits) -> GroupCostUnitsDto {
    GroupCostUnitsDto {
        judged: units.judged,
        carrying: units.carrying,
        with_both: units.with_both,
    }
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum AssignmentDto {
    Experiment,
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
    let state = match &chart.state {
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
    };
    RateChartDto {
        method: MethodDto::BernoulliCusum,
        state,
        reference_points: chart.reference_points,
        looked_at: chart.looked_at,
        statistic: chart.statistic,
        design: chart.design.as_ref().map(design_dto),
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

/// The signals of a rate chart, with its statistic at the end.
fn rate_signals_dto(chart: &RateChart) -> Option<SignalsDto<RateRuleDto, RateAtEndDto>> {
    let (signals, end) = (chart.signals.as_ref()?, chart.end_statistic);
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
) -> ChartRowDto<'a> {
    let chart = match &row.chart {
        Ok(Chart::Rate(chart)) => {
            let mut dto = rate_chart_dto(chart);
            if let (Some((Some(Episodes::Rate(found)), gap)), Some(signals)) =
                (listing, &chart.signals)
            {
                let (list, episodes) = listing_dtos(signals, found, gap, rate_rule_dto);
                dto.signal_list = Some(list);
                dto.episodes = Some(episodes);
            }
            DrawnDto::Chart(Box::new(ChartDto::Rate(dto)))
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
            reason: error.to_string(),
        }),
    };
    ChartRowDto {
        metric: row.key.metric.as_str(),
        version: row.key.version.get(),
        counts: counts_dto(row.counts),
        chart,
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
            chart_row_dto(row, listing)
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
        CompareKind::AfterTheFact => (
            None,
            AssignmentDto::AfterTheFact,
            CompareStateDto::NotJudged,
        ),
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
        state,
    }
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
    #[serde(flatten)]
    finding: FindingDto<'a>,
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
    TooFew { have: u64, need: u64 },
    Unavailable { reason: &'a str },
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
        let text = value_chart_text(&chart);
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
        let text = rate_chart_text(&chart);
        assert!(
            text.ends_with("\n    signals: 0; at the end: in control, statistic 0.000"),
            "{text}"
        );
        let json = serde_json::to_value(rate_chart_dto(&chart)).unwrap();
        assert_eq!(json["signals"]["at_end"]["state"], "in_control");
        assert_eq!(json["signals"]["end_statistic"], 0.0);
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
        let linear = value_chart_text(&xmr(&[11.0], Scale::Linear));
        assert!(linear.contains(", limit of the range 4.667\n"), "{linear}");
        assert!(!linear.contains('×'), "{linear}");
        let log = value_chart_text(&xmr(&[11.0], Scale::Log));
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
        assert!(
            unread_text(&input.summary).ends_with(
                "2 lines were not read (of them 1 the same trial again, 1 another trial under a used id)\n"
            ),
            "{}",
            unread_text(&input.summary)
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
