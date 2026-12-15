//! The views of `agree`: the text and the JSON.

use super::*;

/// The title of an agreement: its two lenses and its method.
pub(super) fn agreement_title(report: &AgreementReport) -> String {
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
        report.slice.offset(),
    ));
    text.push_str(&never_judged_text(
        &report.never_judged,
        ONE_OF_THE_LENSES,
        report.counts,
    ));
    text
}

/// The row of `agree`.
#[derive(Serialize)]
pub(super) struct AgreementRowDto<'a> {
    pub(super) lenses: LensesDto<'a>,
    pub(super) counts: CountsDto,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) never_judged_cells: Vec<NeverJudgedCellDto<'a>>,
    #[serde(flatten)]
    pub(super) finding: FindingDto<'a>,
}

#[derive(Serialize)]
pub(super) struct LensesDto<'a> {
    pub(super) first: &'a str,
    pub(super) second: &'a str,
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
        finding: finding_dto(&report.finding, report.slice.offset()),
    };
    document("agree", &report.slice, &report.input, vec![row])
}
