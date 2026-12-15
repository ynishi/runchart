//! A slice: the whole, or a part of it.
//!
//! A slice is a filter on the cell, the conditions and the time of the
//! trials, read at an offset from UTC, and on what a lens judged of the
//! units. It holds no rule of its own. Every computation takes the sliced
//! records and runs the same functions as over the whole, so no computation
//! has a variant for a named cell or condition.
//!
//! ```text
//! trials ──(cell, recorded conditions: each trial)──► trials by unit
//!                                                        │
//!   the unit's latest trial ──(derived keys, the group, since/until)──► kept or left out
//!                                                        │
//!   the standing judgement of each lens named ──(judged, reason)──► kept or left out
//!                                                        │
//!   the value of the unit over its trials ──(value NAME>=N)──► kept or left out
//!                                                        │
//!   the unit's trials ──(the metric's own selection: each trial)──► the unit's trials
//! ```
//!
//! A slice can select the units a lens judged in a given way ([`Judged`],
//! [`Slice::with_judged`]): `judged <lens>=good|bad` keeps the units whose
//! standing judgement of the lens has that verdict, `reason <lens>=<reason>`
//! those whose standing judgement is bad with that reason. The standing
//! judgement is the one a rate metric of the lens reads with its default
//! rule (the last stands), found by the same function of
//! [`metric`](super::metric); a unit the lens did not judge is left out.
//! Several conditions must all hold. A condition that no unit of the slice
//! holds is told by [`Slice::unheld`], so a result can say why it holds no
//! unit.
//!
//! A slice can select the units by a value ([`ValueBound`],
//! [`Slice::with_value`]): `value cost>=10` keeps the units whose cost is 10
//! or more. The value of a unit is the one a value metric of that name
//! reads, found by the same function of [`metric`](super::metric): the sum
//! over the unit's trials, a count for a count. A unit that has no such
//! value is neither above nor below a bound and is left out;
//! [`Slice::without_value`] counts those units, so a result can say how many
//! the comparison left out for want of the value.
//!
//! A recorded condition (`--where model=m`) is matched trial by trial, as
//! before. What is read from the time of a unit, and the group of a
//! breakdown, are matched once a unit, at its latest trial among those the
//! cell and the recorded conditions select: a derived key (`@day`, `@week`,
//! `@month`, `@hour`, `@weekday`), a [`Group`] of [`Slice::with_group`], and the bounds
//! [`Slice::within`] (since included, until excluded). The offset of the
//! slice ([`Slice::with_offset`]) is the one every derived key is read at,
//! for the slice and for the selection of the metric alike.
//!
//! The offset is how a time is read, not a filter: it selects nothing by
//! itself. The part of a slice that is of the unit (the group, the
//! judgements, the period and the derived keys) is matched once a unit, at
//! its latest trial ([`SlicedUnit::latest`], decided in one place), while
//! the cell and the recorded conditions are matched trial by trial.
//!
//! Invariants:
//!
//! - a unit is selected whole or not at all by the time, the group and the
//!   judgements: it is in exactly one period and one group, so the parts of
//!   a split add up to the units of the whole;
//! - which trials a slice selects, and which is the latest trial of a unit,
//!   is decided by [`Slice::units`] alone; the conditions a metric reports
//!   for a unit are read at that same trial;
//! - which judgement of a lens stands for a unit is decided by the metric's
//!   rule, never written a second time here; a slice always reads the last
//!   judgement (the default rule);
//! - the units a slice selects by `reason <lens>=<reason>` are the units the
//!   method `by-reason` counts under that reason for a rate metric of the
//!   lens with the default rule (the last judgement stands); for a metric
//!   whose rule is `first`, the two can differ;
//! - a slice's period has its start before its end.

use std::collections::BTreeMap;
use std::fmt;

use super::fact::{
    Cell, ConditionKey, Conditions, Judgement, Lens, Reason, Records, Timestamp, Trial, UnitId,
    Verdict,
};
use super::group::Group;
use super::metric::{ValueOf, Which, standing_judgements, values_by_unit};
use super::period::UtcOffset;

/// The trials of one unit a slice selects, with the unit's latest trial.
#[derive(Debug, Clone, PartialEq)]
pub struct SlicedUnit<'a> {
    /// The unit's latest trial among those the cell and the recorded
    /// conditions of the slice select (the last read of equal moments): the
    /// trial its derived keys, its group and its period are read at, and the
    /// trial its conditions are reported from. The selection of a metric does
    /// not move it, so it may be a trial left out of
    /// [`SlicedUnit::trials`].
    pub latest: &'a Trial,
    /// The unit's trials the slice and the selection select; never empty.
    pub trials: Vec<&'a Trial>,
}

/// The trials of each unit a slice selects.
pub type SlicedUnits<'a> = BTreeMap<&'a UnitId, SlicedUnit<'a>>;

/// The latest of a unit's trials, the last read of equal moments; `None`
/// for none. The one rule for the latest trial of a unit.
pub(super) fn latest_trial<'a>(trials: &[&'a Trial]) -> Option<&'a Trial> {
    trials.iter().copied().max_by_key(|trial| trial.at)
}

/// A period refused: its start is not before its end. Give a `since` before
/// the `until`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodError {
    /// The start given.
    pub since: Timestamp,
    /// The end given.
    pub until: Timestamp,
    /// The offset of the slice, at which the two are written.
    pub offset: UtcOffset,
}

