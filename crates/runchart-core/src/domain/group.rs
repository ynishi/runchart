//! The groups of a condition: the units split by the value of one key, in
//! the order they are shown, with the values of few units folded into one.
//!
//! ```text
//! units by value of the key ──► values with at least min_units units,
//!   (and the units without it)    most units first, a tie in the order of
//!                                 the values
//!                               ──► not recorded (when some unit has none)
//!                               ──► other (k values): every value folded
//! ```
//!
//! Every breakdown by a condition orders and folds its rows with
//! [`grouping`]: `by-factor`, `value-by-factor`, `by-reason` with `keys`
//! and `report --by`. Their headings are [`Group::heading`].
//!
//! Invariants:
//!
//! - each value of the key is in exactly one group, and a unit without the
//!   key is in the group `not recorded`, never merged into another: the
//!   groups add up to the units;
//! - the order and the folding are decided here and nowhere else.

use std::collections::{BTreeMap, BTreeSet};

/// One group of the units split by a condition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Group {
    /// The units with this value of the key.
    Value(String),
    /// The units that do not record the key.
    NotRecorded,
    /// The units with any of these values: the values of fewer units than
    /// the least asked for, folded into one group.
    Folded(BTreeSet<String>),
}

impl Group {
    /// Whether a unit with this value of the key (`None`: not recorded)
    /// belongs to the group.
    #[must_use]
    pub fn holds(&self, value: Option<&str>) -> bool {
        match (self, value) {
            (Self::Value(wanted), Some(value)) => wanted == value,
            (Self::NotRecorded, None) => true,
            (Self::Folded(values), Some(value)) => values.contains(value),
            (Self::Value(_) | Self::Folded(_), None) | (Self::NotRecorded, Some(_)) => false,
        }
    }

    /// The heading of the group under the key: `<key> = <value>`,
    /// `<key>: not recorded`, or `<key>: other (<k> values)` (`(1 value)`
    /// for one).
    #[must_use]
    pub fn heading(&self, key: &str) -> String {
        match self {
            Self::Value(value) => format!("{key} = {value}"),
            Self::NotRecorded => format!("{key}: not recorded"),
            Self::Folded(values) => match values.len() {
                1 => format!("{key}: other (1 value)"),
                count => format!("{key}: other ({count} values)"),
            },
        }
    }
}

/// The groups of a key, in the order they are shown: each value with at
/// least `min_units` units, most units first (a tie in the order of the
/// values); then `not recorded` when `not_recorded` is above 0; then one
/// group folding every value with fewer units, when there is one. A
/// `min_units` of 0 or 1 folds nothing.
#[must_use]
pub fn grouping(counts: &BTreeMap<String, u64>, not_recorded: u64, min_units: u64) -> Vec<Group> {
    let mut shown: Vec<(&String, u64)> = Vec::new();
    let mut folded = BTreeSet::new();
    for (value, count) in counts {
        if *count >= min_units {
            shown.push((value, *count));
        } else {
            folded.insert(value.clone());
        }
    }
    shown.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    let mut groups: Vec<Group> = shown
        .into_iter()
        .map(|(value, _)| Group::Value(value.clone()))
        .collect();
    if not_recorded > 0 {
        groups.push(Group::NotRecorded);
    }
    if !folded.is_empty() {
        groups.push(Group::Folded(folded));
    }
    groups
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn counts(pairs: &[(&str, u64)]) -> BTreeMap<String, u64> {
        pairs
            .iter()
            .map(|(value, count)| ((*value).to_owned(), *count))
            .collect()
    }

    #[test]
    fn the_values_are_ordered_by_count_then_not_recorded_then_folded() {
        let groups = grouping(&counts(&[("a", 1), ("b", 3), ("c", 1), ("d", 2)]), 1, 2);
        let headings: Vec<String> = groups.iter().map(|group| group.heading("m")).collect();
        assert_eq!(
            headings,
            ["m = b", "m = d", "m: not recorded", "m: other (2 values)"]
        );
        // Nothing folded, a tie in the order of the values, nothing missing.
        let groups = grouping(&counts(&[("z", 2), ("y", 2)]), 0, 1);
        assert_eq!(
            groups,
            [Group::Value("y".to_owned()), Group::Value("z".to_owned())]
        );
    }

    #[test]
    fn each_value_is_held_by_one_group_only() {
        let all = counts(&[("a", 1), ("b", 3), ("c", 1)]);
        let groups = grouping(&all, 1, 2);
        for value in [Some("a"), Some("b"), Some("c"), None] {
            let holding = groups.iter().filter(|group| group.holds(value)).count();
            assert_eq!(holding, 1, "{value:?}");
        }
        assert_eq!(groups[2].heading("m"), "m: other (2 values)");
        assert_eq!(
            Group::Folded(BTreeSet::from(["x".to_owned()])).heading("m"),
            "m: other (1 value)"
        );
    }
}
