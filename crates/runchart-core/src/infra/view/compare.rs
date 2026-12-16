//! The views of `compare`: two groups of an experiment or of a split, and the units before and after a moment, as text and as JSON.
//!
//! Every moment (a time range, the moment split at, an event) is written at
//! the offset of the report's slice ([`time::format`]).

use super::*;

pub(super) fn kind_text(kind: &CompareKind) -> &'static str {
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
pub(super) fn cost_lines_text(comparison: &Comparison, reference: &str, other: &str) -> String {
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

pub(super) fn outcome_text(outcome: Outcome) -> &'static str {
    match outcome {
        Outcome::Effect => "an effect: the rate of the other group is above the reference group's",
        Outcome::NoEffect => "no effect shown: the interval of the difference holds 0",
        Outcome::Opposite => {
            "an effect the other way: the rate of the other group is below the reference group's"
        }
    }
}

/// The difference of two rates with its interval, in percentage points as
/// every finding prints one (`+2.5pt  95% [-1.0pt, +6.0pt]`): the rates are
/// proportions, and the difference is theirs times 100, with the unit
/// written. The one place `compare` writes the difference of the rates of
/// its two groups. The margin of the rule of the units left out is a
/// parameter given as a proportion and is printed as it was given.
pub(super) fn difference_text(difference: Difference) -> String {
    let points = |proportion: f64| scalar_text(proportion * 100.0, Unit::Points);
    format!(
        "{}  95% [{}, {}]",
        points(difference.value),
        points(difference.lower),
        points(difference.upper)
    )
}

pub(super) fn group_text(name: &str, estimate: &RateEstimate) -> String {
    format!(
        "    {name}: {}/{}  rate {}  95% {}\n",
        estimate.good,
        estimate.total,
        number(estimate.rate),
        interval_text(estimate.interval)
    )
}

pub(super) fn compare_row_text(row: &CompareRow, offset: UtcOffset) -> String {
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
            "    difference ({} - {}): {}\n",
            row.split.other,
            row.split.reference,
            difference_text(difference)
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
                range_text(*reference, offset),
                row.split.other,
                range_text(*other, offset)
            ));
        }
        CompareKind::AfterTheFact => {}
    }
    text
}

/// The heading of a before/after reading: the moment, what it is, and that
/// the records were split after the fact.
pub(super) fn split_point_text(point: &SplitPoint, offset: UtcOffset) -> String {
    match point {
        SplitPoint::Event(event) => format!("the event {}", event_text(event, offset)),
        SplitPoint::Moment(at) => format!("the moment {}", time::format(*at, offset)),
    }
}

/// The words every before/after reading carries.
pub(super) const BEFORE_AFTER: &str = "records split after the fact at a moment, not an experiment: a difference here says nothing about cause";

pub(super) fn before_after_row_text(row: &BeforeAfterRow, offset: UtcOffset) -> String {
    let at = time::format(row.point.at(), offset);
    let window = |range: Option<TimeRange>| {
        range.map_or_else(|| "no unit".to_owned(), |range| range_text(range, offset))
    };
    let mut text = format!(
        "before/after {} on {}: the units from {at} on against the units before it ({BEFORE_AFTER})\n",
        split_point_text(&row.point, offset),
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
            "    difference (from it on - before): {}\n",
            difference_text(difference)
        )),
        None => text.push_str("    difference: -  (a side has nothing counted)\n"),
    }
    text.push_str(&cost_lines_text(&row.comparison, "before", "from it on"));
    text
}

/// A before/after report as text: one reading a moment, each saying that
/// the records were split after the fact, with the units and the time each
/// side covers, every moment at the offset of the slice.
#[must_use]
pub fn before_after_text(report: &BeforeAfterReport) -> String {
    let offset = report.slice.offset();
    let mut text = header(&report.slice, &report.input);
    for row in &report.rows {
        text.push_str(&before_after_row_text(row, offset));
    }
    text
}

