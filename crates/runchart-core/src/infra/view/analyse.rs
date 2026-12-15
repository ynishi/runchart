//! The views of `analyse` and of `methods`: the long text, the compact form and the JSON.
//!
//! The moment of a figure is written at the offset of the report's slice.

use super::*;

pub(super) fn analysis_row_text(row: &AnalysisRow, offset: UtcOffset) -> String {
    let mut text = finding_text(&analysis_title(row), &row.finding, row.counts, offset);
    text.push_str(&never_judged_text(&row.never_judged, THE_LENS, row.counts));
    text
}

/// Figures on one line, in their order: `label value, label value`.
pub(super) fn compact_figures(figures: &[Labelled], offset: UtcOffset) -> String {
    figures
        .iter()
        .map(|figure| {
            format!(
                "{} {}",
                figure.label,
                quantity_text(&figure.quantity, offset)
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// One analysis in the compact form: the title with the conclusion (or why
/// there is none) and the finding's own figures on one line; each part on a
/// line of its own with its figures; then the notes and the counts.
pub(super) fn analysis_row_compact(row: &AnalysisRow, offset: UtcOffset) -> String {
    let finding = &row.finding;
    let mut line = analysis_title(row);
    let state = finding_state_text(finding);
    let figures = compact_figures(finding.figures(), offset);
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
            compact_figures(&part.figures, offset)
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
    let offset = report.slice.offset();
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no analysis is defined\n");
    }
    for row in &report.rows {
        text.push_str(&analysis_row_compact(row, offset));
    }
    text
}

/// The title of an analysis: its series and method, the experiment, and the
/// groups with how they came to be.
pub(super) fn analysis_title(row: &AnalysisRow) -> String {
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
    let offset = report.slice.offset();
    let mut text = header(&report.slice, &report.input);
    if report.rows.is_empty() {
        text.push_str("no analysis is defined\n");
    }
    for row in &report.rows {
        text.push_str(&analysis_row_text(row, offset));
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

#[derive(Serialize)]
pub(super) struct AnalysisRowDto<'a> {
    pub(super) target: TargetDto<'a>,
    pub(super) metric: &'a str,
    pub(super) version: u32,
    pub(super) groups: Option<AnalysisGroupsDto<'a>>,
    pub(super) counts: CountsDto,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) never_judged_cells: Vec<NeverJudgedCellDto<'a>>,
    #[serde(flatten)]
    pub(super) finding: FindingDto<'a>,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum TargetDto<'a> {
    Metric { id: &'a str },
    Experiment { name: &'a str },
}

#[derive(Serialize)]
pub(super) struct AnalysisGroupsDto<'a> {
    pub(super) condition: &'a str,
    pub(super) reference: &'a str,
    pub(super) other: &'a str,
    pub(super) assignment: AssignmentDto,
}

pub(super) fn analysis_row_dto(row: &AnalysisRow, offset: UtcOffset) -> AnalysisRowDto<'_> {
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
        finding: finding_dto(finding, offset),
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
    let offset = report.slice.offset();
    let rows: Vec<AnalysisRowDto<'_>> = report
        .rows
        .iter()
        .map(|row| analysis_row_dto(row, offset))
        .collect();
    document("analyse", &report.slice, &report.input, rows)
}
