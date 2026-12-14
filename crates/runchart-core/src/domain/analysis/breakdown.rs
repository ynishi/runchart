//! Breakdowns: a rate and a value by the value of each condition, and the
//! bad units by the reason of their verdict.
//!
//! ```text
//! units of a rate, each with its verdict, reason, conditions and values
//!   │
//!   ├─ by-factor  for each condition key: a row a value, and `not recorded`
//!   │             for each value name split at its median: two rows, and
//!   │             `not recorded`
//!   │             each row: good out of counted, rate, Wilson interval;
//!   │             per key: the highest rate minus the lowest, in points
//!   │
//!   └─ by-reason  the bad units by reason, and `no reason recorded`;
//!                 with `keys`, under each reason a row for each value of
//!                 each key, with the count of its units
//!
//! a series of a value, with the conditions of each unit
//!   │
//!   └─ value-by-factor  for each condition key: a row a value, and `not
//!                       recorded`; each row: the summary of the value;
//!                       per key: the highest median over the lowest
//! ```
//!
//! The rows of a key are ordered and folded by
//! [`grouping`], as every breakdown by a
//! condition is. A key derived from the time of a trial (`@day`, `@week`,
//! `@month`, `@hour`, `@weekday`) is read when it is named in `keys`; the
//! default keys are those the units record. The values of `@hour` and
//! `@weekday` are shown in clock and week order
//! ([`GroupOrder`]), not by their count.
//!
//! Invariants:
//!
//! - the rows of one key (or of one split value) add up to the units: a unit
//!   without the key, or without the value, is a row of its own and never
//!   merged into another, and the values folded by `min_units` are one row
//!   that says how many values it holds;
//! - the rows of `by-reason` add up to the bad units; a unit with no reason
//!   is in its own row; the rows of one key under a reason add up to the
//!   units of the reason;
//! - for a rate metric with the default rule (the last judgement stands),
//!   the units `by-reason` counts under a reason are the units a slice
//!   `reason <lens>=<reason>` selects
//!   ([`Judged`](crate::domain::slice::Judged)), since both read the
//!   standing judgement by the same function; a slice always reads the last
//!   judgement, so for a metric whose rule is `first` the two can differ;
//! - nothing in a breakdown reads as a cause: the groups were split after the
//!   fact, and the finding says so.
//!
//! # Parameters
//!
//! | method | keys |
//! |---|---|
//! | `by-factor` | `keys`: a list of condition keys (default: every key a unit has); `split`: a list of value names, each split at its median; `min_units` (a whole number of at least 1, default 1: nothing folded): the values of a key with fewer units are folded into one part |
//! | `value-by-factor` | `keys` and `min_units`, as for `by-factor` |
//! | `by-reason` | `latest`: only the latest N units (default: every unit); `keys`: a list of condition keys, any derived key allowed, each broken down under every reason (default: none); `min_units` (only with `keys`), as for `by-factor`, over the units of one reason |
//!
//! # Labels
//!
//! - `by-factor`: `units`; a part `<key> = <value>` for each value with at
//!   least `min_units` units, most units first (a tie in the order of the
//!   values), then `<key>: not recorded`, then `<key>: other (<k> values)`
//!   (`(1 value)` for one) holding the units of the values folded; each part
//!   with `good`, `rate`, `interval`. Per key `<key>: highest minus lowest`
//!   in points, over the parts `<key> = <value>` only (not `not recorded`,
//!   not the folded part, which mixes values), missing for fewer than two.
//!   Per split value: `<value> median`, the parts
//!   `<value> at or below the median`, `<value> above the median` and
//!   `<value>: not recorded`, and `<value>: highest minus lowest`.
//! - `value-by-factor`: `units` (the units counted in the series); per key
//!   the parts of `by-factor`, in the same order, each with the figures of
//!   the method `summary` (`count`, `median`, `max`, `sum`, `mean`, `p90`,
//!   and from 10 units `share of the largest tenth`), and `<key>: highest
//!   median over lowest` (a ratio) over the parts `<key> = <value>` only,
//!   missing for fewer than two or a lowest median of 0. The counts and the
//!   sums of the parts of a key add up to those of the series.
//! - `by-reason`: `bad` (bad out of the units looked at); a part a reason,
//!   most units first, and `no reason recorded`, each with `units` and
//!   `share of bad`. Fewer units than `latest` is too few, with the figures.
//!   With `keys`, each part of a reason is followed, for each key in the
//!   order given, by the parts `<reason>, <key> = <value>`, `<reason>,
//!   <key>: not recorded` and `<reason>, <key>: other (<k> values)`, in the
//!   order and with the folding of `by-factor` over the units of the reason,
//!   each with `units`; the note says the groups were split after the fact.
//!
//! Neither concludes.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::classic::{rate_figures, summary_figures};
use super::{
    AFTER_THE_FACT, Analysis, Evidence, FactorAnalysis, FactorInput, FactorUnit, Finding, Labelled,
    Method, Param, ParamError, Params, Part, Quantity, Reason, Shape, Unit, ValueAnalysis,
    ValueInput, ValueName,
};
use crate::domain::estimate::{RateEstimate, ValueSummary, median};
use crate::domain::fact::{ConditionKey, Conditions, Verdict};
use crate::domain::group::{Group, GroupOrder, grouping};
use crate::domain::period::DerivedKey;