impl fmt::Display for PeriodError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "the period starts at {} and ends at {}: the start must be before the end",
            self.since.at_offset(self.offset),
            self.until.at_offset(self.offset)
        )
    }
}

impl std::error::Error for PeriodError {}

/// What the standing judgement of a lens must say of a unit for a slice to
/// keep it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Judged {
    /// The verdict of the standing judgement of the lens is this one.
    Verdict {
        /// The lens.
        lens: Lens,
        /// The verdict.
        verdict: Verdict,
    },
    /// The standing judgement of the lens is bad, with this reason.
    Reason {
        /// The lens.
        lens: Lens,
        /// The reason.
        reason: Reason,
    },
}

impl Judged {
    /// The lens whose standing judgement is looked at.
    #[must_use]
    pub fn lens(&self) -> &Lens {
        match self {
            Self::Verdict { lens, .. } | Self::Reason { lens, .. } => lens,
        }
    }

    /// Whether a judgement of the lens says what this asks: the verdict, or
    /// a bad verdict with the reason. The lens itself is not looked at here.
    #[must_use]
    pub fn holds(&self, judgement: &Judgement) -> bool {
        match self {
            Self::Verdict { verdict, .. } => judgement.verdict == *verdict,
            Self::Reason { reason, .. } => {
                judgement.verdict == Verdict::Bad && judgement.reason.as_ref() == Some(reason)
            }
        }
    }
}

impl fmt::Display for Judged {
    /// `judged <lens>=good`, `judged <lens>=bad`, or `reason <lens>=<reason>`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Verdict { lens, verdict } => {
                let verdict = match verdict {
                    Verdict::Good => "good",
                    Verdict::Bad => "bad",
                };
                write!(f, "judged {lens}={verdict}")
            }
            Self::Reason { lens, reason } => write!(f, "reason {lens}={reason}"),
        }
    }
}

/// How the value of a unit is set against a bound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    /// At or above the bound, `>=`.
    AtLeast,
    /// At or below the bound, `<=`.
    AtMost,
    /// Above the bound, `>`.
    Above,
    /// Below the bound, `<`.
    Below,
}

impl Relation {
    /// Every relation, those of two characters first: the order a text is
    /// searched in, so `>=` is not read as `>`.
    pub const ALL: [Self; 4] = [Self::AtLeast, Self::AtMost, Self::Above, Self::Below];

    /// The relation as written: `>=`, `<=`, `>` or `<`. The one place the
    /// symbols are written.
    #[must_use]
    pub fn symbol(self) -> &'static str {
        match self {
            Self::AtLeast => ">=",
            Self::AtMost => "<=",
            Self::Above => ">",
            Self::Below => "<",
        }
    }

    fn holds(self, value: f64, bound: f64) -> bool {
        match self {
            Self::AtLeast => value >= bound,
            Self::AtMost => value <= bound,
            Self::Above => value > bound,
            Self::Below => value < bound,
        }
    }
}

/// What the value of a unit must be for a slice to keep it: a value of the
/// unit, a relation and a bound (`cost>=10`). The value of a unit is the one
/// a value metric of that name reads: the sum over the unit's trials, a
/// count for a count. A unit that has no such value is left out.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueBound {
    of: ValueOf,
    relation: Relation,
    bound: f64,
}

// The bound is a finite number (checked by `ValueBound::new`), so equality
// is total.
impl Eq for ValueBound {}

/// A comparison of a value refused. Write it as `NAME>=N`, `NAME>N`,
/// `NAME<=N` or `NAME<N`, with `cost`, `duration`, `@trials` or the name of
/// a value, and a number.
#[derive(Debug, Clone, PartialEq)]
pub enum ValueBoundError {
    /// The text holds none of `>=`, `<=`, `>` and `<`.
    NoRelation,
    /// The name before the relation is not the name of a value.
    Name(String),
    /// The count of the judgements of a lens needs its lens, and a
    /// comparison names none.
    NeedsLens,
    /// The text after the relation is not a number, or not a finite one.
    Bound(String),
}

impl fmt::Display for ValueBoundError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoRelation => f.write_str("no relation: one of >=, <=, > and < is needed"),
            Self::Name(why) => write!(f, "the name of the value: {why}"),
            Self::NeedsLens => f.write_str(
                "\"@judgements\" counts the judgements of one lens, and a comparison names none; compare \"@trials\" or a value",
            ),
            Self::Bound(text) => write!(f, "{text:?} is not a number to compare with"),
        }
    }
}

impl std::error::Error for ValueBoundError {}

impl ValueBound {
    /// The comparison of a value with a bound.
    ///
    /// # Errors
    ///
    /// The bound is not a finite number.
    pub fn new(of: ValueOf, relation: Relation, bound: f64) -> Result<Self, ValueBoundError> {
        if bound.is_finite() {
            Ok(Self {
                of,
                relation,
                bound,
            })
        } else {
            Err(ValueBoundError::Bound(bound.to_string()))
        }
    }

