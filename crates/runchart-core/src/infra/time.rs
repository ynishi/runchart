//! Moments as text: RFC 3339 in, RFC 3339 at an offset from UTC out
//! ([`format()`]: `Z` at UTC, `+hh:mm` / `-hh:mm` otherwise).
//!
//! The domain holds a moment as milliseconds since the epoch
//! ([`Timestamp`]); the text forms read end here. The form read is
//! `YYYY-MM-DDThh:mm:ss`, an optional fraction of a second, and `Z` or an
//! offset `+hh:mm` / `-hh:mm`. Fractions finer than a millisecond are cut.
//! The calendar and the form written are the domain's
//! ([`crate::domain::period`], [`Timestamp::at_offset`]), so they are
//! written once.
//!
//! The command line reads more forms here: an offset from UTC
//! ([`parse_offset`]: `Z`, `+hh:mm`, `-hh:mm`), one end of a period
//! ([`parse_bound`]: a moment, or a date `YYYY-MM-DD`, the start of that day
//! at the offset given), and a span of time ([`parse_duration`]: `7d`,
//! `12h`, `30m`). The events file also reads a date and time without an
//! offset ([`parse_local`]), at the offset given. A parameter of a method
//! written as a TOML date or time is read by [`from_toml`].

use crate::domain::analysis::Moment;
use crate::domain::event::Distance;
use crate::domain::fact::Timestamp;
use crate::domain::period::{UtcOffset, days_from_civil, days_in};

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

/// Reads a TOML date or time as a moment: a date alone is the start of that
/// day (at an offset applied later, [`Moment::at`]), a date and time with an
/// offset is that instant, cut to the millisecond. `None` for a time alone
/// and for a date and time with no offset, which name no instant.
#[must_use]
pub fn from_toml(datetime: &toml::value::Datetime) -> Option<Moment> {
    let date = datetime.date?;
    let days = days_from_civil(
        i64::from(date.year),
        i64::from(date.month),
        i64::from(date.day),
    );
    match (datetime.time, datetime.offset) {
        (None, None) => Some(Moment::StartOf(days)),
        (Some(time), Some(offset)) => {
            let offset_minutes = match offset {
                toml::value::Offset::Z => 0,
                toml::value::Offset::Custom { minutes } => i64::from(minutes),
            };
            let seconds = i64::from(time.hour) * 3600
                + i64::from(time.minute) * 60
                + i64::from(time.second.unwrap_or(0))
                - offset_minutes * 60;
            let millis = i64::from(time.nanosecond.unwrap_or(0) / 1_000_000);
            Some(Moment::At(Timestamp::from_millis(
                days * MILLIS_A_DAY + seconds * 1000 + millis,
            )))
        }
        _ => None,
    }
}

/// Writes a moment as RFC 3339 at an offset from UTC, with milliseconds
/// only when it has any: the moment's own text form
/// ([`Timestamp::at_offset`]), `Z` for UTC and `+hh:mm` / `-hh:mm`
/// otherwise.
#[must_use]
pub fn format(moment: Timestamp, offset: UtcOffset) -> String {
    moment.at_offset(offset).to_string()
}

