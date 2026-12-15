//! Periods from the time of a trial: the day, the ISO week and the month of a
//! moment, and the hour of the day and the day of the week it falls on, read
//! at an offset from UTC.
//!
//! A condition key that starts with [`DERIVED_MARK`] is derived from the time
//! of a trial instead of being recorded with it:
//!
//! ```text
//! key        value          example (2026-12-13T01:30:00Z at +09:00)
//! @day       YYYY-MM-DD     2026-12-13
//! @week      YYYY-Www       2026-W50   (ISO 8601: weeks start on Monday, and
//!                                       week 1 holds the year's first Thursday)
//! @month     YYYY-MM        2026-12
//! @hour      HH             10         (00 to 23)
//! @weekday   the day        Sunday     (Monday to Sunday)
//! ```
//!
//! The first three are periods: each moment lies in one, and they follow
//! each other in time ([`DerivedKey::is_period`]). The last two recur: the
//! same hour comes every day, the same weekday every week. A chart over
//! periods takes a period; a breakdown takes any of the five, and shows the
//! values of each in the order of time ([`DerivedKey::turn`]), not by their
//! count: the periods from the earliest, the hours from `00`, the weekdays
//! from Monday.
//!
//! ```text
//! Timestamp ──(+ offset in minutes)──► local day count ──► day / ISO week / month / weekday
//!                                 └──► minutes into the local day ──► hour
//! ```
//!
//! Invariants:
//!
//! - the value of a derived key is decided by [`DerivedKey::value`] and
//!   nowhere else; it takes the moment and the offset as values, and reads
//!   no clock and no time zone database;
//! - a moment is in exactly one day, one week and one month, and has one
//!   hour and one weekday, at a given offset;
//! - a key starting with [`DERIVED_MARK`] never names a recorded condition:
//!   the records reader refuses such a key, so a derived key cannot collide
//!   with one of the records;
//! - the calendar (days to dates and back) is written here once; the text
//!   form of a moment in `infra` calls it.
//!
//! A [`TimeRange`] is the span of a set of moments, from the first to the
//! last: the window a chart's baseline covers, the window each side of a
//! before/after reading covers, and the time each group of an experiment
//! covers (two groups whose ranges do not overlap came one after the other).

use std::fmt;

use super::fact::{ConditionKey, Timestamp};

/// The first character of a key derived from the time of a trial.
pub const DERIVED_MARK: char = '@';

const MILLIS_A_DAY: i64 = 86_400_000;
const MILLIS_AN_HOUR: i64 = 3_600_000;
const MILLIS_A_MINUTE: i64 = 60_000;
/// The days of the week as `@weekday` writes them, Monday first (ISO 8601).
const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
/// The largest offset either way: 23:59.
const MOST_MINUTES: i32 = 23 * 60 + 59;

/// An offset from UTC, in whole minutes east of it. The periods of a moment
/// are read at this offset; the default is UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct UtcOffset(i32);

/// An offset refused: more than 23:59 either way. Give a smaller one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffsetError {
    /// The minutes given.
    pub minutes: i32,
}

impl fmt::Display for OffsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "an offset from UTC is at most 23:59 either way, not {} minutes",
            self.minutes
        )
    }
}

impl std::error::Error for OffsetError {}

impl UtcOffset {
    /// UTC itself.
    pub const UTC: Self = Self(0);

    /// The offset of a number of minutes east of UTC (negative: west).
    ///
    /// # Errors
    ///
    /// The offset is more than 23:59 either way.
    pub fn from_minutes(minutes: i32) -> Result<Self, OffsetError> {
        if minutes.unsigned_abs() <= MOST_MINUTES.unsigned_abs() {
            Ok(Self(minutes))
        } else {
            Err(OffsetError { minutes })
        }
    }

    /// The minutes east of UTC.
    #[must_use]
    pub fn minutes(self) -> i32 {
        self.0
    }

    /// The day count from 1970-01-01 of the local date of a moment.
    fn local_day(self, at: Timestamp) -> i64 {
        (at.millis() + i64::from(self.0) * MILLIS_A_MINUTE).div_euclid(MILLIS_A_DAY)
    }

