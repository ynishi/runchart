//! Breakdowns of a rate: by the value of each condition, and the bad units by
//! the reason of their verdict.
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
//!   └─ by-reason  the bad units by reason, and `no reason recorded`
//! ```
//!
//! Invariants:
//!
//! - the rows of one key (or of one split value) add up to the units: a unit
//!   without the key, or without the value, is a row of its own and never
//!   merged into another;
//! - the rows of `by-reason` add up to the bad units; a unit with no reason
//!   is in its own row;
//! - nothing in a breakdown reads as a cause: the groups were split after the
//!   fact, and the finding says so.
//!
//! # Parameters
//!
//! | method | keys |
//! |---|---|
//! | `by-factor` | `keys`: a list of condition keys (default: every key a unit has); `split`: a list of value names, each split at its median |
//! | `by-reason` | `latest`: only the latest N units (default: every unit) |
//!
//! # Labels
//!
//! - `by-factor`: `units`; a part `<key> = <value>` for each value and
//!   `<key>: not recorded` with `good`, `rate`, `interval`; per key
//!   `<key>: highest minus lowest` in points, missing for fewer than two
//!   values. Per split value: `<value> median`, the parts
//!   `<value> at or below the median`, `<value> above the median` and
//!   `<value>: not recorded`, and `<value>: highest minus lowest`.
//! - `by-reason`: `bad` (bad out of the units looked at); a part a reason,
//!   most units first, and `no reason recorded`, each with `units` and
//!   `share of bad`. Fewer units than `latest` is too few, with the figures.
//!
//! Neither concludes.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::classic::rate_figures;
use super::{
    AFTER_THE_FACT, Analysis, Evidence, FactorAnalysis, FactorInput, FactorUnit, Finding, Labelled,
    Method, Param, ParamError, Params, Part, Quantity, Reason, Shape, Unit, ValueName,
};
use crate::domain::estimate::{RateEstimate, median};
use crate::domain::fact::{ConditionKey, Verdict};

/// The rate for each value of each condition.
pub const BY_FACTOR: Method = Method::new(
    "by-factor",
    "the rate for each value of each condition, and of each value split at its median",
    Shape::Factors,
    build_by_factor,
);

/// The bad units by the reason of their verdict.
pub const BY_REASON: Method = Method::new(
    "by-reason",
    "the bad units by the reason of their verdict",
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

/// The parts of one way of grouping the units, and the spread of their
/// rates: the highest minus the lowest, in points.
fn grouped(
    mut finding: Finding,
    name: &str,
    groups: Vec<(String, Tally)>,
    not_recorded: Tally,
) -> Finding {
    let rates: Vec<f64> = groups
        .iter()
        .filter_map(|(_, tally)| tally.estimate().rate)
        .collect();
    for (heading, tally) in groups {
        finding = finding.part(Part {
            heading,
            figures: rate_figures(&tally.estimate()),
        });
    }
    if not_recorded.total > 0 {
        finding = finding.part(Part {
            heading: format!("{name}: not recorded"),
            figures: rate_figures(&not_recorded.estimate()),
        });
    }
    let highest = rates.iter().copied().reduce(f64::max);
    let lowest = rates.iter().copied().reduce(f64::min);
    let spread = match (rates.len(), highest, lowest) {
        (0, _, _) => Quantity::Missing("no value recorded".to_owned()),
        (1, _, _) => Quantity::Missing("one value only".to_owned()),
        (_, Some(highest), Some(lowest)) => {
            Quantity::scalar((highest - lowest) * 100.0, Unit::Points)
        }
        _ => Quantity::Missing("no value recorded".to_owned()),
    };
    finding.figure(format!("{name}: highest minus lowest"), spread)
}

// ----------------------------------------------------------------- by-factor

#[derive(Debug)]
struct ByFactor {
    keys: Option<Vec<ConditionKey>>,
    split: Vec<ValueName>,
}

fn build_by_factor(params: &mut Params) -> Result<Analysis, ParamError> {
    let keys = match texts(params, "keys")? {
        None => None,
        Some(keys) => Some(
            keys.into_iter()
                .map(|key| {
                    ConditionKey::new(key)
                        .map_err(|_| params.invalid("keys", "a list of condition keys"))
                })
                .collect::<Result<Vec<_>, _>>()?,
        ),
    };
    let split = texts(params, "split")?
        .unwrap_or_default()
        .into_iter()
        .map(|name| {
            ValueName::new(name).map_err(|_| params.invalid("split", "a list of value names"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Analysis::Factors(Arc::new(ByFactor { keys, split })))
}

impl ByFactor {
    fn by_key(finding: Finding, units: &[FactorUnit], key: &ConditionKey) -> Finding {
        let mut groups: BTreeMap<&str, Tally> = BTreeMap::new();
        let mut not_recorded = Tally::default();
        for unit in units {
            match unit.conditions.get(key) {
                Some(value) => groups.entry(value.as_str()).or_default().add(unit.verdict),
                None => not_recorded.add(unit.verdict),
            }
        }
        let groups = groups
            .into_iter()
            .map(|(value, tally)| (format!("{key} = {value}"), tally))
            .collect();
        grouped(finding, key.as_str(), groups, not_recorded)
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
        let groups = [
            (format!("{name} at or below the median"), low),
            (format!("{name} above the median"), high),
        ]
        .into_iter()
        .filter(|(_, tally)| tally.total > 0)
        .collect();
        grouped(finding, name.as_str(), groups, not_recorded)
    }
}

impl FactorAnalysis for ByFactor {
    fn analyse(&self, input: &FactorInput<'_>) -> Finding {
        let units = input.units;
        if units.is_empty() {
            return Finding::unavailable(BY_FACTOR.name, "none yet");
        }
        let keys: Vec<ConditionKey> = match &self.keys {
            Some(keys) => keys.clone(),
            None => units
                .iter()
                .flat_map(|unit| unit.conditions.keys())
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
        };
        let mut finding = Finding::new(BY_FACTOR.name, Evidence::Enough)
            .figure("units", Quantity::Count(units.len() as u64));
        for key in &keys {
            finding = Self::by_key(finding, units, key);
        }
        for name in &self.split {
            finding = Self::by_split(finding, units, name);
        }
        finding.note(AFTER_THE_FACT)
    }
}

// ----------------------------------------------------------------- by-reason

#[derive(Debug)]
struct ByReason {
    latest: Option<usize>,
}

fn build_by_reason(params: &mut Params) -> Result<Analysis, ParamError> {
    let latest = match params.whole("latest", 1)? {
        None => None,
        Some(latest) => Some(
            usize::try_from(latest)
                .map_err(|_| params.invalid("latest", "a smaller whole number"))?,
        ),
    };
    Ok(Analysis::Factors(Arc::new(ByReason { latest })))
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
        let mut by_reason: BTreeMap<&Reason, u64> = BTreeMap::new();
        let mut no_reason = 0_u64;
        let mut bad = 0_u64;
        for unit in looked.iter().filter(|unit| unit.verdict == Verdict::Bad) {
            bad += 1;
            match &unit.reason {
                Some(reason) => *by_reason.entry(reason).or_default() += 1,
                None => no_reason += 1,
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
        let mut reasons: Vec<(&Reason, u64)> = by_reason.into_iter().collect();
        // Most units first; a tie in the order of the reasons.
        reasons.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        let rows = reasons
            .into_iter()
            .map(|(reason, count)| (reason.to_string(), count))
            .chain((no_reason > 0).then(|| ("no reason recorded".to_owned(), no_reason)));
        for (heading, count) in rows {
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
        }
        finding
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
}