    /// Reads `NAME>=N`, `NAME>N`, `NAME<=N` or `NAME<N`: the text before the
    /// first relation is the name of the value, the text after it the bound.
    ///
    /// # Errors
    ///
    /// The text holds no relation, the name is not the name of a value, or
    /// the bound is not a finite number.
    pub fn read(text: &str) -> Result<Self, ValueBoundError> {
        let at = text.find(['<', '>']).ok_or(ValueBoundError::NoRelation)?;
        let (name, rest) = text.split_at(at);
        let (relation, bound) = Relation::ALL
            .into_iter()
            .find_map(|relation| {
                rest.strip_prefix(relation.symbol())
                    .map(|bound| (relation, bound.trim()))
            })
            .ok_or(ValueBoundError::NoRelation)?;
        let name = name.trim();
        // `cost=>10` would read as a value named `cost=` that no unit has.
        if name.ends_with('=') {
            return Err(ValueBoundError::Name(format!(
                "{name:?} ends with =; write >= or <=, with the = after the sign"
            )));
        }
        let of = match ValueOf::from_name(name, None) {
            Ok(of) => of,
            Err(super::metric::ValueOfError::NeedsLens) => return Err(ValueBoundError::NeedsLens),
            Err(error) => return Err(ValueBoundError::Name(error.to_string())),
        };
        // A number too large to hold reads as infinity: refused with the
        // text as it was written.
        let number = bound
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())
            .ok_or_else(|| ValueBoundError::Bound(bound.to_owned()))?;
        Self::new(of, relation, number)
    }

    /// The value compared.
    #[must_use]
    pub fn of(&self) -> &ValueOf {
        &self.of
    }

    /// Whether a value of a unit is kept.
    #[must_use]
    pub fn holds(&self, value: f64) -> bool {
        self.relation.holds(value, self.bound)
    }
}

impl fmt::Display for ValueBound {
    /// `value <name>>=<bound>`, the bound as the shortest decimal of the
    /// number (`10` for `10.0`, `1000` for `1e3`).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "value {}{}{}",
            self.of.name(),
            self.relation.symbol(),
            self.bound
        )
    }
}

/// A filter on trials. The empty slice selects every trial.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Slice {
    cell: Option<Cell>,
    conditions: Conditions,
    group: Option<(ConditionKey, Group)>,
    judged: Vec<Judged>,
    values: Vec<ValueBound>,
    since: Option<Timestamp>,
    until: Option<Timestamp>,
    offset: UtcOffset,
}

impl Slice {
    /// The slice that selects every trial.
    #[must_use]
    pub fn whole() -> Self {
        Self::default()
    }

    /// This slice, narrowed to one cell.
    #[must_use]
    pub fn with_cell(mut self, cell: Cell) -> Self {
        self.cell = Some(cell);
        self
    }

    /// This slice, narrowed to the trials whose condition `key` is `value`.
    /// A value given before for the same key is replaced. A derived key is
    /// matched at the unit's latest trial.
    #[must_use]
    pub fn with_condition(mut self, key: ConditionKey, value: impl Into<String>) -> Self {
        self.conditions.insert(key, value.into());
        self
    }

    /// This slice, narrowed to the units of one group of a key: the value of
    /// the key at the unit's latest trial is held by the group. A group given
    /// before is replaced.
    #[must_use]
    pub fn with_group(mut self, key: ConditionKey, group: Group) -> Self {
        self.group = Some((key, group));
        self
    }

    /// This slice, narrowed to the units whose standing judgement of a lens
    /// says what `judged` asks. Every condition given must hold; one given
    /// twice is kept once.
    #[must_use]
    pub fn with_judged(mut self, judged: Judged) -> Self {
        if !self.judged.contains(&judged) {
            self.judged.push(judged);
        }
        self
    }

    /// This slice, narrowed to the units whose value is on the asked side of
    /// a bound. Every comparison given must hold; one given twice is kept
    /// once. A unit without the value is left out
    /// ([`Slice::without_value`] counts them).
    #[must_use]
    pub fn with_value(mut self, bound: ValueBound) -> Self {
        if !self.values.contains(&bound) {
            self.values.push(bound);
        }
        self
    }

    /// This slice, narrowed to the units whose latest trial is at or after
    /// `since` and before `until`; either may be left out.
    ///
    /// # Errors
    ///
    /// Both are given and `since` is not before `until`.
    pub fn within(
        mut self,
        since: Option<Timestamp>,
        until: Option<Timestamp>,
    ) -> Result<Self, PeriodError> {
        if let (Some(since), Some(until)) = (since, until)
            && since >= until
        {
            return Err(PeriodError {
                since,
                until,
                offset: self.offset,
            });
        }
        self.since = since;
        self.until = until;
        Ok(self)
    }

    /// The two sides of a moment within this slice: the units whose latest
    /// trial is before it, and those whose latest trial is at it or after,
    /// each narrowed by [`Slice::within`] as `--until` and `--since` of the
    /// same moment narrow it. The one place a before/after reading is split,
    /// so a split at an event and the same split written with dates select
    /// the same units.
    ///
    /// # Errors
    ///
    /// The moment is outside the slice's own period, so one side would be
    /// empty by construction: the period it would have is given back.
    pub fn split_at(&self, at: Timestamp) -> Result<(Self, Self), PeriodError> {
        let until = self.until.map_or(at, |until| until.min(at));
        let since = self.since.map_or(at, |since| since.max(at));
        let before = self.clone().within(self.since, Some(until))?;
        let after = self.clone().within(Some(since), self.until)?;
        Ok((before, after))
    }

    /// This slice, with the offset from UTC its derived keys are read at.
    #[must_use]
    pub fn with_offset(mut self, offset: UtcOffset) -> Self {
        self.offset = offset;
        self
    }

    /// The offset from UTC the derived keys are read at.
    #[must_use]
    pub fn offset(&self) -> UtcOffset {
        self.offset
    }

