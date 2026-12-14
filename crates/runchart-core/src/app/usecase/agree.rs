//! The use case of `agree`: one lens method on two lenses over the units of the slice.

use super::*;

/// The result of `agree`: one lens analysis of two lenses over the slice.
#[derive(Debug, Clone, PartialEq)]
pub struct AgreementReport {
    /// The slice the lenses are compared over.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// The first lens.
    pub first: Lens,
    /// The second lens.
    pub second: Lens,
    /// The units of the slice (selected), those both lenses judged
    /// (counted) and the others (no judgement).
    pub counts: Counts,
    /// The units among those with no judgement that lie in a cell where one
    /// of the two lenses judges no unit; empty when the units lie in one
    /// cell.
    pub never_judged: NeverJudged,
    /// What the method found.
    pub finding: Finding,
}

/// One lens method, by name and with its parameters, on two lenses over the
/// units of the slice: the verdict of the standing judgement of each lens
/// for each unit, read with the default rule (the last judgement of each
/// lens stands, as `--judged` and `--reason` read it, whatever rule a metric
/// of the lens gives) by [`judged_by_both`]. The finding and the counts of
/// the report come from that one reading.
///
/// # Errors
///
/// The method does not exist, its parameters are not what it takes, or it
/// does not read two lenses.
pub fn agree(
    input: &Input,
    slice: &Slice,
    method: &str,
    given: BTreeMap<String, Param>,
    first: &Lens,
    second: &Lens,
) -> Result<AgreementReport, UseCaseError> {
    let Analysis::Lenses(analysis) = analysis::build(method, given)? else {
        return Err(UseCaseError::NotLenses(method.to_owned()));
    };
    let judged = judged_by_both(&input.records, slice, first, second);
    let finding = analysis.analyse(&LensInput {
        first,
        second,
        judged: &judged,
    });
    Ok(AgreementReport {
        slice: slice.clone(),
        input: input.summary.clone(),
        first: first.clone(),
        second: second.clone(),
        counts: judged.counts(),
        never_judged: never_judged_by_either(&input.records, slice, first, second),
        finding,
    })
}
