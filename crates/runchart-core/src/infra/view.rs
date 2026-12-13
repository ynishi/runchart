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
//! | proportion, ratio, number | 3 decimals |
//! | probability | 4 decimals |
//! | points | signed, 1 decimal, `pt` |
//! | percent | signed, 1 decimal, `%` |
//!
//! and an interval as `95% [a, b]`. Two numbers of one unit in one list of
//! figures that would print the same and are not equal are printed exactly,
//! so a median is never shown as its limit when it is not.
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
    AnalysisReport, AnalysisRow, ChartReport, CompareKind, CompareReport, CompareRow, InputSummary,
    Report,
};
use crate::domain::analysis::{Evidence, Finding, Labelled, Method, Quantity, Unit};
use crate::domain::chart::{
    Chart, CusumDesign, RateChart, RateRule, RateState, SignalPoint, ValueChart, ValueRule,
    ValueState, XmrLimits,
};
use crate::domain::compare::{Difference, ExperimentState, Outcome};
use crate::domain::definitions::{Drawn, Target};
use crate::domain::estimate::{Interval, RateEstimate, Standing};
use crate::domain::metric::{Counts, Figure, Measurement};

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

fn header(slice: &impl std::fmt::Display, input: &InputSummary) -> String {
    let mut text = format!(
        "slice: {slice}\ninput: {} lines read, {} unread",
        input.lines_read,
        input.unread.len()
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
        text.push_str(&format!("{} lines were not read\n", input.unread.len()));
    }
    text
}

/// A report as text.
#[must_use]
pub fn report_text(report: &Report) -> String {
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no metric is defined\n");
    }
    for row in &report.rows {
        text.push_str(&report_row_text(row));
    }
    text
}

fn report_row_text(row: &Measurement) -> String {
    match row.figure {
        Figure::Rate {
            estimate,
            baseline,
            standing,
        } => format!(
            "{}: {}/{}  rate {}  95% {}  baseline {:.3}: {}  ({})\n",
            row.key,
            estimate.good,
            estimate.total,
            number(estimate.rate),
            interval_text(estimate.interval),
            baseline.get(),
            standing_text(standing),
            counts_text(row.counts),
        ),
        Figure::Value(summary) => format!(
            "{}: n {}  median {}  max {}  ({})\n",
            row.key,
            summary.count,
            number(summary.median),
            number(summary.max),
            counts_text(row.counts),
        ),
    }
}

fn point_text(point: &SignalPoint) -> String {
    format!(
        "point {} looked at (unit {}, {})",
        point.number,
        point.unit,
        time::format(point.at)
    )
}

fn rate_rule_text(rule: RateRule) -> &'static str {
    match rule {
        RateRule::AboveLimit => "the CUSUM statistic rose above its limit",
    }
}

fn value_rule_text(rule: ValueRule) -> &'static str {
    match rule {
        ValueRule::BeyondLimits => "a value outside the limits",
        ValueRule::RangeAboveLimit => "a move between two values above the limit of the range",
        ValueRule::RunOnOneSide => "a run of values on one side of the centre line",
    }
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

fn limits_text(limits: &XmrLimits) -> String {
    format!(
        "centre {:.3}, limits {:.3} to {:.3}, limit of the range {:.3}",
        limits.centre, limits.lower, limits.upper, limits.range_upper
    )
}