    /// Whether the slice selects the trial by its cell and its recorded
    /// conditions, the part matched trial by trial; what is matched once a
    /// unit (derived keys, group, period, judgements) is not looked at here.
    fn matches_recorded(&self, trial: &Trial) -> bool {
        self.cell.as_ref().is_none_or(|cell| *cell == trial.cell)
            && self
                .conditions
                .iter()
                .filter(|(key, _)| !key.is_derived())
                .all(|(key, value)| {
                    trial.condition(key, self.offset).as_deref() == Some(value.as_str())
                })
    }

    /// Whether the slice keeps a unit whose latest trial is `latest`, by
    /// its derived keys, its group and its period, read at `offset`.
    fn admits(&self, latest: &Trial, offset: UtcOffset) -> bool {
        self.since.is_none_or(|since| latest.at >= since)
            && self.until.is_none_or(|until| latest.at < until)
            && self
                .conditions
                .iter()
                .filter(|(key, _)| key.is_derived())
                .all(|(key, value)| {
                    latest.condition(key, offset).as_deref() == Some(value.as_str())
                })
            && self
                .group
                .as_ref()
                .is_none_or(|(key, group)| group.holds(latest.condition(key, offset).as_deref()))
    }

    /// The trials of each unit this slice selects, narrowed by the
    /// selection of a metric (the whole for none), with the unit's latest
    /// trial: the trials the cell and the recorded conditions of this slice
    /// select, grouped by unit; a unit kept when its latest one (the last
    /// read of equal moments, [`SlicedUnit::latest`]) passes the derived
    /// keys, the group and the period of this slice and of the selection,
    /// both read at this slice's offset, and when its standing judgement of
    /// each lens named by a [`Judged`] of either says what it asks (read from
    /// the judgements of the records), and when its value is on the asked
    /// side of each [`ValueBound`] (the value a metric of that name reads
    /// over these trials; a unit with none is left out); then the unit's
    /// trials the selection
    /// selects, and a unit with none left out. The one place a slice selects
    /// trials, and the one place the latest trial of a unit is decided.
    #[must_use]
    pub fn units<'a>(&self, records: &'a Records, selection: &Slice) -> SlicedUnits<'a> {
        let mut by_unit: BTreeMap<&'a UnitId, Vec<&'a Trial>> = BTreeMap::new();
        for trial in records.trials() {
            if self.matches_recorded(trial) {
                by_unit.entry(&trial.unit).or_default().push(trial);
            }
        }
        let mut units: SlicedUnits<'a> = by_unit
            .into_iter()
            .filter_map(|(unit, trials)| {
                let latest = latest_trial(&trials)?;
                if self.admits(latest, self.offset) && selection.admits(latest, self.offset) {
                    Some((unit, SlicedUnit { latest, trials }))
                } else {
                    None
                }
            })
            .collect();
        // The standing judgement of a unit is read over every trial of the
        // unit, before the selection narrows its trials, as a rate reads it.
        for judged in self.judged.iter().chain(&selection.judged) {
            let stands = standing_judgements(records, &units, judged.lens(), Which::Last);
            units.retain(|unit, _| {
                stands
                    .get(unit)
                    .is_some_and(|judgement| judged.holds(judgement))
            });
        }
        // The value of a unit is read over the trials this slice selects,
        // before the selection of a metric narrows them, as the judgement is.
        for bound in self.values.iter().chain(&selection.values) {
            let values = values_by_unit(records, &units, bound.of());
            units.retain(|unit, _| values.get(*unit).is_some_and(|value| bound.holds(*value)));
        }
        units.retain(|_, unit| {
            unit.trials
                .retain(|trial| selection.matches_recorded(trial));
            !unit.trials.is_empty()
        });
        units
    }

    /// The judgement conditions of this slice that no unit holds among
    /// those the slice selects without its judgement conditions, in the
    /// order given. When one is listed the slice selects no unit; a result
    /// carries the list to say why.
    #[must_use]
    pub fn unheld(&self, records: &Records) -> Vec<Judged> {
        if self.judged.is_empty() {
            return Vec::new();
        }
        let mut without = self.clone();
        without.judged.clear();
        let units = without.units(records, &Slice::whole());
        self.judged
            .iter()
            .filter(|judged| {
                !standing_judgements(records, &units, judged.lens(), Which::Last)
                    .values()
                    .any(|judgement| judged.holds(judgement))
            })
            .cloned()
            .collect()
    }

    /// For each comparison of a value of this slice, in the order given,
    /// how many units have no such value among those the slice selects
    /// without its comparisons; a comparison every unit has a value for is
    /// left out. Those units are not in the slice, and a result carries the
    /// counts to say so: a unit with no value is neither above nor below a
    /// bound.
    #[must_use]
    pub fn without_value(&self, records: &Records) -> Vec<(ValueBound, u64)> {
        if self.values.is_empty() {
            return Vec::new();
        }
        let mut without = self.clone();
        without.values.clear();
        let units = without.units(records, &Slice::whole());
        self.values
            .iter()
            .filter_map(|bound| {
                let values = values_by_unit(records, &units, bound.of());
                let missing = units
                    .keys()
                    .filter(|unit| !values.contains_key(**unit))
                    .count() as u64;
                (missing > 0).then(|| (bound.clone(), missing))
            })
            .collect()
    }

    /// How many units of this slice have each value of a key at their
    /// latest trial, and how many do not record it: the counts the groups
    /// of a breakdown by the key are ordered by.
    #[must_use]
    pub fn count_by(&self, records: &Records, key: &ConditionKey) -> (BTreeMap<String, u64>, u64) {
        let mut counts: BTreeMap<String, u64> = BTreeMap::new();
        let mut not_recorded = 0_u64;
        for unit in self.units(records, &Slice::whole()).values() {
            match unit.latest.condition(key, self.offset) {
                Some(value) => *counts.entry(value.into_owned()).or_default() += 1,
                None => not_recorded += 1,
            }
        }
        (counts, not_recorded)
    }

    /// How many units this slice holds: the units [`Slice::units`] selects
    /// before any metric narrows them. A slice that holds none selects
    /// nothing (a cell or a condition no trial has, a period with no
    /// trial); one that holds some may still give a metric nothing to
    /// count, when its units carry no judgement or value for it.
    #[must_use]
    pub fn unit_count(&self, records: &Records) -> u64 {
        self.units(records, &Slice::whole()).len() as u64
    }

    /// Whether the slice already fixes a value or a group of the condition
    /// `key`.
    #[must_use]
    pub fn fixes(&self, key: &ConditionKey) -> bool {
        self.conditions.contains_key(key)
            || self.group.as_ref().is_some_and(|(fixed, _)| fixed == key)
    }

    /// Whether this is the whole: no cell, condition, group, judgement,
    /// comparison of a value or period. The offset alone selects nothing.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        self.cell.is_none()
            && self.conditions.is_empty()
            && self.group.is_none()
            && self.judged.is_empty()
            && self.values.is_empty()
            && self.since.is_none()
            && self.until.is_none()
    }
}

