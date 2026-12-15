//! The views of `report` and `report --by`: the long text, the compact table and the JSON.

use super::*;

/// A report as text.
#[must_use]
pub fn report_text(report: &Report) -> String {
    let mut text = header(&report.slice, &report.input);
    text.push_str(&unheld_text(&report.unheld));
    text.push_str(&units_of_slice_text(report.units));
    if report.rows.is_empty() {
        text.push_str("no metric is defined\n");
    }
    let mut left_out = Vec::new();
    for row in &report.rows {
        if counted_by_none([row.counts]) {
            left_out.push((&row.key, row.counts));
        } else {
            text.push_str(&report_row_text(row));
        }
    }
    text.push_str(&left_out_text(left_out));
    text
}

pub(super) fn report_row_text(row: &Measurement) -> String {
    format!("{}: {}\n", row.key, figure_text(row))
}

/// The figure of a measurement with its counts, as `report` prints it after
/// the metric.
pub(super) fn figure_text(row: &Measurement) -> String {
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
pub(super) fn by_heading_text(report: &ByReport) -> String {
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
pub(super) fn by_metric(report: &ByReport) -> Vec<&[ByRow]> {
    if report.groups.is_empty() {
        return Vec::new();
    }
    report.rows.chunks(report.groups.len()).collect()
}

/// Whether no group of a metric of `report --by` has a counted unit.
pub(super) fn by_counted_by_none(rows: &[ByRow]) -> bool {
    counted_by_none(rows.iter().map(|row| row.measurement.counts))
}

/// The metrics of `report --by` that [`counted_by_none`] leaves out, each
/// with its counts over every group.
pub(super) fn by_left_out<'a>(metrics: &[&'a [ByRow]]) -> Vec<(&'a SeriesKey, Counts)> {
    metrics
        .iter()
        .copied()
        .filter(|rows| by_counted_by_none(rows))
        .filter_map(|rows| {
            let counts = rows
                .iter()
                .fold(Counts::default(), |sum, row| sum + row.measurement.counts);
            Some((&rows.first()?.measurement.key, counts))
        })
        .collect()
}

/// A report by a key as text: one line a metric and group, every group of a
/// metric together.
#[must_use]
pub fn report_by_text(report: &ByReport) -> String {
    let mut text = header(&report.slice, &report.input);
    text.push_str(&unheld_text(&report.unheld));
    text.push_str(&units_of_slice_text(report.units));
    text.push_str(&by_heading_text(report));
    // A slice that holds no unit has no group and so no row, whatever
    // metrics are defined: the line of its units says so.
    if report.rows.is_empty() && !report.groups.is_empty() {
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
pub(super) fn compact_cells(figure: &Figure) -> Vec<String> {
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
pub(super) fn compact_columns(figure: &Figure) -> &'static [&'static str] {
    match figure {
        Figure::Rate { .. } => &["good/total", "rate", "95%"],
        Figure::Value(_) => &["n", "median", "p90", "sum"],
    }
}

/// Rows of cells as a table: each column as wide as its widest cell, two
/// spaces between columns, as [`methods_text`] aligns its list.
pub(super) fn table_text(table: &[Vec<String>]) -> String {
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
    text.push_str(&units_of_slice_text(report.units));
    text.push_str(&by_heading_text(report));
    // A slice that holds no unit has no group and so no row, whatever
    // metrics are defined: the line of its units says so.
    if report.rows.is_empty() && !report.groups.is_empty() {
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

#[derive(Serialize)]
pub(super) struct ReportRowDto<'a> {
    pub(super) metric: &'a str,
    pub(super) version: u32,
    pub(super) counts: CountsDto,
    #[serde(flatten)]
    pub(super) figure: FigureDto,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum FigureDto {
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
pub(super) struct ByDocumentDto<'a> {
    pub(super) v: u32,
    pub(super) command: &'static str,
    pub(super) slice: String,
    /// The units the slice holds; added to version 1.
    pub(super) units: u64,
    pub(super) input: InputDto<'a>,
    pub(super) by: ByDto<'a>,
    pub(super) rows: Vec<ByRowDto<'a>>,
}

#[derive(Serialize)]
pub(super) struct ByDto<'a> {
    pub(super) condition: &'a str,
    pub(super) min_units: u64,
    pub(super) assignment: AssignmentDto,
    pub(super) groups: Vec<ByGroupDto<'a>>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum ByGroupDto<'a> {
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
pub(super) struct ByRowDto<'a> {
    pub(super) metric: &'a str,
    pub(super) version: u32,
    pub(super) group: ByGroupDto<'a>,
    pub(super) counts: CountsDto,
    #[serde(flatten)]
    pub(super) figure: FigureDto,
}

pub(super) fn figure_dto(figure: &Figure) -> FigureDto {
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

pub(super) fn report_row_dto(row: &Measurement) -> ReportRowDto<'_> {
    ReportRowDto {
        metric: row.key.metric.as_str(),
        version: row.key.version.get(),
        counts: counts_dto(row.counts),
        figure: figure_dto(&row.figure),
    }
}

pub(super) fn by_group_dto<'a>(group: &'a Group, key: &str) -> ByGroupDto<'a> {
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
        units: report.units,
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
    let document = DocumentDto {
        v: JSON_VERSION,
        command: "report",
        slice: report.slice.to_string(),
        units: Some(report.units),
        input: input_dto(&report.input),
        rows,
    };
    let mut text = serde_json::to_string_pretty(&document)?;
    text.push('\n');
    Ok(text)
}