/// Reads an offset from UTC: `Z`, `+hh:mm` or `-hh:mm` (at most 23:59).
/// `None` when the text is not one.
#[must_use]
pub fn parse_offset(text: &str) -> Option<UtcOffset> {
    if text == "Z" || text == "z" {
        return Some(UtcOffset::UTC);
    }
    let bytes = text.as_bytes();
    let sign = match bytes.first()? {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    if bytes.len() != 6 || bytes.get(3) != Some(&b':') {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<i32> {
        let digits = text.get(from..to)?;
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (hours, minutes) = (number(1, 3)?, number(4, 6)?);
    if minutes > 59 {
        return None;
    }
    UtcOffset::from_minutes(sign * (hours * 60 + minutes)).ok()
}

/// Reads one end of a period: an RFC 3339 moment, or a date `YYYY-MM-DD`,
/// which is the start of that day at the offset given. `None` when the text
/// is neither.
#[must_use]
pub fn parse_bound(text: &str, offset: UtcOffset) -> Option<Timestamp> {
    if let Some(moment) = parse(text) {
        return Some(moment);
    }
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<i64> {
        let digits = text.get(from..to)?;
        digits
            .bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    if !(1..=12).contains(&month) || !(1..=days_in(year, month)).contains(&day) {
        return None;
    }
    Some(offset.start_of_day(days_from_civil(year, month, day)))
}

/// Reads a date and time without an offset (`YYYY-MM-DDThh:mm:ss`, as a
/// TOML local date and time writes it) at the offset given. `None` when the
/// text is not one, or already carries an offset.
#[must_use]
pub fn parse_local(text: &str, offset: UtcOffset) -> Option<Timestamp> {
    parse(&format!("{text}{offset}"))
}

/// Reads a span of time: a whole number and a unit, `d` (days), `h` (hours)
/// or `m` (minutes), such as `7d` or `12h`. `None` when the text is not one,
/// or is not positive.
#[must_use]
pub fn parse_duration(text: &str) -> Option<Distance> {
    let unit = text.chars().last()?;
    let number: i64 = text.get(..text.len() - unit.len_utf8())?.parse().ok()?;
    let millis = match unit {
        'd' => number.checked_mul(86_400_000)?,
        'h' => number.checked_mul(3_600_000)?,
        'm' => number.checked_mul(60_000)?,
        _ => return None,
    };
    Distance::from_millis(millis).ok()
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
    fn an_offset_and_the_end_of_a_period_are_read() {
        assert_eq!(parse_offset("+09:00").map(UtcOffset::minutes), Some(540));
        assert_eq!(parse_offset("-05:30").map(UtcOffset::minutes), Some(-330));
        assert_eq!(parse_offset("Z"), Some(UtcOffset::UTC));
        for text in ["09:00", "+9:00", "+24:00", "+09:60", "+0900", ""] {
            assert_eq!(parse_offset(text), None, "{text}");
        }
        let tokyo = UtcOffset::from_minutes(540).unwrap();
        // A date is the start of the day at the offset.
        assert_eq!(
            parse_bound("2026-12-01", tokyo),
            parse("2026-11-30T15:00:00Z")
        );
        assert_eq!(
            parse_bound("2026-12-01", UtcOffset::UTC),
            parse("2026-12-01T00:00:00Z")
        );
        // A moment is read as it is, whatever the offset.
        assert_eq!(
            parse_bound("2026-12-01T09:00:00+09:00", UtcOffset::UTC),
            parse("2026-12-01T00:00:00Z")
        );
        for text in ["2026-13-01", "2026-02-30", "2026-1-01", "yesterday"] {
            assert_eq!(parse_bound(text, UtcOffset::UTC), None, "{text}");
        }
    }

    #[test]
    fn a_local_moment_and_a_span_of_time_are_read() {
        let tokyo = UtcOffset::from_minutes(540).unwrap();
        assert_eq!(
            parse_local("2026-12-01T09:00:00", tokyo),
            parse("2026-12-01T00:00:00Z")
        );
        assert_eq!(parse_local("2026-12-01T09:00:00Z", tokyo), None);
        assert_eq!(
            parse_duration("7d").map(Distance::millis),
            Some(604_800_000)
        );
        assert_eq!(
            parse_duration("12h").map(Distance::millis),
            Some(43_200_000)
        );
        assert_eq!(parse_duration("30m").map(Distance::millis), Some(1_800_000));
        for text in ["", "d", "7", "7w", "0d", "-1d", "1.5h"] {
            assert_eq!(parse_duration(text), None, "{text}");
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
            assert_eq!(format(parse(text).unwrap(), UtcOffset::UTC), text);
        }
        // Written at an offset, the text reads back to the same moment,
        // and a text at that offset is written as it was read.
        let offsets = [
            parse_offset("+09:00").unwrap(),
            parse_offset("-05:30").unwrap(),
        ];
        for text in [
            "1970-01-01T00:00:00Z",
            "1969-12-31T23:59:59.999Z",
            "2026-12-12T09:30:15.250Z",
            "0000-01-01T00:00:00Z",
            "9999-12-31T23:59:59Z",
        ] {
            let moment = parse(text).unwrap();
            for offset in offsets {
                assert_eq!(parse(&format(moment, offset)), Some(moment), "{text}");
            }
        }
        for (text, offset) in [
            ("2026-12-02T00:00:00+09:00", offsets[0]),
            ("1969-12-31T18:30:00.250-05:30", offsets[1]),
        ] {
            assert_eq!(format(parse(text).unwrap(), offset), text);
        }
    }
}