impl fmt::Display for Slice {
    /// `whole`, or `cell=…, key=value, <group heading>, judged lens=bad,
    /// reason lens=…, value name>=n, since=…, until=…`; an offset other than UTC is added
    /// as `utc offset=+hh:mm`, and the two moments are written at it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::new();
        if let Some(cell) = &self.cell {
            parts.push(format!("cell={cell}"));
        }
        for (key, value) in &self.conditions {
            parts.push(format!("{key}={value}"));
        }
        if let Some((key, group)) = &self.group {
            parts.push(group.heading(key.as_str()));
        }
        for judged in &self.judged {
            parts.push(judged.to_string());
        }
        for bound in &self.values {
            parts.push(bound.to_string());
        }
        if let Some(since) = self.since {
            parts.push(format!("since={}", since.at_offset(self.offset)));
        }
        if let Some(until) = self.until {
            parts.push(format!("until={}", until.at_offset(self.offset)));
        }
        if parts.is_empty() {
            parts.push("whole".to_owned());
        }
        if self.offset != UtcOffset::UTC {
            parts.push(format!("utc offset={}", self.offset));
        }
        f.write_str(&parts.join(", "))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::fact::tests::trial;

    #[test]
    fn the_whole_selects_every_trial() {
        assert!(Slice::whole().matches_recorded(&trial("t1", "u1", "implement", 1)));
        assert_eq!(Slice::whole().to_string(), "whole");
    }

    #[test]
    fn a_slice_selects_by_cell_and_condition() {
        let key = ConditionKey::new("model").unwrap();
        let mut with_model = trial("t1", "u1", "implement", 1);
        with_model.conditions.insert(key.clone(), "x".to_owned());
        let slice = Slice::whole()
            .with_cell(Cell::new("implement").unwrap())
            .with_condition(key, "x");
        assert!(slice.matches_recorded(&with_model));
        assert!(!slice.matches_recorded(&trial("t2", "u2", "implement", 1)));
        assert!(
            !Slice::whole()
                .with_cell(Cell::new("review").unwrap())
                .matches_recorded(&with_model)
        );
        assert_eq!(slice.to_string(), "cell=implement, model=x");
    }

    /// 2026-11-30T20:00:00Z, and a day later.
    const NOV_30_20H: i64 = 1_796_068_800_000;
    const DAY: i64 = 86_400_000;

    fn records(trials: Vec<Trial>) -> Records {
        Records::new(trials, Vec::new()).unwrap()
    }

    fn unit_ids(units: &SlicedUnits<'_>) -> Vec<String> {
        units.keys().map(|unit| unit.to_string()).collect()
    }

    #[test]
    fn a_unit_is_in_the_period_of_its_latest_trial_only() {
        // u1 ran on 11-30 and again on 12-01 (UTC); u2 on 11-30 only.
        let records = records(vec![
            trial("t1", "u1", "c", NOV_30_20H),
            trial("t2", "u1", "c", NOV_30_20H + DAY),
            trial("t3", "u2", "c", NOV_30_20H),
        ]);
        let month = ConditionKey::new("@month").unwrap();
        let in_month = |value: &str, offset: UtcOffset| {
            let slice = Slice::whole()
                .with_offset(offset)
                .with_condition(month.clone(), value);
            unit_ids(&slice.units(&records, &Slice::whole()))
        };
        assert_eq!(in_month("2026-11", UtcOffset::UTC), ["u2"]);
        assert_eq!(in_month("2026-12", UtcOffset::UTC), ["u1"]);
        // At +09:00, 11-30T20:00Z is already in December: both units are.
        let tokyo = UtcOffset::from_minutes(540).unwrap();
        assert_eq!(in_month("2026-11", tokyo), Vec::<String>::new());
        assert_eq!(in_month("2026-12", tokyo), ["u1", "u2"]);
        // The unit is kept whole: both trials of u1.
        let december = Slice::whole().with_condition(month, "2026-12");
        let units = december.units(&records, &Slice::whole());
        assert_eq!(units.values().next().unwrap().trials.len(), 2);
    }

