//! The use cases of `report`: every metric over a slice, and every metric for each group of a key.

use super::*;

/// The result of `report`.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The slice the figures are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// The judgement conditions of the slice that no unit of it holds; when
    /// there is one, every row rests on no unit.
    pub unheld: Vec<Judged>,
    /// How many units the slice holds, whatever the metrics count of them
    /// ([`Slice::unit_count`]).
    pub units: u64,
    /// One row a metric, in the order defined.
    pub rows: Vec<Measurement>,
}

/// Each metric's figure over the slice.
#[must_use]
pub fn report(input: &Input, definitions: &Definitions, slice: &Slice) -> Report {
    Report {
        slice: slice.clone(),
        input: input.account(slice),
        unheld: slice.unheld(&input.records),
        units: slice.unit_count(&input.records),
        rows: definitions
            .metrics()
            .iter()
            .map(|metric| metric.figure(&input.records, slice))
            .collect(),
    }
}

/// One row of `report --by`: one metric over one group of the key.
#[derive(Debug, Clone, PartialEq)]
pub struct ByRow {
    /// The group.
    pub group: Group,
    /// The metric's figure over the units of the group.
    pub measurement: Measurement,
}

/// The result of `report --by`: every metric for each group of one key.
/// The groups were split after the fact.
#[derive(Debug, Clone, PartialEq)]
pub struct ByReport {
    /// The slice the figures are of.
    pub slice: Slice,
    /// What was read and what was not.
    pub input: InputSummary,
    /// The judgement conditions of the slice that no unit of it holds; when
    /// there is one, every row rests on no unit.
    pub unheld: Vec<Judged>,
    /// How many units the slice holds, whatever the metrics count of them
    /// ([`Slice::unit_count`]): the units of the groups together.
    pub units: u64,
    /// The key the units are split by.
    pub key: ConditionKey,
    /// The fewest units a value needs to be a group of its own.
    pub min_units: u64,
    /// The groups, in the order shown: by their count of units, or in the
    /// order of time for a key derived from it, then `not recorded`, then
    /// the values folded.
    pub groups: Vec<Group>,
    /// For each metric in the order defined, a row for each group in the
    /// order of [`ByReport::groups`]. For each metric the rows add up to the
    /// units of the slice.
    pub rows: Vec<ByRow>,
}

/// Each metric's figure over each group of the units of the slice split by
/// a key: the same figure as `report`, once a group. A unit's group is the
/// value of the key at its latest trial; the groups are ordered and folded
/// by [`grouping`], from the units the slice selects.
///
/// # Errors
///
/// The slice already fixes the key.
pub fn report_by(
    input: &Input,
    definitions: &Definitions,
    slice: &Slice,
    key: &ConditionKey,
    min_units: u64,
) -> Result<ByReport, UseCaseError> {
    if slice.fixes(key) {
        return Err(UseCaseError::SplitInSlice(key.clone()));
    }
    let (counts, not_recorded) = slice.count_by(&input.records, key);
    let groups = grouping(&counts, not_recorded, min_units, GroupOrder::of(key));
    let mut rows = Vec::new();
    for metric in definitions.metrics() {
        for group in &groups {
            let part = slice.clone().with_group(key.clone(), group.clone());
            rows.push(ByRow {
                group: group.clone(),
                measurement: metric.figure(&input.records, &part),
            });
        }
    }
    Ok(ByReport {
        slice: slice.clone(),
        input: input.account(slice),
        unheld: slice.unheld(&input.records),
        units: slice.unit_count(&input.records),
        key: key.clone(),
        min_units,
        groups,
        rows,
    })
}
