//! The groups of a condition: the units split by the value of one key, in
//! the order they are shown, with the values of few units folded into one.
//!
//! ```text
//! units by value of the key ──► values with at least min_units units,
//!   (and the units without it)    most units first, a tie in the order of
//!                                 the values (a key derived from the time:
//!                                 in the order of time)
//!                               ──► not recorded (when some unit has none)
//!                               ──► other (k values): every value folded
//! ```
//!
//! Every breakdown by a condition orders and folds its rows with
//! [`grouping`]: `by-factor`, `value-by-factor`, `by-reason` with `keys`
//! and `report --by`. Their headings are [`Group::heading`].
//!
//! The values of a key derived from the time are shown in the order of time
//! instead ([`GroupOrder::of`]): the days, the weeks and the months from the
//! earliest, the hours `00` to `23`, the weekdays Monday to Sunday. A reader
//! of such rows looks for how the figure moves from one to the next, or for
//! its shape over the day or the week, which an order by count would break
//! up.
//!
//! Invariants:
//!
//! - each value of the key is in exactly one group, and a unit without the
//!   key is in the group `not recorded`, never merged into another: the
//!   groups add up to the units;
//! - the order and the folding are decided here and nowhere else.

use std::collections::{BTreeMap, BTreeSet};

use super::fact::ConditionKey;
use super::period::DerivedKey;

/// The order the values of a key are shown in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GroupOrder {
    /// Most units first, a tie in the order of the values.
    #[default]
    MostUnitsFirst,
    /// In the order of time of a key derived from it ([`DerivedKey::turn`]):
    /// the periods from the earliest, the hours from `00`, the weekdays
    /// from Monday. A value with no turn comes after those that have one,
    /// in the order of the values.
    InTurn(DerivedKey),
}