    #[test]
    fn since_is_included_and_until_is_not() {
        let records = records(vec![
            trial("t1", "u1", "c", 1000),
            trial("t2", "u2", "c", 2000),
            trial("t3", "u3", "c", 3000),
        ]);
        let slice = Slice::whole()
            .within(
                Some(Timestamp::from_millis(2000)),
                Some(Timestamp::from_millis(3000)),
            )
            .unwrap();
        assert_eq!(unit_ids(&slice.units(&records, &Slice::whole())), ["u2"]);
        assert!(!slice.is_whole());
        assert_eq!(
            slice.to_string(),
            "since=1970-01-01T00:00:02Z, until=1970-01-01T00:00:03Z"
        );
        assert!(
            Slice::whole()
                .within(
                    Some(Timestamp::from_millis(3000)),
                    Some(Timestamp::from_millis(3000))
                )
                .is_err()
        );
        // At an offset the two moments are written there, in the text of
        // the slice and in the refusal: a date given at the offset is read
        // back as that date.
        let tokyo = UtcOffset::from_minutes(9 * 60).unwrap();
        let day = 86_400_000;
        let (first, second) = (
            Timestamp::from_millis(day - 9 * 3_600_000),
            Timestamp::from_millis(2 * day - 9 * 3_600_000),
        );
        let at_tokyo = Slice::whole().with_offset(tokyo);
        assert_eq!(
            at_tokyo
                .clone()
                .within(Some(first), Some(second))
                .unwrap()
                .to_string(),
            "since=1970-01-02T00:00:00+09:00, until=1970-01-03T00:00:00+09:00, utc offset=+09:00"
        );
        assert_eq!(
            at_tokyo
                .within(Some(second), Some(first))
                .unwrap_err()
                .to_string(),
            "the period starts at 1970-01-03T00:00:00+09:00 and ends at 1970-01-02T00:00:00+09:00: the start must be before the end"
        );
    }

    #[test]
    fn a_split_at_a_moment_is_until_and_since_of_that_moment() {
        let records = records(vec![
            trial("t1", "u1", "c", 1000),
            trial("t2", "u2", "c", 2000),
            trial("t3", "u3", "c", 3000),
        ]);
        let at = Timestamp::from_millis(2000);
        let (before, after) = Slice::whole().split_at(at).unwrap();
        assert_eq!(unit_ids(&before.units(&records, &Slice::whole())), ["u1"]);
        assert_eq!(
            unit_ids(&after.units(&records, &Slice::whole())),
            ["u2", "u3"]
        );
        // The same as the slices of --until and --since of the moment.
        assert_eq!(before, Slice::whole().within(None, Some(at)).unwrap());
        assert_eq!(after, Slice::whole().within(Some(at), None).unwrap());
        // Within a period, each side keeps the other end of it.
        let period = Slice::whole()
            .within(Some(Timestamp::from_millis(1500)), None)
            .unwrap();
        let (before, after) = period.split_at(at).unwrap();
        assert_eq!(
            unit_ids(&before.units(&records, &Slice::whole())),
            Vec::<String>::new()
        );
        assert_eq!(
            unit_ids(&after.units(&records, &Slice::whole())),
            ["u2", "u3"]
        );
        // A moment before the period leaves no time before it.
        assert!(period.split_at(Timestamp::from_millis(1000)).is_err());
    }

    #[test]
    fn the_groups_of_a_key_add_up_to_the_units() {
        let key = ConditionKey::new("model").unwrap();
        let with = |id: &str, unit: &str, model: Option<&str>, at: i64| {
            let mut one = trial(id, unit, "c", at);
            if let Some(model) = model {
                one.conditions.insert(key.clone(), model.to_owned());
            }
            one
        };
        // u1 changed model: its latest trial says b.
        let records = records(vec![
            with("t1", "u1", Some("a"), 1),
            with("t2", "u1", Some("b"), 2),
            with("t3", "u2", Some("a"), 3),
            with("t4", "u3", None, 4),
        ]);
        let (counts, not_recorded) = Slice::whole().count_by(&records, &key);
        assert_eq!(
            counts,
            BTreeMap::from([("a".to_owned(), 1), ("b".to_owned(), 1)])
        );
        assert_eq!(not_recorded, 1);
        let total: usize = [
            Group::Value("a".to_owned()),
            Group::Value("b".to_owned()),
            Group::NotRecorded,
        ]
        .into_iter()
        .map(|group| {
            let slice = Slice::whole().with_group(key.clone(), group);
            assert!(slice.fixes(&key));
            slice.units(&records, &Slice::whole()).len()
        })
        .sum();
        assert_eq!(total, 3);
    }

    fn lens(name: &str) -> Lens {
        Lens::new(name).unwrap()
    }

    fn reason(lens_name: &str, text: &str) -> Judged {
        Judged::Reason {
            lens: lens(lens_name),
            reason: Reason::new(text).unwrap(),
        }
    }

    fn judged(lens_name: &str, good: bool) -> Judged {
        Judged::Verdict {
            lens: lens(lens_name),
            verdict: if good { Verdict::Good } else { Verdict::Bad },
        }
    }

