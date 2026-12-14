//! What the views of every command share: the header and the account of the input, the notice of unread lines, the counts, a rate with its interval, a value of a metric, and the envelope of the JSON form.

use super::*;

/// The version of the JSON form.
pub const JSON_VERSION: u32 = 1;

pub(super) fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), |value| format!("{value:.3}"))
}

/// The decimals a value of a metric is printed with at or above 0.1, and
/// the significant figures it keeps below.
pub(super) const VALUE_FIGURES: usize = 3;

/// The most decimals a small value of a metric is printed with.
pub(super) const MAX_VALUE_DECIMALS: usize = 12;

/// A value of a metric (a cost, a time, a count of tokens): three decimals,
/// and a value that rounds to less than 0.1 as many decimals as show three
/// significant figures, so that two small values that differ do not both
/// print as `0.000`. A value of 0 prints as `0.000`.
///
/// The decimals are read from the value rounded to three significant
/// figures (its exponent in the form `d.dde-n`), so a value just under a
/// power of ten prints with three figures like the others (`0.09996` as
/// `0.100`).
pub(super) fn amount_text(value: f64) -> String {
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
pub(super) fn amount(value: Option<f64>) -> String {
    value.map_or_else(|| "-".to_owned(), amount_text)
}

pub(super) fn interval_text(interval: Option<Interval>) -> String {
    interval.map_or_else(
        || "[-, -]".to_owned(),
        |interval| format!("[{:.3}, {:.3}]", interval.lower, interval.upper),
    )
}

pub(super) fn counts_text(counts: Counts) -> String {
    format!(
        "units {}: counted {}, no judgement {}, absent value {}",
        counts.selected, counts.counted, counts.no_judgement, counts.absent_value
    )
}

pub(super) fn standing_text(standing: Standing) -> &'static str {
    match standing {
        Standing::AtOrAbove => "at or above",
        Standing::Below => "below",
        Standing::CannotTell => "cannot tell",
    }
}

/// The trials left out for their id among the unread lines, in words:
/// ` (of them 1 the same trial again, 1 another trial under a used id)`, or
/// nothing when there is none.
pub(super) fn seen_again_text(input: &InputSummary) -> String {
    if input.repeated_trials == 0 && input.conflicting_trials == 0 {
        return String::new();
    }
    format!(
        " (of them {} the same trial again, {} another trial under a used id)",
        input.repeated_trials, input.conflicting_trials
    )
}

pub(super) fn header(slice: &impl std::fmt::Display, input: &InputSummary) -> String {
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
    text.push_str(&without_value_text(&input.without_value));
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
pub(super) fn unread_by_reason(input: &InputSummary) -> Vec<(&str, Vec<&Unread>)> {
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
pub(super) fn unread_at(unread: &Unread) -> String {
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
pub(super) fn counted_by_none(counts: impl IntoIterator<Item = Counts>) -> bool {
    counts.into_iter().all(|counts| counts.counted == 0)
}

/// The closing line naming the metrics left out of the text by
/// [`counted_by_none`], or nothing when there is none.
pub(super) fn left_out_text<'a>(keys: impl IntoIterator<Item = &'a SeriesKey>) -> String {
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
pub(super) fn unheld_text(unheld: &[Judged]) -> String {
    unheld
        .iter()
        .map(|judged| format!("no unit of the slice was judged so: {judged}\n"))
        .collect()
}

/// One line for each comparison of a value of the slice that some units
/// have no value for: how many were left out, and by which comparison. The
/// header of every command ends with these lines.
fn without_value_text(without_value: &[(ValueBound, u64)]) -> String {
    without_value
        .iter()
        .map(|(bound, units)| {
            format!(
                "units with no value {} to compare, left out by {bound}: {units}\n",
                bound.of().name()
            )
        })
        .collect()
}

// The JSON form. Every type below is private: it exists to be serialised,
// and a mapper function fills it from a result value.

#[derive(Serialize)]
pub(super) struct DocumentDto<'a, R> {
    pub(super) v: u32,
    pub(super) command: &'static str,
    pub(super) slice: String,
    pub(super) input: InputDto<'a>,
    pub(super) rows: Vec<R>,
}

#[derive(Serialize)]
pub(super) struct InputDto<'a> {
    pub(super) lines_read: usize,
    pub(super) unread: Vec<UnreadDto<'a>>,
    /// Of the unread lines, the trials repeated exactly; added to version 1,
    /// left out when 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub(super) repeated_trials: usize,
    /// Of the unread lines, the other trials under a used id; added to
    /// version 1, left out when 0.
    #[serde(skip_serializing_if = "is_zero")]
    pub(super) conflicting_trials: usize,
    pub(super) unattributed_costs: Vec<UnattributedDto<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) unpriced_runs: Vec<UnpricedDto<'a>>,
    /// For each comparison of a value of the slice that some units have no
    /// value for, how many it left out; added to version 1, left out when
    /// there is none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) units_without_value: Vec<WithoutValueDto<'a>>,
}

/// A comparison of a value of the slice and the units it left out for want
/// of the value.
#[derive(Serialize)]
pub(super) struct WithoutValueDto<'a> {
    pub(super) value: &'a str,
    pub(super) comparison: String,
    pub(super) units: u64,
}

#[derive(Serialize)]
pub(super) struct UnpricedDto<'a> {
    pub(super) run: &'a str,
    pub(super) reason: &'a str,
}

#[derive(Serialize)]
pub(super) struct UnreadDto<'a> {
    pub(super) source: &'a str,
    pub(super) line: usize,
    pub(super) reason: &'a str,
}

#[derive(Serialize)]
pub(super) struct UnattributedDto<'a> {
    pub(super) run: &'a str,
    pub(super) amount: f64,
}

#[derive(Serialize)]
pub(super) struct CountsDto {
    pub(super) selected: u64,
    pub(super) counted: u64,
    pub(super) no_judgement: u64,
    pub(super) absent_value: u64,
}

#[derive(Serialize)]
pub(super) struct EstimateDto {
    pub(super) good: u64,
    pub(super) total: u64,
    pub(super) rate: Option<f64>,
    pub(super) interval: Option<[f64; 2]>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum StandingDto {
    AtOrAbove,
    Below,
    CannotTell,
}

pub(super) fn document<R: Serialize>(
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
pub(super) fn is_zero(count: &usize) -> bool {
    *count == 0
}

pub(super) fn input_dto(input: &InputSummary) -> InputDto<'_> {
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
        units_without_value: input
            .without_value
            .iter()
            .map(|(bound, units)| WithoutValueDto {
                value: bound.of().name(),
                comparison: bound.to_string(),
                units: *units,
            })
            .collect(),
    }
}

pub(super) fn counts_dto(counts: Counts) -> CountsDto {
    CountsDto {
        selected: counts.selected,
        counted: counts.counted,
        no_judgement: counts.no_judgement,
        absent_value: counts.absent_value,
    }
}

pub(super) fn estimate_dto(estimate: &RateEstimate) -> EstimateDto {
    EstimateDto {
        good: estimate.good,
        total: estimate.total,
        rate: estimate.rate,
        interval: estimate
            .interval
            .map(|interval| [interval.lower, interval.upper]),
    }
}

pub(super) fn standing_dto(standing: Standing) -> StandingDto {
    match standing {
        Standing::AtOrAbove => StandingDto::AtOrAbove,
        Standing::Below => StandingDto::Below,
        Standing::CannotTell => StandingDto::CannotTell,
    }
}