fn rate_chart_text(chart: &RateChart) -> String {
    let state = match &chart.state {
        RateState::InControl => format!(
            "in control. Nothing calls for action. ({} points looked at after a reference of {})",
            chart.looked_at, chart.reference_points
        ),
        RateState::Signal { point, rule } => {
            format!("SIGNAL at {}: {}", point_text(point), rate_rule_text(*rule))
        }
        RateState::TooShort { have, need } => too_short_text(*have, *need),
        RateState::ReferenceTooShort { have, need } => reference_too_short_text(*have, *need),
    };
    match &chart.design {
        Some(design) => format!(
            "{state}\n    Bernoulli CUSUM of the rate of failure: {}; statistic {:.3}",
            design_text(design),
            chart.statistic
        ),
        None => state,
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
            value_rule_text(*rule)
        ),
        ValueState::TooShort { have, need } => too_short_text(*have, *need),
        ValueState::ReferenceTooShort { have, need } => reference_too_short_text(*have, *need),
    };
    match &chart.limits {
        Some(limits) => format!("{state}\n    XmR: {}", limits_text(limits)),
        None => state,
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

/// A chart report as text. Every chart has a line of its own with its state.
#[must_use]
pub fn chart_text(report: &ChartReport) -> String {
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no chart is defined\n");
    }
    for row in &report.rows {
        text.push_str(&chart_row_text(row));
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

fn scalar_text(value: f64, unit: Unit) -> String {
    match unit {
        Unit::Proportion | Unit::Ratio | Unit::Number => format!("{value:.3}"),
        Unit::Probability => format!("{value:.4}"),
        Unit::Points => format!("{value:+.1}pt"),
        Unit::Percent => format!("{value:+.1}%"),
    }
}

/// A number as it is, for one that would print as another number it is not.
fn exact_text(value: f64, unit: Unit) -> String {
    match unit {
        Unit::Proportion | Unit::Ratio | Unit::Number | Unit::Probability => format!("{value}"),
        Unit::Points => format!("{value:+}pt"),
        Unit::Percent => format!("{value:+}%"),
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

/// For each figure of a list, whether it is printed exactly: a number that
/// would print as another number of the same unit in the list and is not
/// equal to it.
fn printed_exactly(figures: &[Labelled]) -> Vec<bool> {
    let shown: Vec<Option<(Unit, String, f64)>> = figures
        .iter()
        .map(|figure| match figure.quantity {
            Quantity::Scalar { value, unit } => Some((unit, scalar_text(value, unit), value)),
            _ => None,
        })
        .collect();
    shown
        .iter()
        .map(|one| match one {
            Some((unit, text, value)) => {
                shown
                    .iter()
                    .flatten()
                    .any(|(other_unit, other_text, other)| {
                        other_unit == unit && other_text == text && other != value
                    })
            }
            None => false,
        })
        .collect()
}

fn quantity_text(quantity: &Quantity, exactly: bool) -> String {
    match quantity {
        Quantity::Count(count) => count.to_string(),
        Quantity::Fraction { part, whole } => format!("{part}/{whole}"),
        Quantity::Scalar { value, unit } if exactly => exact_text(*value, *unit),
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
    for (figure, exactly) in figures.iter().zip(printed_exactly(figures)) {
        text.push_str(&format!(
            "{indent}{}: {}\n",
            figure.label,
            quantity_text(&figure.quantity, exactly)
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

fn analysis_row_text(row: &AnalysisRow) -> String {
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
    text.push_str(&format!("    ({})\n", counts_text(row.counts)));
    text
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
    },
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
    Chart(ChartDto),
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
    upper: f64,
    range_upper: f64,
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
    #[serde(flatten)]
    state: CompareStateDto,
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

fn input_dto(input: &InputSummary) -> InputDto<'_> {
    InputDto {
        lines_read: input.lines_read,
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

fn report_row_dto(row: &Measurement) -> ReportRowDto<'_> {
    let figure = match row.figure {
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
        },
    };
    ReportRowDto {
        metric: row.key.metric.as_str(),
        version: row.key.version.get(),
        counts: counts_dto(row.counts),
        figure,
    }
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
        upper: limits.upper,
        range_upper: limits.range_upper,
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
    }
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
    }
}

fn chart_row_dto(row: &Drawn) -> ChartRowDto<'_> {
    let chart = match &row.chart {
        Ok(Chart::Rate(chart)) => DrawnDto::Chart(ChartDto::Rate(rate_chart_dto(chart))),
        Ok(Chart::Value(chart)) => DrawnDto::Chart(ChartDto::Value(value_chart_dto(chart))),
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
    let rows: Vec<ChartRowDto<'_>> = report.rows.iter().map(chart_row_dto).collect();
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
    method: &'static str,
    evidence: EvidenceDto<'a>,
    figures: Vec<LabelledDto<'a>>,
    parts: Vec<PartDto<'a>>,
    conclusion: Option<ConclusionDto<'a>>,
    notes: Vec<&'a str>,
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
    fn numbers_that_would_print_alike_and_differ_are_printed_exactly() {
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
        ];
        let text = figures_text(&figures, "");
        assert_eq!(text, "median: 2.5004\nlimit: 2.5\nchange: +2.0pt\n");
        assert_eq!(
            quantity_text(&Quantity::interval95(-1.24, 3.0, Unit::Percent), false),
            "95% [-1.2%, +3.0%]"
        );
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