/// The rate for each value of each condition.
pub const BY_FACTOR: Method = Method::new(
    "by-factor",
    "the rate for each value of each condition, and of each value split at its median",
    Shape::Factors,
    build_by_factor,
);

/// The summary of a value for each value of each condition.
pub const VALUE_BY_FACTOR: Method = Method::new(
    "value-by-factor",
    "the summary of a value for each value of each condition, and the highest median over the lowest",
    Shape::Value,
    build_value_by_factor,
);

/// The bad units by the reason of their verdict, and each reason by the
/// values of a condition.
pub const BY_REASON: Method = Method::new(
    "by-reason",
    "the bad units by the reason of their verdict, and each reason by the values of each condition named",
    Shape::Factors,
    build_by_reason,
);

/// Takes a list of text.
fn texts(params: &mut Params, key: &str) -> Result<Option<Vec<String>>, ParamError> {
    let Some(list) = params.list(key)? else {
        return Ok(None);
    };
    list.into_iter()
        .map(|item| match item {
            Param::Text(text) => Ok(text),
            _ => Err(params.invalid(key, "a list of text")),
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

/// Good and counted, one group.
#[derive(Debug, Clone, Copy, Default)]
struct Tally {
    good: u64,
    total: u64,
}

impl Tally {
    fn add(&mut self, verdict: Verdict) {
        self.total += 1;
        if verdict == Verdict::Good {
            self.good += 1;
        }
    }

    fn estimate(self) -> RateEstimate {
        RateEstimate::new(self.good, self.total)
    }
}

/// The reason a spread over the values shown has no figure: none or one
/// value shown (`folded`: some values were folded by `min_units`).
fn no_spread(shown: usize, folded: bool) -> Option<Quantity> {
    match shown {
        0 if folded => Some(Quantity::Missing(
            "no value has as many units as min_units".to_owned(),
        )),
        0 => Some(Quantity::Missing("no value recorded".to_owned())),
        1 => Some(Quantity::Missing("one value only".to_owned())),
        _ => None,
    }
}

/// The parts of one way of grouping the units, in the order given, and the
/// spread of their rates: the highest minus the lowest, in points, over the
/// parts of a value only (`shown`), without `not recorded` and without the
/// folded part (which mixes values).
fn grouped(mut finding: Finding, name: &str, parts: Vec<(Group, String, Tally)>) -> Finding {
    let folded = parts
        .iter()
        .any(|(group, _, _)| matches!(group, Group::Folded(_)));
    let rates: Vec<f64> = parts
        .iter()
        .filter(|(group, _, _)| matches!(group, Group::Value(_)))
        .filter_map(|(_, _, tally)| tally.estimate().rate)
        .collect();
    for (_, heading, tally) in parts {
        finding = finding.part(Part {
            heading,
            figures: rate_figures(&tally.estimate()),
        });
    }
    let highest = rates.iter().copied().reduce(f64::max);
    let lowest = rates.iter().copied().reduce(f64::min);
    let spread = match (no_spread(rates.len(), folded), highest, lowest) {
        (Some(missing), _, _) => missing,
        (None, Some(highest), Some(lowest)) => {
            Quantity::scalar((highest - lowest) * 100.0, Unit::Points)
        }
        (None, _, _) => Quantity::Missing("no value recorded".to_owned()),
    };
    finding.figure(format!("{name}: highest minus lowest"), spread)
}

/// The keys a breakdown reads: those given, or every key a unit records
/// (the keys derived from the time are read only when named).
fn keys_of<'a>(
    given: Option<&[ConditionKey]>,
    conditions: impl Iterator<Item = &'a Conditions>,
) -> Vec<ConditionKey> {
    match given {
        Some(keys) => keys.to_vec(),
        None => conditions
            .flat_map(Conditions::keys)
            .filter(|key| !key.is_derived())
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect(),
    }
}

/// Takes `keys`, a list of condition keys.
fn keys_param(params: &mut Params) -> Result<Option<Vec<ConditionKey>>, ParamError> {
    match texts(params, "keys")? {
        None => Ok(None),
        Some(keys) => keys
            .into_iter()
            .map(|key| {
                ConditionKey::new(key)
                    .ok()
                    .filter(|key| DerivedKey::check(key).is_ok())
                    .ok_or_else(|| params.invalid("keys", "a list of condition keys"))
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
    }
}

// ----------------------------------------------------------------- by-factor

#[derive(Debug)]
struct ByFactor {
    keys: Option<Vec<ConditionKey>>,
    split: Vec<ValueName>,
    min_units: u64,
}

fn build_by_factor(params: &mut Params) -> Result<Analysis, ParamError> {
    let keys = keys_param(params)?;
    let split = texts(params, "split")?
        .unwrap_or_default()
        .into_iter()
        .map(|name| {
            ValueName::new(name).map_err(|_| params.invalid("split", "a list of value names"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let min_units = params.whole_or("min_units", 1, 1)?;
    Ok(Analysis::Factors(Arc::new(ByFactor {
        keys,
        split,
        min_units,
    })))
}

impl ByFactor {
    fn by_key(&self, finding: Finding, units: &[FactorUnit], key: &ConditionKey) -> Finding {
        let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
        let mut not_recorded = Tally::default();
        for unit in units {
            match unit.conditions.get(key) {
                Some(value) => tallies.entry(value.clone()).or_default().add(unit.verdict),
                None => not_recorded.add(unit.verdict),
            }
        }
        let counts: BTreeMap<String, u64> = tallies
            .iter()
            .map(|(value, tally)| (value.clone(), tally.total))
            .collect();
        // The order and the folding are those of every breakdown.
        let order = GroupOrder::of(key);
        let parts = grouping(&counts, not_recorded.total, self.min_units, order)
            .into_iter()
            .map(|group| {
                let tally = match &group {
                    Group::Value(value) => tallies.get(value).copied().unwrap_or_default(),
                    Group::NotRecorded => not_recorded,
                    Group::Folded(values) => {
                        let mut sum = Tally::default();
                        for one in values.iter().filter_map(|value| tallies.get(value)) {
                            sum.good += one.good;
                            sum.total += one.total;
                        }
                        sum
                    }
                };
                let heading = group.heading(key.as_str());
                (group, heading, tally)
            })
            .collect();
        grouped(finding, key.as_str(), parts)
    }

    fn by_split(finding: Finding, units: &[FactorUnit], name: &ValueName) -> Finding {
        let carried: Vec<f64> = units
            .iter()
            .filter_map(|unit| unit.values.get(name).copied())
            .collect();
        let Some(middle) = median(&carried) else {
            return finding.figure(
                format!("{name} median"),
                Quantity::Missing("no unit carries the value".to_owned()),
            );
        };
        let finding = finding.figure(
            format!("{name} median"),
            Quantity::scalar(middle, Unit::Number),
        );
        let (mut low, mut high, mut not_recorded) =
            (Tally::default(), Tally::default(), Tally::default());
        for unit in units {
            match unit.values.get(name) {
                Some(value) if *value <= middle => low.add(unit.verdict),
                Some(_) => high.add(unit.verdict),
                None => not_recorded.add(unit.verdict),
            }
        }
        let below = format!("{name} at or below the median");
        let above = format!("{name} above the median");
        let parts = [
            (Group::Value(below.clone()), below, low),
            (Group::Value(above.clone()), above, high),
            (
                Group::NotRecorded,
                Group::NotRecorded.heading(name.as_str()),
                not_recorded,
            ),
        ]
        .into_iter()
        .filter(|(_, _, tally)| tally.total > 0)
        .collect();
        grouped(finding, name.as_str(), parts)
    }
}

impl FactorAnalysis for ByFactor {
    fn analyse(&self, input: &FactorInput<'_>) -> Finding {
        let units = input.units;
        if units.is_empty() {
            return Finding::unavailable(BY_FACTOR.name, "none yet");
        }
        let keys = keys_of(
            self.keys.as_deref(),
            units.iter().map(|unit| &unit.conditions),
        );
        let mut finding = Finding::new(BY_FACTOR.name, Evidence::Enough)
            .figure("units", Quantity::Count(units.len() as u64));
        for key in &keys {
            finding = self.by_key(finding, units, key);
        }
        for name in &self.split {
            finding = Self::by_split(finding, units, name);
        }
        finding.note(AFTER_THE_FACT)
    }
}

// ----------------------------------------------------------- value-by-factor

#[derive(Debug)]
struct ValueByFactor {
    keys: Option<Vec<ConditionKey>>,
    min_units: u64,
}

fn build_value_by_factor(params: &mut Params) -> Result<Analysis, ParamError> {
    let keys = keys_param(params)?;
    let min_units = params.whole_or("min_units", 1, 1)?;
    Ok(Analysis::Value(Arc::new(ValueByFactor { keys, min_units })))
}

impl ValueByFactor {
    fn by_key(&self, mut finding: Finding, input: &ValueInput<'_>, key: &ConditionKey) -> Finding {
        let mut by_value: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        let mut not_recorded = Vec::new();
        for point in input.series.points() {
            let value = point.value.get();
            match input
                .conditions
                .get(&point.unit)
                .and_then(|conditions| conditions.get(key))
            {
                Some(condition) => by_value.entry(condition.clone()).or_default().push(value),
                None => not_recorded.push(value),
            }
        }
        let counts: BTreeMap<String, u64> = by_value
            .iter()
            .map(|(condition, values)| (condition.clone(), values.len() as u64))
            .collect();
        let mut medians = Vec::new();
        let mut folded = false;
        let order = GroupOrder::of(key);
        for group in grouping(&counts, not_recorded.len() as u64, self.min_units, order) {
            let values: Vec<f64> = match &group {
                Group::Value(condition) => by_value.get(condition).cloned().unwrap_or_default(),
                Group::NotRecorded => not_recorded.clone(),
                Group::Folded(conditions) => {
                    folded = true;
                    conditions
                        .iter()
                        .filter_map(|condition| by_value.get(condition))
                        .flatten()
                        .copied()
                        .collect()
                }
            };
            let summary = ValueSummary::of_values(&values);
            if let (Group::Value(_), Some(median)) = (&group, summary.median) {
                medians.push(median);
            }
            finding = finding.part(Part {
                heading: group.heading(key.as_str()),
                figures: summary_figures(&summary),
            });
        }
        let highest = medians.iter().copied().reduce(f64::max);
        let lowest = medians.iter().copied().reduce(f64::min);
        let ratio = match (no_spread(medians.len(), folded), highest, lowest) {
            (Some(missing), _, _) => missing,
            (None, Some(highest), Some(lowest)) if lowest > 0.0 => {
                Quantity::scalar(highest / lowest, Unit::Ratio)
            }
            (None, _, _) => Quantity::Missing("the lowest median is 0".to_owned()),
        };
        finding.figure(format!("{key}: highest median over lowest"), ratio)
    }
}

impl ValueAnalysis for ValueByFactor {
    fn analyse(&self, input: &ValueInput<'_>) -> Finding {
        let points = input.series.points();
        if points.is_empty() {
            return Finding::unavailable(VALUE_BY_FACTOR.name, "none yet");
        }
        let keys = keys_of(
            self.keys.as_deref(),
            points
                .iter()
                .filter_map(|point| input.conditions.get(&point.unit)),
        );
        let mut finding = Finding::new(VALUE_BY_FACTOR.name, Evidence::Enough)
            .figure("units", Quantity::Count(points.len() as u64));
        for key in &keys {
            finding = self.by_key(finding, input, key);
        }
        finding.note(AFTER_THE_FACT)
    }
}

// ----------------------------------------------------------------- by-reason

#[derive(Debug)]
struct ByReason {
    latest: Option<usize>,
    keys: Vec<ConditionKey>,
    min_units: u64,
}

fn build_by_reason(params: &mut Params) -> Result<Analysis, ParamError> {
    let latest = match params.whole("latest", 1)? {
        None => None,
        Some(latest) => Some(
            usize::try_from(latest)
                .map_err(|_| params.invalid("latest", "a smaller whole number"))?,
        ),
    };
    let keys = keys_param(params)?.unwrap_or_default();
    // `min_units` folds the values of a key: without `keys` it would fold
    // nothing, so it is refused rather than ignored.
    let min_units = match params.whole("min_units", 1)? {
        Some(_) if keys.is_empty() => {
            return Err(params.invalid("min_units", "a fold only with \"keys\""));
        }
        Some(min_units) => min_units,
        None => 1,
    };
    Ok(Analysis::Factors(Arc::new(ByReason {
        latest,
        keys,
        min_units,
    })))
}

/// The parts of one key under one row of `by-reason`: a part for each group
/// of the key over the units of the row, ordered and folded by
/// [`grouping`], each with the count of its units. They add up to the units
/// of the row.
fn reason_key_parts(
    row: &str,
    units: &[&FactorUnit],
    key: &ConditionKey,
    min_units: u64,
) -> Vec<Part> {
    let mut counts: BTreeMap<String, u64> = BTreeMap::new();
    let mut not_recorded = 0_u64;
    for unit in units {
        match unit.conditions.get(key) {
            Some(value) => *counts.entry(value.clone()).or_default() += 1,
            None => not_recorded += 1,
        }
    }
    grouping(&counts, not_recorded, min_units, GroupOrder::of(key))
        .into_iter()
        .map(|group| {
            let count = match &group {
                Group::Value(value) => counts.get(value).copied().unwrap_or_default(),
                Group::NotRecorded => not_recorded,
                Group::Folded(values) => values.iter().filter_map(|value| counts.get(value)).sum(),
            };
            Part {
                heading: format!("{row}, {}", group.heading(key.as_str())),
                figures: vec![Labelled {
                    label: "units".to_owned(),
                    quantity: Quantity::Count(count),
                }],
            }
        })
        .collect()
}

impl FactorAnalysis for ByReason {
    fn analyse(&self, input: &FactorInput<'_>) -> Finding {
        let units = input.units;
        let looked = match self.latest {
            Some(latest) => units.split_at(units.len().saturating_sub(latest)).1,
            None => units,
        };
        if looked.is_empty() {
            return Finding::unavailable(BY_REASON.name, "none yet");
        }
        let evidence = match self.latest {
            Some(latest) if looked.len() < latest => Evidence::TooFew {
                have: looked.len() as u64,
                need: latest as u64,
            },
            _ => Evidence::Enough,
        };
        let mut by_reason: BTreeMap<&Reason, Vec<&FactorUnit>> = BTreeMap::new();
        let mut no_reason: Vec<&FactorUnit> = Vec::new();
        let mut bad = 0_u64;
        for unit in looked.iter().filter(|unit| unit.verdict == Verdict::Bad) {
            bad += 1;
            match &unit.reason {
                Some(reason) => by_reason.entry(reason).or_default().push(unit),
                None => no_reason.push(unit),
            }
        }
        let mut finding = Finding::new(BY_REASON.name, evidence).figure(
            "bad",
            Quantity::Fraction {
                part: bad,
                whole: looked.len() as u64,
            },
        );
        let share = |count: u64| Labelled {
            label: "share of bad".to_owned(),
            quantity: Quantity::scalar(count as f64 / bad as f64, Unit::Proportion),
        };
        let mut reasons: Vec<(&Reason, Vec<&FactorUnit>)> = by_reason.into_iter().collect();
        // Most units first; a tie in the order of the reasons.
        reasons.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
        let rows = reasons
            .into_iter()
            .map(|(reason, units)| (reason.to_string(), units))
            .chain((!no_reason.is_empty()).then(|| ("no reason recorded".to_owned(), no_reason)));
        for (heading, units) in rows {
            let count = units.len() as u64;
            let mut key_parts = Vec::new();
            for key in &self.keys {
                key_parts.extend(reason_key_parts(&heading, &units, key, self.min_units));
            }
            finding = finding.part(Part {
                heading,
                figures: vec![
                    Labelled {
                        label: "units".to_owned(),
                        quantity: Quantity::Count(count),
                    },
                    share(count),
                ],
            });
            for part in key_parts {
                finding = finding.part(part);
            }
        }
        if self.keys.is_empty() {
            finding
        } else {
            finding.note(AFTER_THE_FACT)
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::super::build;
    use super::*;
    use crate::domain::estimate::Baseline;
    use crate::domain::fact::{Conditions, Timestamp, UnitId};

    fn unit(index: usize, good: bool, model: Option<&str>, reason: Option<&str>) -> FactorUnit {
        let mut conditions = Conditions::new();
        if let Some(model) = model {
            conditions.insert(ConditionKey::new("model").unwrap(), model.to_owned());
        }
        FactorUnit {
            unit: UnitId::new(format!("u{index}")).unwrap(),
            at: Timestamp::from_millis(index as i64),
            verdict: if good { Verdict::Good } else { Verdict::Bad },
            reason: reason.map(|reason| Reason::new(reason).unwrap()),
            conditions,
            values: BTreeMap::from([(ValueName::new("cost").unwrap(), index as f64)]),
        }
    }

    fn run(name: &str, given: BTreeMap<String, Param>, units: &[FactorUnit]) -> Finding {
        let Analysis::Factors(analysis) = build(name, given).unwrap() else {
            panic!("a factor analysis");
        };
        analysis.analyse(&FactorInput {
            units,
            baseline: Baseline::default(),
        })
    }

    fn whole(figures: &[Labelled], label: &str) -> u64 {
        match figures
            .iter()
            .find(|figure| figure.label == label)
            .map(|f| &f.quantity)
        {
            Some(Quantity::Fraction { whole, .. }) => *whole,
            Some(Quantity::Count(count)) => *count,
            other => panic!("{label}: {other:?}"),
        }
    }

    #[test]
    fn the_rows_of_a_key_add_up_to_the_units_and_name_the_spread() {
        let units = [
            unit(0, true, Some("a"), None),
            unit(1, false, Some("a"), None),
            unit(2, true, Some("b"), None),
            unit(3, true, None, None),
        ];
        let finding = run("by-factor", BTreeMap::new(), &units);
        let headings: Vec<&str> = finding.parts().iter().map(|p| p.heading.as_str()).collect();
        assert_eq!(headings, ["model = a", "model = b", "model: not recorded"]);
        let total: u64 = finding
            .parts()
            .iter()
            .map(|p| whole(&p.figures, "good"))
            .sum();
        assert_eq!(total, 4);
        let spread = finding
            .figures()
            .iter()
            .find(|figure| figure.label == "model: highest minus lowest")
            .unwrap();
        assert_eq!(spread.quantity, Quantity::scalar(50.0, Unit::Points));
        assert_eq!(finding.notes(), [AFTER_THE_FACT.to_owned()]);
        assert!(finding.conclusion().is_none());
    }

    fn models() -> Vec<FactorUnit> {
        vec![
            unit(0, true, Some("a"), None),
            unit(1, true, Some("b"), None),
            unit(2, true, Some("b"), None),
            unit(3, false, Some("b"), None),
            unit(4, false, Some("c"), None),
            unit(5, true, Some("d"), None),
            unit(6, true, Some("d"), None),
            unit(7, true, None, None),
        ]
    }

    fn headings(finding: &Finding) -> Vec<&str> {
        finding.parts().iter().map(|p| p.heading.as_str()).collect()
    }

    fn spread(finding: &Finding) -> Quantity {
        finding
            .figures()
            .iter()
            .find(|figure| figure.label == "model: highest minus lowest")
            .unwrap()
            .quantity
            .clone()
    }

    #[test]
    fn the_values_of_a_key_are_listed_by_their_count() {
        let finding = run("by-factor", BTreeMap::new(), &models());
        assert_eq!(
            headings(&finding),
            [
                "model = b",
                "model = d",
                "model = a",
                "model = c",
                "model: not recorded"
            ]
        );
        // From c (0 of 1) to a and d (all good).
        assert_eq!(spread(&finding), Quantity::scalar(100.0, Unit::Points));
    }

    #[test]
    fn the_values_with_fewer_units_than_min_units_are_folded_into_one_part() {
        let given = BTreeMap::from([("min_units".to_owned(), Param::Number(2.0))]);
        let finding = run("by-factor", given, &models());
        assert_eq!(
            headings(&finding),
            [
                "model = b",
                "model = d",
                "model: not recorded",
                "model: other (2 values)"
            ]
        );
        let folded = finding.parts().last().unwrap();
        assert_eq!(
            folded.figures[0].quantity,
            Quantity::Fraction { part: 1, whole: 2 }
        );
        let total: u64 = finding
            .parts()
            .iter()
            .map(|p| whole(&p.figures, "good"))
            .sum();
        assert_eq!(total, 8);
        // Over b (2 of 3) and d (2 of 2) only: the folded part is left out.
        let Quantity::Scalar { value, .. } = spread(&finding) else {
            panic!("a number");
        };
        assert!((value - 100.0 / 3.0).abs() < 1e-9, "{value}");
        let refused = BTreeMap::from([("min_units".to_owned(), Param::Number(0.0))]);
        assert!(build("by-factor", refused).is_err());
    }

    #[test]
    fn a_key_with_one_value_has_no_spread_and_a_value_splits_at_its_median() {
        let units = [
            unit(0, true, Some("a"), None),
            unit(1, false, Some("a"), None),
            unit(2, true, Some("a"), None),
            unit(3, false, Some("a"), None),
        ];
        let given = BTreeMap::from([(
            "split".to_owned(),
            Param::List(vec![Param::Text("cost".to_owned())]),
        )]);
        let finding = run("by-factor", given, &units);
        let label = |label: &str| {
            finding
                .figures()
                .iter()
                .find(|figure| figure.label == label)
                .unwrap()
                .quantity
                .clone()
        };
        assert!(matches!(
            label("model: highest minus lowest"),
            Quantity::Missing(_)
        ));
        assert_eq!(label("cost median"), Quantity::scalar(1.5, Unit::Number));
        assert!(
            finding
                .parts()
                .iter()
                .any(|part| part.heading == "cost above the median")
        );
    }

    #[test]
    fn by_factor_reads_a_derived_key_only_when_named() {
        let mut units = models();
        for unit in &mut units {
            unit.conditions
                .insert(ConditionKey::new("@month").unwrap(), "2026-12".to_owned());
        }
        let default = run("by-factor", BTreeMap::new(), &units);
        assert!(headings(&default).iter().all(|h| !h.starts_with('@')));
        let named = BTreeMap::from([(
            "keys".to_owned(),
            Param::List(vec![Param::Text("@month".to_owned())]),
        )]);
        let finding = run("by-factor", named, &units);
        assert_eq!(headings(&finding), ["@month = 2026-12"]);
        let unknown = BTreeMap::from([(
            "keys".to_owned(),
            Param::List(vec![Param::Text("@year".to_owned())]),
        )]);
        assert!(build("by-factor", unknown).is_err());
    }

    fn value_by_factor(given: BTreeMap<String, Param>) -> Finding {
        use crate::domain::metric::tests::cost_series;
        // Six units u0000 to u0005: model a (1, 2, 3), b (10, 30), none (5).
        let series = cost_series(&[1.0, 10.0, 2.0, 30.0, 3.0, 5.0]);
        let models = [Some("a"), Some("b"), Some("a"), Some("b"), Some("a"), None];
        let conditions: BTreeMap<UnitId, Conditions> = models
            .iter()
            .enumerate()
            .map(|(index, model)| {
                let mut conditions = Conditions::new();
                if let Some(model) = model {
                    conditions.insert(ConditionKey::new("model").unwrap(), (*model).to_owned());
                }
                (UnitId::new(format!("u{index:04}")).unwrap(), conditions)
            })
            .collect();
        let Analysis::Value(analysis) = build("value-by-factor", given).unwrap() else {
            panic!("a value analysis");
        };
        analysis.analyse(&ValueInput {
            series: &series,
            conditions: &conditions,
        })
    }

    fn part_figure<'a>(part: &'a Part, label: &str) -> &'a Quantity {
        &part
            .figures
            .iter()
            .find(|figure| figure.label == label)
            .unwrap()
            .quantity
    }

    #[test]
    fn value_by_factor_gives_the_summary_of_each_value_and_the_ratio_of_medians() {
        let finding = value_by_factor(BTreeMap::new());
        assert_eq!(
            headings(&finding),
            ["model = a", "model = b", "model: not recorded"]
        );
        let parts = finding.parts();
        // a: median 2, sum 6; b: median 20, sum 40; none: 5.
        assert_eq!(
            part_figure(&parts[0], "median"),
            &Quantity::scalar(2.0, Unit::Number)
        );
        assert_eq!(
            part_figure(&parts[1], "sum"),
            &Quantity::scalar(40.0, Unit::Number)
        );
        // The sums of the parts add up to the sum of the whole, 51.
        let total: f64 = parts
            .iter()
            .map(|part| match part_figure(part, "sum") {
                Quantity::Scalar { value, .. } => *value,
                other => panic!("{other:?}"),
            })
            .sum();
        assert!((total - 51.0).abs() < 1e-12);
        let ratio = finding
            .figures()
            .iter()
            .find(|figure| figure.label == "model: highest median over lowest")
            .unwrap();
        assert_eq!(ratio.quantity, Quantity::scalar(10.0, Unit::Ratio));
        assert_eq!(finding.notes(), [AFTER_THE_FACT.to_owned()]);
        assert!(finding.conclusion().is_none());
        // With min_units 3, b is folded and a stands alone: no ratio.
        let folded = value_by_factor(BTreeMap::from([(
            "min_units".to_owned(),
            Param::Number(3.0),
        )]));
        assert_eq!(
            headings(&folded),
            ["model = a", "model: not recorded", "model: other (1 value)"]
        );
        assert!(matches!(
            folded.figures()[1].quantity,
            Quantity::Missing(ref why) if why == "one value only"
        ));
    }

    #[test]
    fn the_bad_units_by_reason_add_up_and_no_reason_is_its_own_row() {
        let units = [
            unit(0, false, None, Some("spec")),
            unit(1, false, None, Some("env")),
            unit(2, false, None, Some("spec")),
            unit(3, false, None, None),
            unit(4, true, None, None),
        ];
        let finding = run("by-reason", BTreeMap::new(), &units);
        let headings: Vec<&str> = finding.parts().iter().map(|p| p.heading.as_str()).collect();
        assert_eq!(headings, ["spec", "env", "no reason recorded"]);
        let counted: u64 = finding
            .parts()
            .iter()
            .map(|p| whole(&p.figures, "units"))
            .sum();
        assert_eq!(counted, 4);
        let latest = BTreeMap::from([("latest".to_owned(), Param::Number(2.0))]);
        let finding = run("by-reason", latest, &units);
        assert_eq!(whole(finding.figures(), "bad"), 2);
        let headings: Vec<&str> = finding.parts().iter().map(|p| p.heading.as_str()).collect();
        assert_eq!(headings, ["no reason recorded"]);
    }

    fn reasons_by_model(min_units: f64) -> Finding {
        let units = [
            unit(0, false, Some("a"), Some("spec")),
            unit(1, false, Some("a"), Some("spec")),
            unit(2, false, Some("b"), Some("spec")),
            unit(3, false, None, Some("spec")),
            unit(4, false, Some("a"), Some("env")),
            unit(5, true, Some("c"), None),
            unit(6, false, Some("c"), None),
        ];
        let given = BTreeMap::from([
            (
                "keys".to_owned(),
                Param::List(vec![Param::Text("model".to_owned())]),
            ),
            ("min_units".to_owned(), Param::Number(min_units)),
        ]);
        run("by-reason", given, &units)
    }

    fn units_of(finding: &Finding, prefix: &str) -> u64 {
        finding
            .parts()
            .iter()
            .filter(|part| part.heading.starts_with(prefix))
            .map(|part| whole(&part.figures, "units"))
            .sum()
    }

    #[test]
    fn by_reason_breaks_each_reason_down_by_a_key_and_the_rows_add_up() {
        let finding = reasons_by_model(1.0);
        assert_eq!(
            headings(&finding),
            [
                "spec",
                "spec, model = a",
                "spec, model = b",
                "spec, model: not recorded",
                "env",
                "env, model = a",
                "no reason recorded",
                "no reason recorded, model = c",
            ]
        );
        // spec: 4 units, a 2 + b 1 + not recorded 1.
        assert_eq!(whole(&finding.parts()[0].figures, "units"), 4);
        assert_eq!(units_of(&finding, "spec, model"), 4);
        assert_eq!(whole(&finding.parts()[1].figures, "units"), 2);
        assert_eq!(units_of(&finding, "env, model"), 1);
        assert_eq!(units_of(&finding, "no reason recorded, model"), 1);
        assert_eq!(
            finding.figures()[0].quantity,
            Quantity::Fraction { part: 6, whole: 7 }
        );
        assert_eq!(finding.notes(), [AFTER_THE_FACT.to_owned()]);
    }

    #[test]
    fn by_reason_folds_the_values_of_a_reason_with_fewer_units_than_min_units() {
        let finding = reasons_by_model(2.0);
        assert_eq!(
            headings(&finding),
            [
                "spec",
                "spec, model = a",
                "spec, model: not recorded",
                "spec, model: other (1 value)",
                "env",
                "env, model: other (1 value)",
                "no reason recorded",
                "no reason recorded, model: other (1 value)",
            ]
        );
        assert_eq!(units_of(&finding, "spec, model"), 4);
        let folded = &finding.parts()[3];
        assert_eq!(whole(&folded.figures, "units"), 1);
        // Without keys, as before: no breakdown and no note.
        let plain = run(
            "by-reason",
            BTreeMap::new(),
            &[unit(0, false, Some("a"), None)],
        );
        assert_eq!(headings(&plain), ["no reason recorded"]);
        assert!(plain.notes().is_empty());
    }

    #[test]
    fn by_reason_refuses_min_units_without_keys() {
        let given = BTreeMap::from([("min_units".to_owned(), Param::Number(2.0))]);
        assert!(matches!(
            build("by-reason", given),
            Err(ParamError::Invalid { ref key, .. }) if key == "min_units"
        ));
    }
}
