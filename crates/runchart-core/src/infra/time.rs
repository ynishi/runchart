//! Moments as text: RFC 3339 in, RFC 3339 in UTC out.
//!
//! The domain holds a moment as milliseconds since the epoch
//! ([`Timestamp`]); the text form belongs to the file forms and ends here.
//! The form read is `YYYY-MM-DDThh:mm:ss`, an optional fraction of a second,
//! and `Z` or an offset `+hh:mm` / `-hh:mm`. Fractions finer than a
//! millisecond are cut.

use crate::domain::fact::Timestamp;

const MILLIS_A_DAY: i64 = 86_400_000;

/// Reads an RFC 3339 moment. `None` when the text is not one.
#[must_use]
pub fn parse(text: &str) -> Option<Timestamp> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || !text.is_ascii() {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<i64> {
        let digits = text.get(from..to)?;
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let is = |at: usize, any_of: &[u8]| bytes.get(at).is_some_and(|byte| any_of.contains(byte));
    if !(is(4, b"-") && is(7, b"-") && is(10, b"Tt ") && is(13, b":") && is(16, b":")) {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if !(1..=12).contains(&month)
        || !(1..=days_in(year, month)).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut at = 19;
    let mut millis = 0;
    if is(at, b".") {
        let start = at + 1;
        let end = start
            + bytes
                .get(start..)?
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        if end == start {
            return None;
        }
        let shown = text.get(start..end.min(start + 3))?;
        millis = shown.parse::<i64>().ok()? * [100, 10, 1].get(shown.len() - 1).copied()?;
        at = end;
    }
    let offset_minutes = match *bytes.get(at)? {
        b'Z' | b'z' if at + 1 == bytes.len() => 0,
        sign @ (b'+' | b'-') if at + 6 == bytes.len() && is(at + 3, b":") => {
            let (hours, minutes) = (number(at + 1, at + 3)?, number(at + 4, at + 6)?);
            if hours > 23 || minutes > 59 {
                return None;
            }
            let total = hours * 60 + minutes;
            if sign == b'-' { -total } else { total }
        }
        _ => return None,
    };
    let seconds = hour * 3600 + minute * 60 + second - offset_minutes * 60;
    Some(Timestamp::from_millis(
        days_from_civil(year, month, day) * MILLIS_A_DAY + seconds * 1000 + millis,
    ))
}

/// Writes a moment as RFC 3339 in UTC, with milliseconds only when it has any.
#[must_use]
pub fn format(moment: Timestamp) -> String {
    let days = moment.millis().div_euclid(MILLIS_A_DAY);
    let rest = moment.millis().rem_euclid(MILLIS_A_DAY);
    let (year, month, day) = civil_from_days(days);
    let (hour, minute, second, millis) = (
        rest / 3_600_000,
        rest / 60_000 % 60,
        rest / 1000 % 60,
        rest % 1000,
    );
    let date = format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}");
    if millis == 0 {
        format!("{date}Z")
    } else {
        format!("{date}.{millis:03}Z")
    }
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in(year: i64, month: i64) -> i64 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 31,
    }
}

/// Days from 1970-01-01 to a date of the proleptic Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // Years run from March, so the leap day is the last day of a year.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date of a count of days from 1970-01-01: the inverse of
/// [`days_from_civil`].
fn civil_from_days(days: i64) -> (i64, i64, i64) {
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

    #[test]
    fn known_moments_are_read() {
        assert_eq!(parse("1970-01-01T00:00:00Z").unwrap().millis(), 0);
        assert_eq!(
            parse("2000-03-01T00:00:00Z").unwrap().millis(),
            951_868_800_000
        );
        assert_eq!(
            parse("2026-12-12T09:30:15.250+09:00").unwrap().millis(),
            parse("2026-12-12T00:30:15.25Z").unwrap().millis()
        );
        assert_eq!(
            parse("2024-02-29T12:00:00.123456Z").unwrap().millis() % 1000,
            123
        );
    }

    #[test]
    fn what_is_not_a_moment_is_refused() {
        for text in [
            "",
            "2026-12-12",
            "2026-12-12T09:30:15",
            "2026-13-01T00:00:00Z",
            "2025-02-29T00:00:00Z",
            "2026-12-12T24:00:00Z",
            "2026-12-12T09:30:15.Z",
            "2026-12-12T09:30:15+0900",
            "2026-12-12T09:30:15Zjunk",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn a_moment_written_reads_back() {
        for text in [
            "1970-01-01T00:00:00Z",
            "1969-12-31T23:59:59.999Z",
            "2024-02-29T12:00:00Z",
            "2026-12-12T09:30:15.250Z",
        ] {
            assert_eq!(format(parse(text).unwrap()), text);
        }
    }
}