impl GroupOrder {
    /// The order of the values of a key: in turn for a key derived from
    /// the time, most units first for every other key. The one place the
    /// order of a key is decided.
    #[must_use]
    pub fn of(key: &ConditionKey) -> Self {
        DerivedKey::of(key).map_or(Self::MostUnitsFirst, Self::InTurn)
    }
}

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
/// least `min_units` units, in the `order` given (most units first with a
/// tie in the order of the values, or in turn); then `not recorded` when
/// `not_recorded` is above 0; then one group folding every value with fewer
/// units, when there is one. A `min_units` of 0 or 1 folds nothing.
#[must_use]
pub fn grouping(
    counts: &BTreeMap<String, u64>,
    not_recorded: u64,
    min_units: u64,
    order: GroupOrder,
) -> Vec<Group> {
    let mut shown: Vec<(&String, u64)> = Vec::new();
    let mut folded = BTreeSet::new();
    for (value, count) in counts {
        if *count >= min_units {
            shown.push((value, *count));
        } else {
            folded.insert(value.clone());
        }
    }
    match order {
        GroupOrder::MostUnitsFirst => {
            shown.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        }
        GroupOrder::InTurn(key) => {
            // A value with no turn sorts after every value that has one.
            let turn = |value: &str| key.turn(value).map_or((1, 0), |turn| (0, turn));
            shown.sort_by(|a, b| turn(a.0).cmp(&turn(b.0)).then_with(|| a.0.cmp(b.0)));
        }
    }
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
        let most = GroupOrder::MostUnitsFirst;
        let groups = grouping(
            &counts(&[("a", 1), ("b", 3), ("c", 1), ("d", 2)]),
            1,
            2,
            most,
        );
        let headings: Vec<String> = groups.iter().map(|group| group.heading("m")).collect();
        assert_eq!(
            headings,
            ["m = b", "m = d", "m: not recorded", "m: other (2 values)"]
        );
        // Nothing folded, a tie in the order of the values, nothing missing.
        let groups = grouping(&counts(&[("z", 2), ("y", 2)]), 0, 1, most);
        assert_eq!(
            groups,
            [Group::Value("y".to_owned()), Group::Value("z".to_owned())]
        );
    }

    #[test]
    fn the_hours_and_the_weekdays_are_shown_in_their_own_order() {
        let key = |text: &str| ConditionKey::new(text).unwrap();
        // Every key derived from the time is shown in turn, and no other.
        for derived in DerivedKey::ALL {
            assert_eq!(
                GroupOrder::of(&key(derived.name())),
                GroupOrder::InTurn(derived)
            );
        }
        for other in ["model", "day", "week"] {
            assert_eq!(GroupOrder::of(&key(other)), GroupOrder::MostUnitsFirst);
        }

        // The week in its order, whatever the counts; a day of too few
        // units is folded, and the units without a value keep their place.
        let week = counts(&[
            ("Sunday", 9),
            ("Friday", 2),
            ("Monday", 5),
            ("Wednesday", 7),
            ("Saturday", 1),
        ]);
        let groups = grouping(&week, 3, 2, GroupOrder::of(&key("@weekday")));
        let headings: Vec<String> = groups
            .iter()
            .map(|group| group.heading("@weekday"))
            .collect();
        assert_eq!(
            headings,
            [
                "@weekday = Monday",
                "@weekday = Wednesday",
                "@weekday = Friday",
                "@weekday = Sunday",
                "@weekday: not recorded",
                "@weekday: other (1 value)",
            ]
        );
        // The hours by the clock, where the order of the counts differs.
        let hours = counts(&[("23", 1), ("09", 5), ("00", 2), ("14", 9)]);
        let groups = grouping(&hours, 0, 1, GroupOrder::of(&key("@hour")));
        let values: Vec<&str> = groups
            .iter()
            .filter_map(|group| match group {
                Group::Value(value) => Some(value.as_str()),
                Group::NotRecorded | Group::Folded(_) => None,
            })
            .collect();
        assert_eq!(values, ["00", "09", "14", "23"]);
        // A value that is no hour comes after the hours.
        let odd = counts(&[("later", 9), ("07", 1)]);
        let groups = grouping(&odd, 0, 1, GroupOrder::InTurn(DerivedKey::Hour));
        assert_eq!(
            groups,
            [
                Group::Value("07".to_owned()),
                Group::Value("later".to_owned())
            ]
        );
    }

    #[test]
    fn the_days_the_weeks_and_the_months_are_shown_from_the_earliest() {
        let key = |text: &str| ConditionKey::new(text).unwrap();
        let values = |groups: &[Group]| -> Vec<String> {
            groups.iter().map(|group| group.heading("k")).collect()
        };
        // Three days, the middle one with the most units and the first
        // with the fewest: by count the order would be 02, 03, 01.
        let days = counts(&[("2026-12-01", 1), ("2026-12-02", 9), ("2026-12-03", 4)]);
        let groups = grouping(&days, 0, 1, GroupOrder::of(&key("@day")));
        assert_eq!(
            values(&groups),
            ["k = 2026-12-01", "k = 2026-12-02", "k = 2026-12-03"]
        );
        // A day of too few units is folded and the units without a moment
        // keep their place, as for any key.
        let groups = grouping(&days, 2, 2, GroupOrder::of(&key("@day")));
        assert_eq!(
            values(&groups),
            [
                "k = 2026-12-02",
                "k = 2026-12-03",
                "k: not recorded",
                "k: other (1 value)"
            ]
        );
        // The weeks and the months across the turn of a year.
        let weeks = counts(&[("2026-W01", 9), ("2025-W52", 2), ("2026-W02", 5)]);
        let groups = grouping(&weeks, 0, 1, GroupOrder::of(&key("@week")));
        assert_eq!(
            values(&groups),
            ["k = 2025-W52", "k = 2026-W01", "k = 2026-W02"]
        );
        let months = counts(&[("2026-01", 9), ("2025-12", 2), ("2025-11", 5)]);
        let groups = grouping(&months, 0, 1, GroupOrder::of(&key("@month")));
        assert_eq!(
            values(&groups),
            ["k = 2025-11", "k = 2025-12", "k = 2026-01"]
        );
        // A year of five digits is after one of four, which the order of
        // the texts would not give.
        let far = counts(&[("10000-01-01", 1), ("9999-12-31", 1)]);
        let groups = grouping(&far, 0, 1, GroupOrder::InTurn(DerivedKey::Day));
        assert_eq!(values(&groups), ["k = 9999-12-31", "k = 10000-01-01"]);
    }

    #[test]
    fn each_value_is_held_by_one_group_only() {
        let all = counts(&[("a", 1), ("b", 3), ("c", 1)]);
        let groups = grouping(&all, 1, 2, GroupOrder::MostUnitsFirst);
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
