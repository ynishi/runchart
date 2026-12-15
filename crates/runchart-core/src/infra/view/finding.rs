//! A finding as `analyse` and `agree` print it: a number by its unit, the figures, the state, the counts, and the cells a lens never judges, as text and as JSON.
//!
//! The moment of a figure (a point looked at) is written at the offset of
//! the report's slice ([`time::format`]).

use super::*;

/// The most decimals a ratio near 1 is printed with.
pub(super) const MAX_RATIO_DECIMALS: usize = 12;

/// A ratio: the decimals of [`Unit::Ratio`], unless that prints it as 1 for
/// a ratio that is not exactly 1; then the fewest decimals, up to
/// [`MAX_RATIO_DECIMALS`], that show which side of 1 it is on, and the
/// number as it is when even those do not.
pub(super) fn ratio_text(value: f64) -> String {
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

/// A number by its unit, with the decimals of [`Unit::decimals`]; an amount
/// as every value of a metric is printed ([`amount_text`]), a ratio by its
/// own rule ([`ratio_text`]), and a probability by the domain's
/// ([`probability_text`]: a bound where the decimals would print 0 or 1).
/// The JSON holds each number as it is.
pub(super) fn scalar_text(value: f64, unit: Unit) -> String {
    let decimals = unit.decimals();
    match unit {
        Unit::Ratio => ratio_text(value),
        Unit::Amount => amount_text(value),
        Unit::Probability => probability_text(value),
        Unit::Proportion | Unit::Number => format!("{value:.decimals$}"),
        Unit::Points => format!("{value:+.decimals$}pt"),
        Unit::Percent => format!("{value:+.decimals$}%"),
    }
}

pub(super) fn level_text(level: f64) -> String {
    let percent = level * 100.0;
    if (percent - percent.round()).abs() < 1e-9 {
        format!("{percent:.0}%")
    } else {
        format!("{percent:.1}%")
    }
}

/// A figure by its kind; the moment of a point is written at `offset`, the
/// slice's.
pub(super) fn quantity_text(quantity: &Quantity, offset: UtcOffset) -> String {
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
            time::format(*at, offset)
        ),
        Quantity::Text(text) => text.clone(),
        Quantity::Missing(why) => format!("- ({why})"),
    }
}

pub(super) fn figures_text(figures: &[Labelled], indent: &str, offset: UtcOffset) -> String {
    let mut text = String::new();
    for figure in figures {
        text.push_str(&format!(
            "{indent}{}: {}\n",
            figure.label,
            quantity_text(&figure.quantity, offset)
        ));
    }
    text
}

pub(super) fn finding_state_text(finding: &Finding) -> Option<String> {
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
pub(super) fn never_judged_text(never: &NeverJudged, lens: &str, counts: Counts) -> String {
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
pub(super) const THE_LENS: &str = "the lens of the metric";

/// The same for `agree`.
pub(super) const ONE_OF_THE_LENSES: &str = "one of the two lenses";

/// A finding under its title: the title with the conclusion or why there
/// is none, the figures, the parts, the notes and the counts. A moment is
/// written at `offset`.
pub(super) fn finding_text(
    title: &str,
    finding: &Finding,
    counts: Counts,
    offset: UtcOffset,
) -> String {
    let mut text = match finding_state_text(finding) {
        Some(state) => format!("{title}: {state}\n"),
        None => format!("{title}\n"),
    };
    text.push_str(&figures_text(finding.figures(), "    ", offset));
    for part in finding.parts() {
        text.push_str(&format!("    {}:\n", part.heading));
        text.push_str(&figures_text(&part.figures, "        ", offset));
    }
    for note in finding.notes() {
        text.push_str(&format!("    note: {note}\n"));
    }
    text.push_str(&format!("    ({})\n", counts_text(counts)));
    text
}

/// A cell where the lens judges no unit, and how many units of the row lie
/// in it; each of them is one of the row's `no_judgement`.
#[derive(Serialize)]
pub(super) struct NeverJudgedCellDto<'a> {
    pub(super) cell: &'a str,
    pub(super) units: u64,
}

pub(super) fn never_judged_dto(never: &NeverJudged) -> Vec<NeverJudgedCellDto<'_>> {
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
pub(super) struct FindingDto<'a> {
    pub(super) method: &'static str,
    pub(super) evidence: EvidenceDto<'a>,
    pub(super) figures: Vec<LabelledDto<'a>>,
    pub(super) parts: Vec<PartDto<'a>>,
    pub(super) conclusion: Option<ConclusionDto<'a>>,
    pub(super) notes: Vec<&'a str>,
}

#[derive(Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(super) enum EvidenceDto<'a> {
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
pub(super) struct LabelledDto<'a> {
    pub(super) label: &'a str,
    #[serde(flatten)]
    pub(super) quantity: QuantityDto<'a>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum QuantityDto<'a> {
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
pub(super) enum UnitDto {
    Proportion,
    Probability,
    Number,
    Amount,
    Points,
    Percent,
    Ratio,
}

#[derive(Serialize)]
pub(super) struct PartDto<'a> {
    pub(super) heading: &'a str,
    pub(super) figures: Vec<LabelledDto<'a>>,
}

#[derive(Serialize)]
pub(super) struct ConclusionDto<'a> {
    pub(super) code: &'static str,
    pub(super) words: &'a str,
}

pub(super) fn unit_dto(unit: Unit) -> UnitDto {
    match unit {
        Unit::Proportion => UnitDto::Proportion,
        Unit::Probability => UnitDto::Probability,
        Unit::Number => UnitDto::Number,
        Unit::Amount => UnitDto::Amount,
        Unit::Points => UnitDto::Points,
        Unit::Percent => UnitDto::Percent,
        Unit::Ratio => UnitDto::Ratio,
    }
}

pub(super) fn quantity_dto(quantity: &Quantity, offset: UtcOffset) -> QuantityDto<'_> {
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
            at: time::format(*at, offset),
        },
        Quantity::Text(value) => QuantityDto::Text { value },
        Quantity::Missing(reason) => QuantityDto::Missing { reason },
    }
}

pub(super) fn labelled_dtos(figures: &[Labelled], offset: UtcOffset) -> Vec<LabelledDto<'_>> {
    figures
        .iter()
        .map(|figure| LabelledDto {
            label: &figure.label,
            quantity: quantity_dto(&figure.quantity, offset),
        })
        .collect()
}

pub(super) fn finding_dto(finding: &Finding, offset: UtcOffset) -> FindingDto<'_> {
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
        figures: labelled_dtos(finding.figures(), offset),
        parts: finding
            .parts()
            .iter()
            .map(|part| PartDto {
                heading: &part.heading,
                figures: labelled_dtos(&part.figures, offset),
            })
            .collect(),
        conclusion: finding.conclusion().map(|conclusion| ConclusionDto {
            code: conclusion.code,
            words: &conclusion.words,
        }),
        notes: finding.notes().iter().map(String::as_str).collect(),
    }
}