/// A compare report as text, every moment at the offset of the slice.
#[must_use]
pub fn compare_text(report: &CompareReport) -> String {
    let offset = report.slice.offset();
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no experiment is defined\n");
    }
    for row in &report.rows {
        text.push_str(&compare_row_text(row, offset));
    }
    text
}

#[derive(Serialize)]
pub(super) struct CompareRowDto<'a> {
    pub(super) experiment: Option<&'a str>,
    pub(super) assignment: AssignmentDto,
    pub(super) metric: &'a str,
    pub(super) version: u32,
    pub(super) condition: &'a str,
    pub(super) reference: GroupDto<'a>,
    pub(super) other: GroupDto<'a>,
    pub(super) difference: Option<DifferenceDto>,
    pub(super) cost_ratio: Option<f64>,
    /// The change of the mean cost in percent; added to version 1.
    pub(super) cost_mean_change: Option<f64>,
    /// The units of each group the cost figures rest on (those with both a
    /// verdict and the cost); left out without a cost. Added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) cost_units: Option<CostUnitsDto>,
    /// What the rule of the units left out says of a group's cost, one
    /// entry a group with a problem; left out when there is none. Added to
    /// version 1.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) cost_problems: Vec<CostProblemDto<'a>>,
    /// The time range of each group, for an experiment whose groups do not
    /// overlap in time; added to version 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) time_ranges: Option<TimeRangesDto>,
    #[serde(flatten)]
    pub(super) state: CompareStateDto,
}

#[derive(Serialize)]
pub(super) struct CostProblemDto<'a> {
    pub(super) group: &'a str,
    #[serde(flatten)]
    pub(super) problem: LeftOutProblemDto,
    pub(super) words: String,
}

#[derive(Serialize)]
#[serde(tag = "problem", rename_all = "snake_case")]
pub(super) enum LeftOutProblemDto {
    EveryBadLeftOut {
        bad: u64,
    },
    RateShifted {
        judged_rate: f64,
        with_both_rate: f64,
        margin: f64,
    },
}

pub(super) fn left_out_problem_dto(problem: LeftOutProblem) -> LeftOutProblemDto {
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
pub(super) fn cost_problems_dto<'a>(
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
pub(super) struct TimeRangesDto {
    pub(super) reference: RangeDto,
    pub(super) other: RangeDto,
}

#[derive(Serialize)]
pub(super) struct RangeDto {
    pub(super) first: String,
    pub(super) last: String,
}

pub(super) fn range_dto(range: TimeRange, offset: UtcOffset) -> RangeDto {
    RangeDto {
        first: time::format(range.first(), offset),
        last: time::format(range.last(), offset),
    }
}

#[derive(Serialize)]
pub(super) struct CostUnitsDto {
    pub(super) reference: GroupCostUnitsDto,
    pub(super) other: GroupCostUnitsDto,
}

#[derive(Serialize)]
pub(super) struct GroupCostUnitsDto {
    pub(super) judged: u64,
    pub(super) carrying: u64,
    pub(super) with_both: u64,
    /// The units judged that carry no cost, and the bad ones among them;
    /// added to version 1.
    pub(super) left_out: u64,
    pub(super) left_out_bad: u64,
}

pub(super) fn group_cost_units_dto(units: CostUnits) -> GroupCostUnitsDto {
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
pub(super) enum AssignmentDto {
    Experiment,
    /// The groups of an experiment that do not overlap in time; added to
    /// version 1.
    ApartInTime,
    AfterTheFact,
}

#[derive(Serialize)]
pub(super) struct GroupDto<'a> {
    pub(super) group: &'a str,
    pub(super) estimate: EstimateDto,
}

#[derive(Serialize)]
pub(super) struct DifferenceDto {
    pub(super) value: f64,
    pub(super) interval: [f64; 2],
    /// The unit of the value and of the interval: `proportion`, as the
    /// rates of the groups are. The text prints the same difference in
    /// points. Added to version 1.
    pub(super) unit: UnitDto,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum CompareStateDto {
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
pub(super) enum VerdictDto {
    Effect,
    NoEffect,
    Opposite,
}

pub(super) fn outcome_dto(outcome: Outcome) -> VerdictDto {
    match outcome {
        Outcome::Effect => VerdictDto::Effect,
        Outcome::NoEffect => VerdictDto::NoEffect,
        Outcome::Opposite => VerdictDto::Opposite,
    }
}

pub(super) fn difference_dto(difference: Difference) -> DifferenceDto {
    DifferenceDto {
        value: difference.value,
        interval: [difference.lower, difference.upper],
        unit: unit_dto(Unit::Proportion),
    }
}

pub(super) fn compare_row_dto(row: &CompareRow, offset: UtcOffset) -> CompareRowDto<'_> {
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
            reference: range_dto(*reference, offset),
            other: range_dto(*other, offset),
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
pub(super) enum SplitPointDto<'a> {
    Event(EventDto<'a>),
    Moment { at: String },
}

#[derive(Serialize)]
pub(super) struct SideOfMomentDto {
    pub(super) estimate: EstimateDto,
    pub(super) first: Option<String>,
    pub(super) last: Option<String>,
}

#[derive(Serialize)]
pub(super) struct BeforeAfterRowDto<'a> {
    pub(super) point: SplitPointDto<'a>,
    pub(super) assignment: AssignmentDto,
    pub(super) metric: &'a str,
    pub(super) version: u32,
    pub(super) before: SideOfMomentDto,
    pub(super) after: SideOfMomentDto,
    pub(super) difference: Option<DifferenceDto>,
    pub(super) cost_ratio: Option<f64>,
    pub(super) cost_mean_change: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) cost_units: Option<CostUnitsDto>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) cost_problems: Vec<CostProblemDto<'a>>,
}