    /// Six units, one trial each:
    /// - u1: review bad (spec), tests good;
    /// - u2: review bad (spec), later good: good stands;
    /// - u3: review bad (env);
    /// - u4: review bad (spec), tests bad;
    /// - u5: no judgement;
    /// - u6: review bad (spec), a judgement of its trial.
    fn judged_records() -> Records {
        use crate::domain::fact::tests::judgement;
        use crate::domain::fact::{Subject, TrialId};
        let with_reason = |mut one: Judgement, text: &str| {
            one.reason = Some(Reason::new(text).unwrap());
            one
        };
        let mut of_trial = with_reason(judgement("review", "u6", false, 16), "spec");
        of_trial.subject = Subject::Trial(TrialId::new("t6").unwrap());
        Records::new(
            (1..=6)
                .map(|n| trial(&format!("t{n}"), &format!("u{n}"), "c", n))
                .collect(),
            vec![
                with_reason(judgement("review", "u1", false, 10), "spec"),
                judgement("tests", "u1", true, 11),
                with_reason(judgement("review", "u2", false, 5), "spec"),
                judgement("review", "u2", true, 12),
                with_reason(judgement("review", "u3", false, 13), "env"),
                with_reason(judgement("review", "u4", false, 14), "spec"),
                judgement("tests", "u4", false, 15),
                of_trial,
            ],
        )
        .unwrap()
    }

    #[test]
    fn a_slice_selects_by_the_standing_judgement_and_every_condition_holds() {
        let records = judged_records();
        let select = |slice: Slice| unit_ids(&slice.units(&records, &Slice::whole()));
        let spec = Slice::whole().with_judged(reason("review", "spec"));
        assert_eq!(select(spec.clone()), ["u1", "u4", "u6"]);
        assert_eq!(
            select(Slice::whole().with_judged(judged("review", false))),
            ["u1", "u3", "u4", "u6"]
        );
        assert_eq!(
            select(Slice::whole().with_judged(judged("review", true))),
            ["u2"]
        );
        assert_eq!(
            select(spec.clone().with_judged(judged("tests", true))),
            ["u1"]
        );
        let both = spec.with_judged(judged("tests", false));
        assert_eq!(select(both.clone()), ["u4"]);
        assert!(both.unheld(&records).is_empty());
        assert!(!both.is_whole());
        assert_eq!(both.to_string(), "reason review=spec, judged tests=bad");
        // The same condition twice is kept once.
        let twice = both.clone().with_judged(judged("tests", false));
        assert_eq!(twice, both);
    }

    #[test]
    fn a_lens_or_a_reason_no_judgement_holds_selects_nothing_and_is_told() {
        let records = judged_records();
        let none_of_reason = Slice::whole().with_judged(reason("review", "typo"));
        assert!(none_of_reason.units(&records, &Slice::whole()).is_empty());
        assert_eq!(none_of_reason.unheld(&records), [reason("review", "typo")]);
        let none_of_lens = Slice::whole()
            .with_judged(judged("review", false))
            .with_judged(judged("merge", true));
        assert!(none_of_lens.units(&records, &Slice::whole()).is_empty());
        assert_eq!(none_of_lens.unheld(&records), [judged("merge", true)]);
        // Held in the records, but by no unit of the slice: the cell has none.
        let elsewhere = Slice::whole()
            .with_cell(Cell::new("other").unwrap())
            .with_judged(judged("review", false));
        assert_eq!(elsewhere.unheld(&records), [judged("review", false)]);
        assert!(Slice::whole().unheld(&records).is_empty());
    }

    #[test]
    fn the_units_of_a_reason_are_the_units_by_reason_counts_under_it() {
        use crate::domain::analysis::{Analysis, FactorInput, Quantity, build};
        use crate::domain::estimate::Baseline;
        use crate::domain::metric::tests::rate_metric;
        let records = judged_records();
        let metric = rate_metric("pass");
        let (units, _) = metric.factor_units(&records, &Slice::whole()).unwrap();
        let Analysis::Factors(by_reason) = build("by-reason", BTreeMap::new()).unwrap() else {
            panic!("a factor analysis");
        };
        let finding = by_reason.analyse(&FactorInput {
            units: &units,
            baseline: Baseline::default(),
        });
        let counted = finding
            .parts()
            .iter()
            .find(|part| part.heading == "spec")
            .and_then(|part| part.figures.iter().find(|f| f.label == "units"))
            .map(|figure| figure.quantity.clone());
        assert_eq!(counted, Some(Quantity::Count(3)));
        let under_spec: Vec<String> = units
            .iter()
            .filter(|unit| unit.reason.as_ref().map(Reason::as_str) == Some("spec"))
            .map(|unit| unit.unit.to_string())
            .collect();
        let slice = Slice::whole().with_judged(reason("review", "spec"));
        assert_eq!(
            unit_ids(&slice.units(&records, &Slice::whole())),
            under_spec
        );
        // Over the slice, the metric counts those units, every one bad.
        let (sliced, counts) = metric.factor_units(&records, &slice).unwrap();
        assert_eq!(counts.counted, 3);
        assert!(sliced.iter().all(|unit| unit.verdict == Verdict::Bad));
    }