    /// The hour (0 to 23) of the local time of a moment.
    fn local_hour(self, at: Timestamp) -> i64 {
        (at.millis() + i64::from(self.0) * MILLIS_A_MINUTE).rem_euclid(MILLIS_A_DAY)
            / MILLIS_AN_HOUR
    }

    /// The moment the local day `days` (counted from 1970-01-01) starts at
    /// this offset.
    #[must_use]
    pub fn start_of_day(self, days: i64) -> Timestamp {
        Timestamp::from_millis(days * MILLIS_A_DAY - i64::from(self.0) * MILLIS_A_MINUTE)
    }
}

impl fmt::Display for UtcOffset {
    /// `+hh:mm` or `-hh:mm`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { '-' } else { '+' };
        let minutes = self.0.unsigned_abs();
        write!(f, "{sign}{:02}:{:02}", minutes / 60, minutes % 60)
    }
}

/// A key derived from the time of a trial.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DerivedKey {
    /// `@day`: `YYYY-MM-DD`.
    Day,
    /// `@week`: the ISO week, `YYYY-Www`.
    Week,
    /// `@month`: `YYYY-MM`.
    Month,
    /// `@hour`: the hour of the day, `00` to `23`.
    Hour,
    /// `@weekday`: the day of the week, `Monday` to `Sunday`.
    Weekday,
}

/// A key starts with [`DERIVED_MARK`] and is none of the derived keys. Use
/// one of [`DerivedKey::ALL`], or a key without the mark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownDerivedKey {
    /// The key given.
    pub key: String,
}

impl fmt::Display for UnknownDerivedKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} starts with {DERIVED_MARK}, which marks a key derived from the time of a trial; the derived keys are {}",
            self.key,
            DerivedKey::listed(&DerivedKey::ALL, "and")
        )
    }
}

impl std::error::Error for UnknownDerivedKey {}

impl DerivedKey {
    /// Every derived key: the periods in the order of their length, then
    /// the two that recur.
    pub const ALL: [Self; 5] = [
        Self::Day,
        Self::Week,
        Self::Month,
        Self::Hour,
        Self::Weekday,
    ];

    /// The derived keys that are periods, in the order of their length.
    pub const PERIODS: [Self; 3] = [Self::Day, Self::Week, Self::Month];