pub(super) fn event_dto(event: &Event, offset: UtcOffset) -> EventDto<'_> {
    EventDto {
        name: event.name.as_str(),
        at: time::format(event.at, offset),
        note: event.note.as_ref().map(|note| note.as_str()),
        scope: event.scope.as_ref().map(|scope| ScopeDto {
            key: scope.key.as_str(),
            value: &scope.value,
        }),
    }
}

pub(super) fn side_of_moment_dto(
    estimate: &RateEstimate,
    range: Option<TimeRange>,
    offset: UtcOffset,
) -> SideOfMomentDto {
    SideOfMomentDto {
        estimate: estimate_dto(estimate),
        first: range.map(|range| time::format(range.first(), offset)),
        last: range.map(|range| time::format(range.last(), offset)),
    }
}

pub(super) fn before_after_row_dto(
    row: &BeforeAfterRow,
    offset: UtcOffset,
) -> BeforeAfterRowDto<'_> {
    let point = match &row.point {
        SplitPoint::Event(event) => SplitPointDto::Event(event_dto(event, offset)),
        SplitPoint::Moment(at) => SplitPointDto::Moment {
            at: time::format(*at, offset),
        },
    };
    let key = row.comparison.key();
    BeforeAfterRowDto {
        point,
        assignment: AssignmentDto::AfterTheFact,
        metric: key.metric.as_str(),
        version: key.version.get(),
        before: side_of_moment_dto(row.comparison.reference(), row.before, offset),
        after: side_of_moment_dto(row.comparison.other(), row.after, offset),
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
/// `after_the_fact`, and each side's estimate and time range. Every moment
/// is written at the offset of the slice.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn before_after_json(report: &BeforeAfterReport) -> Result<String, serde_json::Error> {
    let offset = report.slice.offset();
    let rows: Vec<BeforeAfterRowDto<'_>> = report
        .rows
        .iter()
        .map(|row| before_after_row_dto(row, offset))
        .collect();
    document("compare", &report.slice, &report.input, rows)
}

/// A compare report as one JSON document. Every moment is written at the
/// offset of the slice.
///
/// # Errors
///
/// `serde_json` could not write the document.
pub fn compare_json(report: &CompareReport) -> Result<String, serde_json::Error> {
    let offset = report.slice.offset();
    let rows: Vec<CompareRowDto<'_>> = report
        .rows
        .iter()
        .map(|row| compare_row_dto(row, offset))
        .collect();
    document("compare", &report.slice, &report.input, rows)
}