    /// u1: two trials of cost 1 each (a cost of 2). u2: one trial of cost 1.
    /// u3: one trial whose cost is absent. u4: one trial of cost 5, with the
    /// value `lines` of 12.
    fn costed_records() -> Records {
        use crate::domain::fact::{AbsentReason, Amount, Measure, ValueName};
        let mut absent = trial("t4", "u3", "c", 4);
        absent.cost = Measure::Absent(AbsentReason::new("not reported").unwrap());
        let mut dear = trial("t5", "u4", "c", 5);
        dear.cost = Measure::Present(Amount::new(5.0).unwrap());
        dear.values.insert(
            ValueName::new("lines").unwrap(),
            Measure::Present(Amount::new(12.0).unwrap()),
        );
        records(vec![
            trial("t1", "u1", "c", 1),
            trial("t2", "u1", "c", 2),
            trial("t3", "u2", "c", 3),
            absent,
            dear,
        ])
    }

    fn bound(text: &str) -> ValueBound {
        ValueBound::read(text).unwrap()
    }

    fn kept(records: &Records, bounds: &[&str]) -> Vec<String> {
        let slice = bounds
            .iter()
            .fold(Slice::whole(), |slice, text| slice.with_value(bound(text)));
        unit_ids(&slice.units(records, &Slice::whole()))
    }

    #[test]
    fn a_slice_selects_the_units_whose_value_is_on_the_asked_side_of_a_bound() {
        let records = costed_records();
        // The value of a unit is the sum over its trials: u1 costs 2.
        assert_eq!(kept(&records, &["cost>=2"]), ["u1", "u4"]);
        assert_eq!(kept(&records, &["cost>2"]), ["u4"]);
        assert_eq!(kept(&records, &["cost<=2"]), ["u1", "u2"]);
        assert_eq!(kept(&records, &["cost<2"]), ["u2"]);
        // Every comparison must hold; one given twice is kept once.
        assert_eq!(kept(&records, &["cost>=2", "cost<5"]), ["u1"]);
        let twice = Slice::whole()
            .with_value(bound("cost>=2"))
            .with_value(bound("cost>=2"));
        assert_eq!(twice.to_string(), "value cost>=2");
        // A count is a number for every unit.
        assert_eq!(kept(&records, &["@trials>=2"]), ["u1"]);
        // A named value only u4 carries.
        assert_eq!(kept(&records, &["lines>=10"]), ["u4"]);
        assert!(kept(&records, &["lines<10"]).is_empty());
        // A slice with a comparison is not the whole, and says so.
        let slice = Slice::whole().with_value(bound("duration < 0.5"));
        assert!(!slice.is_whole());
        assert_eq!(slice.to_string(), "value duration<0.5");
    }

    #[test]
    fn the_units_with_no_value_to_compare_are_left_out_and_counted() {
        let records = costed_records();
        // u3 has no cost: it is neither above nor below a bound.
        for text in ["cost>=0", "cost<100"] {
            assert_eq!(kept(&records, &[text]), ["u1", "u2", "u4"], "{text}");
            let slice = Slice::whole().with_value(bound(text));
            assert_eq!(slice.without_value(&records), [(bound(text), 1)]);
        }
        // Three units carry no `lines`; every unit has a count of trials.
        let slice = Slice::whole()
            .with_value(bound("lines>=1"))
            .with_value(bound("@trials>=1"));
        assert_eq!(slice.without_value(&records), [(bound("lines>=1"), 3)]);
        // The count is over the units of the rest of the slice.
        let cell = Slice::whole()
            .with_cell(Cell::new("other").unwrap())
            .with_value(bound("cost>=0"));
        assert!(cell.without_value(&records).is_empty());
        assert!(Slice::whole().without_value(&records).is_empty());
    }

    #[test]
    fn a_comparison_of_a_value_is_read_from_its_text_or_refused_with_why() {
        let read = ValueBound::read;
        assert_eq!(read("cost>=10").unwrap().to_string(), "value cost>=10");
        assert_eq!(read("cost >= 10").unwrap(), read("cost>=10").unwrap());
        assert_eq!(read("lines<0.5").unwrap().to_string(), "value lines<0.5");
        assert_eq!(read("@trials>1").unwrap().to_string(), "value @trials>1");
        assert!(read("cost>=10").unwrap().holds(10.0));
        assert!(!read("cost>10").unwrap().holds(10.0));
        assert!(read("cost<=10").unwrap().holds(10.0));
        assert!(!read("cost<10").unwrap().holds(10.0));
        assert_eq!(read("cost=10"), Err(ValueBoundError::NoRelation));
        assert_eq!(read("cost"), Err(ValueBoundError::NoRelation));
        assert_eq!(
            read("cost>=many"),
            Err(ValueBoundError::Bound("many".to_owned()))
        );
        assert_eq!(read("cost>="), Err(ValueBoundError::Bound(String::new())));
        // A number that is not finite is no bound, and is named as written.
        assert!(matches!(read("cost<inf"), Err(ValueBoundError::Bound(_))));
        assert!(matches!(read("cost<NaN"), Err(ValueBoundError::Bound(_))));
        assert_eq!(
            read("cost<1e400"),
            Err(ValueBoundError::Bound("1e400".to_owned()))
        );
        // The = of >= and <= comes after the sign.
        assert!(matches!(read("cost=>10"), Err(ValueBoundError::Name(_))));
        assert!(matches!(read("cost=<10"), Err(ValueBoundError::Name(_))));
        // The bound prints as the shortest decimal of the number.
        assert_eq!(read("cost>=10.0").unwrap().to_string(), "value cost>=10");
        assert_eq!(read("cost>=1e3").unwrap().to_string(), "value cost>=1000");
        assert!(matches!(read(">=3"), Err(ValueBoundError::Name(_))));
        assert_eq!(read("@judgements>=1"), Err(ValueBoundError::NeedsLens));
    }
}