    /// The key as written: `@day`, `@week`, `@month`, `@hour` or
    /// `@weekday`. The one place the names are written.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "@day",
            Self::Week => "@week",
            Self::Month => "@month",
            Self::Hour => "@hour",
            Self::Weekday => "@weekday",
        }
    }

    /// The names of some derived keys as a message lists them: `@day,
    /// @week and @month` with `last` as the word before the last one.
    #[must_use]
    pub fn listed(keys: &[Self], last: &str) -> String {
        let names: Vec<&str> = keys.iter().map(|key| key.name()).collect();
        match names.split_last() {
            Some((end, rest)) if !rest.is_empty() => {
                format!("{} {last} {end}", rest.join(", "))
            }
            Some((end, _)) => (*end).to_owned(),
            None => String::new(),
        }
    }

    /// Whether the key is a period: each moment lies in one, and they follow
    /// each other in time (`@day`, `@week`, `@month`). The hour of the day
    /// and the day of the week recur, and are not.
    #[must_use]
    pub fn is_period(self) -> bool {
        match self {
            Self::Day | Self::Week | Self::Month => true,
            Self::Hour | Self::Weekday => false,
        }
    }

    /// The period of a name as [`DerivedKey::name`] writes it; `None` for
    /// any other name, a derived key that is not a period included.
    #[must_use]
    pub fn period_from_name(name: &str) -> Option<Self> {
        Self::from_name(name).filter(|key| key.is_period())
    }

    /// The place of a value of the key among its values, in the order of
    /// time: an earlier period before a later one, the hour from `00`, the
    /// day of the week from `Monday`. Two values of one key compare by it;
    /// the number itself means nothing more. `None` for a text that is no
    /// value of the key as [`DerivedKey::value`] writes it.
    #[must_use]
    pub fn turn(self, value: &str) -> Option<i64> {
        match self {
            Self::Day => {
                let (rest, day) = value.rsplit_once('-')?;
                let (year, month) = rest.rsplit_once('-')?;
                let (year, month, day) = (year_of(year)?, digits(month, 2)?, digits(day, 2)?);
                ((1..=12).contains(&month) && (1..=days_in(year, month)).contains(&day))
                    .then(|| days_from_civil(year, month, day))
            }
            Self::Week => {
                let (year, week) = value.rsplit_once("-W")?;
                let (year, week) = (year_of(year)?, digits(week, 2)?);
                // No year has more than 53 weeks, so a later week of any
                // year has the larger number.
                (1..=53)
                    .contains(&week)
                    .then(|| year.saturating_mul(100).saturating_add(week))
            }
            Self::Month => {
                let (year, month) = value.rsplit_once('-')?;
                let (year, month) = (year_of(year)?, digits(month, 2)?);
                (1..=12)
                    .contains(&month)
                    .then(|| year.saturating_mul(12).saturating_add(month))
            }
            // Two digits, as `value` writes the hour: `9` and `+9` are no
            // value of the key.
            Self::Hour => digits(value, 2).filter(|hour| *hour < 24),
            Self::Weekday => WEEKDAYS
                .iter()
                .position(|day| *day == value)
                .and_then(|place| i64::try_from(place).ok()),
        }
    }

    /// The derived key a condition key names; `None` for a key that is not
    /// derived, or that starts with the mark and is none of them.
    #[must_use]
    pub fn of(key: &ConditionKey) -> Option<Self> {
        Self::from_name(key.as_str())
    }

    /// The derived key of a name as [`DerivedKey::name`] writes it; `None`
    /// for any other. The one place a derived key is read from its name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|derived| derived.name() == name)
    }

    /// Checks that a key with the mark is one of the derived keys; a key
    /// without the mark passes.
    ///
    /// # Errors
    ///
    /// The key starts with the mark and is none of the derived keys.
    pub fn check(key: &ConditionKey) -> Result<(), UnknownDerivedKey> {
        if key.is_derived() && Self::of(key).is_none() {
            Err(UnknownDerivedKey {
                key: key.as_str().to_owned(),
            })
        } else {
            Ok(())
        }
    }

    /// The value of the key for the moment, read at the offset: the period
    /// that holds it, or its hour or its weekday. The one place a derived
    /// key is given its value.
    #[must_use]
    pub fn value(self, at: Timestamp, offset: UtcOffset) -> String {
        let day = offset.local_day(at);
        match self {
            Self::Hour => format!("{:02}", offset.local_hour(at)),
            Self::Weekday => {
                let place = usize::try_from(weekday(day) - 1).unwrap_or(0);
                WEEKDAYS.get(place).copied().unwrap_or_default().to_owned()
            }
            Self::Day => {
                let (year, month, day) = civil_from_days(day);
                format!("{year:04}-{month:02}-{day:02}")
            }
            Self::Week => {
                let (year, week) = iso_week(day);
                format!("{year:04}-W{week:02}")
            }
            Self::Month => {
                let (year, month, _) = civil_from_days(day);
                format!("{year:04}-{month:02}")
            }
        }
    }
}

/// The span of a set of moments: the first and the last, the first never
/// after the last. Made only by [`TimeRange::of`], from at least one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeRange {
    first: Timestamp,
    last: Timestamp,
}

impl TimeRange {
    /// The range of the moments given; `None` for none.
    #[must_use]
    pub fn of(moments: impl IntoIterator<Item = Timestamp>) -> Option<Self> {
        let mut range: Option<Self> = None;
        for at in moments {
            range = Some(match range {
                None => Self {
                    first: at,
                    last: at,
                },
                Some(range) => Self {
                    first: range.first.min(at),
                    last: range.last.max(at),
                },
            });
        }
        range
    }

    /// The first moment.
    #[must_use]
    pub fn first(self) -> Timestamp {
        self.first
    }

    /// The last moment.
    #[must_use]
    pub fn last(self) -> Timestamp {
        self.last
    }

    /// Whether the two ranges share at least one moment, their ends
    /// included.
    #[must_use]
    pub fn overlaps(self, other: Self) -> bool {
        self.first <= other.last && other.first <= self.last
    }
}

/// The number a text of exactly `count` digits writes; `None` for any other
/// text (a sign, a space, fewer or more digits).
fn digits(text: &str, count: usize) -> Option<i64> {
    (text.len() == count && text.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

/// The year a text writes as [`DerivedKey::value`] does: four characters
/// or more, digits with `-` before them for a year before 0 (`2026`,
/// `-001`). No more than nine digits: a moment holds no later year, and the
/// calendar functions are not asked for one.
fn year_of(text: &str) -> Option<i64> {
    let (sign, number) = match text.strip_prefix('-') {
        Some(number) => (-1, number),
        None => (1, text),
    };
    (text.len() >= 4 && number.len() <= 9 && number.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| number.parse::<i64>().ok())
        .flatten()
        .map(|year| sign * year)
}

/// The day of the week of a day count, Monday 1 to Sunday 7 (ISO 8601).
fn weekday(day: i64) -> i64 {
    // 1970-01-01 was a Thursday: day 0 has weekday 4.
    (day + 3).rem_euclid(7) + 1
}

/// The ISO year and week of a day count: the week of the Thursday of the
/// day's week (Monday to Sunday) is the week of the year that Thursday is in.
fn iso_week(day: i64) -> (i64, i64) {
    let thursday = day - weekday(day) + 4;
    let (year, _, _) = civil_from_days(thursday);
    let first = days_from_civil(year, 1, 1);
    (year, (thursday - first) / 7 + 1)
}

/// Whether a year of the proleptic Gregorian calendar is a leap year.
#[must_use]
pub fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The days of a month (1 to 12) of a year.
#[must_use]
pub fn days_in(year: i64, month: i64) -> i64 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Days from 1970-01-01 to a date of the proleptic Gregorian calendar.
#[must_use]
pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // Years run from March, so the leap day is the last day of a year.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date `(year, month, day)` of a count of days from 1970-01-01: the
/// inverse of [`days_from_civil`].
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// The moment of a UTC date and time, for tests.
    fn at(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> Timestamp {
        Timestamp::from_millis(
            days_from_civil(year, month, day) * MILLIS_A_DAY
                + hour * 3_600_000
                + minute * MILLIS_A_MINUTE,
        )
    }

    fn key(text: &str) -> ConditionKey {
        ConditionKey::new(text).unwrap()
    }

    #[test]
    fn the_day_and_the_month_follow_the_offset() {
        // 2026-11-30T20:00Z is 2026-12-01T05:00 at +09:00.
        let moment = at(2026, 11, 30, 20, 0);
        let tokyo = UtcOffset::from_minutes(9 * 60).unwrap();
        assert_eq!(DerivedKey::Day.value(moment, UtcOffset::UTC), "2026-11-30");
        assert_eq!(DerivedKey::Day.value(moment, tokyo), "2026-12-01");
        assert_eq!(DerivedKey::Month.value(moment, UtcOffset::UTC), "2026-11");
        assert_eq!(DerivedKey::Month.value(moment, tokyo), "2026-12");
        // 2026-12-01T03:00Z is still 2026-11-30 at -05:00.
        let west = UtcOffset::from_minutes(-5 * 60).unwrap();
        assert_eq!(
            DerivedKey::Day.value(at(2026, 12, 1, 3, 0), west),
            "2026-11-30"
        );
    }

    #[test]
    fn the_iso_week_crosses_the_year_as_the_standard_says() {
        let utc = UtcOffset::UTC;
        // 2026-01-01 is a Thursday: week 1 of 2026.
        assert_eq!(
            DerivedKey::Week.value(at(2026, 1, 1, 12, 0), utc),
            "2026-W01"
        );
        // 2027-01-01 is a Friday: still the last week (53) of 2026.
        assert_eq!(
            DerivedKey::Week.value(at(2027, 1, 1, 12, 0), utc),
            "2026-W53"
        );
        // 2024-12-30 is a Monday whose Thursday is in 2025: week 1 of 2025.
        assert_eq!(
            DerivedKey::Week.value(at(2024, 12, 30, 0, 0), utc),
            "2025-W01"
        );
        // 2026-12-13 is a Sunday: the end of week 50.
        assert_eq!(
            DerivedKey::Week.value(at(2026, 12, 13, 23, 59), utc),
            "2026-W50"
        );
        assert_eq!(
            DerivedKey::Week.value(at(2026, 12, 14, 0, 0), utc),
            "2026-W51"
        );
    }

    #[test]
    fn a_moment_before_1970_is_read_at_a_negative_offset() {
        let west = UtcOffset::from_minutes(-5 * 60).unwrap();
        // 1969-12-30T02:00Z is -165_600_000 ms (day -2, plus 2 hours); at
        // -05:00 it is 1969-12-29T21:00, a Monday whose Thursday is
        // 1970-01-01: week 1 of 1970, in the month 1969-12.
        let monday = Timestamp::from_millis(-165_600_000);
        assert_eq!(monday, at(1969, 12, 30, 2, 0));
        assert_eq!(DerivedKey::Day.value(monday, west), "1969-12-29");
        assert_eq!(DerivedKey::Week.value(monday, west), "1970-W01");
        assert_eq!(DerivedKey::Month.value(monday, west), "1969-12");
        assert_eq!(DerivedKey::Day.value(monday, UtcOffset::UTC), "1969-12-30");
        // 1969-12-29T03:00Z is -248_400_000 ms (day -3, plus 3 hours): a
        // Monday in UTC, week 1 of 1970; at -05:00 it is 1969-12-28T22:00, a
        // Sunday, the end of week 52 of 1969.
        let sunday = Timestamp::from_millis(-248_400_000);
        assert_eq!(sunday, at(1969, 12, 29, 3, 0));
        assert_eq!(DerivedKey::Week.value(sunday, UtcOffset::UTC), "1970-W01");
        assert_eq!(DerivedKey::Week.value(sunday, west), "1969-W52");
        assert_eq!(DerivedKey::Day.value(sunday, west), "1969-12-28");
        assert_eq!(DerivedKey::Month.value(sunday, west), "1969-12");
    }

    #[test]
    fn every_minute_of_two_days_is_in_one_day_only() {
        let tokyo = UtcOffset::from_minutes(9 * 60).unwrap();
        let start = at(2026, 12, 1, 0, 0).millis();
        let days: Vec<String> = (0..2 * 24 * 60)
            .map(|minute| {
                let moment = Timestamp::from_millis(start + minute * MILLIS_A_MINUTE);
                DerivedKey::Day.value(moment, tokyo)
            })
            .collect();
        // Midnight at +09:00 is 15:00 UTC: 15 hours of 12-01, a day of 12-02,
        // 9 hours of 12-03.
        assert_eq!(
            days.iter().filter(|day| *day == "2026-12-01").count(),
            15 * 60
        );
        assert_eq!(
            days.iter().filter(|day| *day == "2026-12-02").count(),
            24 * 60
        );
        assert_eq!(
            days.iter().filter(|day| *day == "2026-12-03").count(),
            9 * 60
        );
    }

    #[test]
    fn an_offset_is_at_most_23_59_and_prints_as_hours_and_minutes() {
        assert!(UtcOffset::from_minutes(1440).is_err());
        assert!(UtcOffset::from_minutes(-1440).is_err());
        assert_eq!(UtcOffset::from_minutes(570).unwrap().to_string(), "+09:30");
        assert_eq!(UtcOffset::from_minutes(-300).unwrap().to_string(), "-05:00");
        assert_eq!(UtcOffset::UTC.to_string(), "+00:00");
        let tokyo = UtcOffset::from_minutes(540).unwrap();
        assert_eq!(
            tokyo.start_of_day(days_from_civil(2026, 12, 1)),
            at(2026, 11, 30, 15, 0)
        );
    }

    #[test]
    fn a_key_with_the_mark_is_a_derived_key_or_refused() {
        assert_eq!(DerivedKey::of(&key("@month")), Some(DerivedKey::Month));
        assert_eq!(DerivedKey::of(&key("month")), None);
        assert!(DerivedKey::check(&key("@week")).is_ok());
        assert!(DerivedKey::check(&key("model")).is_ok());
        assert!(DerivedKey::check(&key("@year")).is_err());
        assert_eq!(DerivedKey::of(&key("@hour")), Some(DerivedKey::Hour));
        assert_eq!(DerivedKey::of(&key("@weekday")), Some(DerivedKey::Weekday));
        let error = DerivedKey::check(&key("@year")).unwrap_err().to_string();
        assert!(
            error.ends_with("the derived keys are @day, @week, @month, @hour and @weekday"),
            "{error}"
        );
        assert_eq!(
            DerivedKey::listed(&DerivedKey::PERIODS, "or"),
            "@day, @week or @month"
        );
        assert_eq!(DerivedKey::listed(&[DerivedKey::Day], "or"), "@day");
    }

    #[test]
    fn the_hour_and_the_weekday_follow_the_offset_and_are_not_periods() {
        let tokyo = UtcOffset::from_minutes(9 * 60).unwrap();
        let west = UtcOffset::from_minutes(-5 * 60).unwrap();
        // 2026-12-13 is a Sunday. 2026-12-13T16:30Z is 01:30 on Monday the
        // 14th at +09:00, and 11:30 on Sunday at -05:00.
        let moment = at(2026, 12, 13, 16, 30);
        assert_eq!(DerivedKey::Hour.value(moment, UtcOffset::UTC), "16");
        assert_eq!(DerivedKey::Hour.value(moment, tokyo), "01");
        assert_eq!(DerivedKey::Hour.value(moment, west), "11");
        assert_eq!(DerivedKey::Weekday.value(moment, UtcOffset::UTC), "Sunday");
        assert_eq!(DerivedKey::Weekday.value(moment, tokyo), "Monday");
        assert_eq!(DerivedKey::Weekday.value(moment, west), "Sunday");
        // An offset of half an hour moves the hour at the half hour.
        let half = UtcOffset::from_minutes(5 * 60 + 30).unwrap();
        assert_eq!(DerivedKey::Hour.value(at(2026, 12, 13, 18, 29), half), "23");
        assert_eq!(DerivedKey::Hour.value(at(2026, 12, 13, 18, 30), half), "00");
        // 1970-01-01 was a Thursday; the day before it, a Wednesday at 23h.
        assert_eq!(
            DerivedKey::Weekday.value(Timestamp::from_millis(0), UtcOffset::UTC),
            "Thursday"
        );
        let before = Timestamp::from_millis(-1);
        assert_eq!(
            DerivedKey::Weekday.value(before, UtcOffset::UTC),
            "Wednesday"
        );
        assert_eq!(DerivedKey::Hour.value(before, UtcOffset::UTC), "23");
        // The seven days of a week come out in the order of the week.
        let week: Vec<String> = (14..21)
            .map(|day| DerivedKey::Weekday.value(at(2026, 12, day, 12, 0), UtcOffset::UTC))
            .collect();
        assert_eq!(
            week,
            [
                "Monday",
                "Tuesday",
                "Wednesday",
                "Thursday",
                "Friday",
                "Saturday",
                "Sunday"
            ]
        );

        assert!(DerivedKey::PERIODS.iter().all(|key| key.is_period()));
        assert!(!DerivedKey::Hour.is_period() && !DerivedKey::Weekday.is_period());
        assert_eq!(
            DerivedKey::period_from_name("@week"),
            Some(DerivedKey::Week)
        );
        assert_eq!(DerivedKey::period_from_name("@hour"), None);
        assert_eq!(DerivedKey::period_from_name("@weekday"), None);
    }

    #[test]
    fn a_period_has_its_turn_in_the_order_of_the_dates() {
        let (day, week, month) = (DerivedKey::Day, DerivedKey::Week, DerivedKey::Month);
        // Later is larger, across a month, a year and the turn of an era.
        for (key, values) in [
            (
                day,
                vec![
                    "-001-12-31",
                    "0000-01-01",
                    "1999-12-31",
                    "2026-01-31",
                    "2026-02-01",
                    "2026-12-13",
                    "10000-01-01",
                ],
            ),
            (
                week,
                vec![
                    "-001-W52", "0000-W01", "2025-W52", "2026-W01", "2026-W53", "2027-W01",
                ],
            ),
            (
                month,
                vec![
                    "-001-12", "0000-01", "2025-12", "2026-01", "2026-12", "10000-01",
                ],
            ),
        ] {
            let turns: Vec<Option<i64>> = values.iter().map(|value| key.turn(value)).collect();
            assert!(turns.iter().all(Option::is_some), "{values:?} {turns:?}");
            assert!(turns.windows(2).all(|pair| pair[0] < pair[1]), "{turns:?}");
        }
        // The turn of a day is its day count.
        assert_eq!(day.turn("1970-01-01"), Some(0));
        assert_eq!(day.turn("2024-02-29"), Some(days_from_civil(2024, 2, 29)));
        // A text that is no value of the key has none.
        for odd in [
            "2026-02-30",
            "2025-02-29",
            "2026-13-01",
            "2026-1-01",
            "26-01-01",
            "2026-12",
            "",
        ] {
            assert_eq!(day.turn(odd), None, "{odd}");
        }
        for odd in [
            "2026-W00", "2026-W54", "2026-W1", "2026-12", "2026W01", "W01",
        ] {
            assert_eq!(week.turn(odd), None, "{odd}");
        }
        for odd in [
            "2026-00",
            "2026-13",
            "2026-1",
            "2026-12-13",
            "+2026-01",
            "2026",
        ] {
            assert_eq!(month.turn(odd), None, "{odd}");
        }
        // Every value the keys give has a turn, and a later moment never an
        // earlier one.
        let moments = [
            at(-1, 12, 31, 23, 59),
            at(0, 1, 1, 0, 0),
            at(1969, 12, 31, 23, 59),
            at(2024, 12, 29, 12, 0),
            at(2024, 12, 30, 12, 0),
            at(2026, 1, 1, 0, 0),
            at(2026, 12, 13, 9, 30),
        ];
        for key in [day, week, month] {
            let turns: Vec<Option<i64>> = moments
                .iter()
                .map(|moment| key.turn(&key.value(*moment, UtcOffset::UTC)))
                .collect();
            assert!(turns.iter().all(Option::is_some), "{key:?} {turns:?}");
            assert!(
                turns.windows(2).all(|pair| pair[0] <= pair[1]),
                "{key:?} {turns:?}"
            );
        }
    }

    #[test]
    fn the_hours_and_the_weekdays_have_a_turn_in_their_own_order() {
        assert_eq!(DerivedKey::Hour.turn("00"), Some(0));
        assert_eq!(DerivedKey::Hour.turn("23"), Some(23));
        assert_eq!(DerivedKey::Hour.turn("24"), None);
        assert_eq!(DerivedKey::Hour.turn("noon"), None);
        assert_eq!(DerivedKey::Hour.turn("9"), None);
        assert_eq!(DerivedKey::Hour.turn("+9"), None);
        assert_eq!(DerivedKey::Hour.turn("009"), None);
        assert_eq!(DerivedKey::Weekday.turn("Monday"), Some(0));
        assert_eq!(DerivedKey::Weekday.turn("Sunday"), Some(6));
        assert_eq!(DerivedKey::Weekday.turn("monday"), None);
        // Every value the key gives has a turn.
        for hour in 0..24 {
            let value = DerivedKey::Hour.value(at(2026, 12, 13, hour, 0), UtcOffset::UTC);
            assert_eq!(DerivedKey::Hour.turn(&value), Some(hour));
        }
    }

    #[test]
    fn a_time_range_spans_its_moments_and_two_ranges_overlap_at_their_ends() {
        let at = Timestamp::from_millis;
        assert_eq!(TimeRange::of(Vec::new()), None);
        let one = TimeRange::of([at(5), at(1), at(3)]).unwrap();
        assert_eq!((one.first(), one.last()), (at(1), at(5)));
        let touching = TimeRange::of([at(5), at(9)]).unwrap();
        assert!(one.overlaps(touching) && touching.overlaps(one));
        let apart = TimeRange::of([at(6), at(9)]).unwrap();
        assert!(!one.overlaps(apart) && !apart.overlaps(one));
    }

    #[test]
    fn the_calendar_goes_both_ways() {
        for days in [-1, 0, 59, 10_957, 20_800] {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_in(2024, 2), 29);
        assert_eq!(days_in(2100, 2), 28);
    }
}
