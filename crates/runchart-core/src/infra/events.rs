//! The events file, version 1: TOML.
//!
//! ```toml
//! v = 1
//!
//! [[event]]
//! name = "stricter-review"         # what `compare --around` names
//! at = "2026-12-01"                # a date (the start of that day at
//!                                  # --utc-offset) or an RFC 3339 moment
//! note = "the review asks for tests"   # optional: words for a reader
//!
//! [[event]]
//! name = "new-template"
//! at = "2026-12-08T09:30:00+09:00"
//! scope = { model = "m" }          # optional: the units of one recorded
//!                                  # condition at one value
//! ```
//!
//! The form is TOML, with a version key, as the definitions file is: events
//! are written by hand, a few at a time, and say what the user decided and
//! when, as the definitions say what the user measures. The records file is
//! JSON Lines because a program appends to it line by line; nothing appends
//! to this one. A moment may be written as text or as a TOML date or date
//! and time, and is read by [`super::time`]: a date, or a date and time
//! without an offset, is read at the offset of the command
//! (`--utc-offset`).
//!
//! ```text
//! events file ──► TomlEvents ──(Events::new: names distinct, in order)──► EventSource
//! ```
//!
//! Invariants:
//!
//! - a file of another version is refused;
//! - a key the form does not have is refused, and the error names it;
//! - a scope holds exactly one condition, and its key is a recorded one;
//! - the list is checked by [`Events::new`] before it is handed over.
//!
//! Errors are [`SourceError::Invalid`], with the reason: the TOML parser's
//! message (with the line), the event and what is wrong with it, or the
//! check of [`Events::new`]. A single bad event refuses the whole file: the
//! events are few, and a reading that left one out in silence would split
//! a comparison at the wrong moment. Fix the file.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use super::time;
use crate::app::ports::{EventSource, SourceError};
use crate::domain::event::{Event, EventName, EventNote, EventScope, Events};
use crate::domain::fact::ConditionKey;
use crate::domain::period::UtcOffset;

/// The version of the form this adapter reads.
pub const VERSION: u32 = 1;

/// An events file of version 1, read at an offset from UTC.
#[derive(Debug, Clone)]
pub struct TomlEvents {
    path: PathBuf,
    offset: UtcOffset,
}

impl TomlEvents {
    /// The file to read, and the offset its dates are read at.
    #[must_use]
    pub fn new(path: PathBuf, offset: UtcOffset) -> Self {
        Self { path, offset }
    }
}

impl EventSource for TomlEvents {
    fn events(&self) -> Result<Events, SourceError> {
        let text = super::read(&self.path)?;
        parse(&text, self.offset).map_err(|reason| SourceError::Invalid {
            path: self.path.display().to_string(),
            reason,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDto {
    v: u32,
    #[serde(default)]
    event: Vec<EventDto>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EventDto {
    name: String,
    at: toml::Value,
    note: Option<String>,
    #[serde(default)]
    scope: BTreeMap<String, String>,
}

fn parse(text: &str, offset: UtcOffset) -> Result<Events, String> {
    let file: FileDto = toml::from_str(text).map_err(|error| error.to_string())?;
    if file.v != VERSION {
        return Err(format!("version {}; this reads version {VERSION}", file.v));
    }
    let events = file
        .event
        .into_iter()
        .map(|dto| event(dto, offset))
        .collect::<Result<Vec<_>, _>>()?;
    Events::new(events).map_err(|error| error.to_string())
}

fn event(dto: EventDto, offset: UtcOffset) -> Result<Event, String> {
    let named = |problem: String| format!("event {:?}: {problem}", dto.name);
    let name = EventName::new(dto.name.as_str()).map_err(|e| e.to_string())?;
    let text = match &dto.at {
        toml::Value::String(text) => text.clone(),
        toml::Value::Datetime(moment) => moment.to_string(),
        _ => return Err(named("\"at\" is a date or a moment".to_owned())),
    };
    let at = time::parse_bound(&text, offset)
        .or_else(|| time::parse_local(&text, offset))
        .ok_or_else(|| {
            named(format!(
                "\"at\" is a date YYYY-MM-DD or an RFC 3339 moment, not {text:?}"
            ))
        })?;
    let note = dto
        .note
        .as_deref()
        .map(EventNote::new)
        .transpose()
        .map_err(|e| named(e.to_string()))?;
    let mut pairs = dto.scope.iter();
    let scope = match (pairs.next(), pairs.next()) {
        (None, _) => None,
        (Some((key, value)), None) => Some(EventScope {
            key: ConditionKey::new(key.as_str()).map_err(|e| named(e.to_string()))?,
            value: value.clone(),
        }),
        (Some(_), Some(_)) => {
            return Err(named("\"scope\" holds one condition".to_owned()));
        }
    };
    Ok(Event {
        at,
        name,
        note,
        scope,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::fact::Timestamp;

    const FILE: &str = r#"
v = 1

[[event]]
name = "new-template"
at = "2026-12-08T09:30:00+09:00"
scope = { model = "m" }

[[event]]
name = "stricter-review"
at = "2026-12-01"
note = "the review asks for tests"

[[event]]
name = "toml-date"
at = 2026-12-02
"#;

    #[test]
    fn a_file_of_events_is_read_in_order_of_time() {
        let tokyo = UtcOffset::from_minutes(540).unwrap();
        let events = parse(FILE, tokyo).unwrap();
        let names: Vec<&str> = events.list().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["stricter-review", "toml-date", "new-template"]);
        // The date is the start of the day at +09:00: 2026-11-30T15:00Z.
        let first = &events.list()[0];
        assert_eq!(first.at, time::parse("2026-11-30T15:00:00Z").unwrap());
        assert_eq!(
            first.note.as_ref().map(EventNote::as_str),
            Some("the review asks for tests")
        );
        let scoped = events.named("new-template").unwrap();
        assert_eq!(
            scoped.scope.as_ref().map(ToString::to_string),
            Some("model=m".to_owned())
        );
        assert_eq!(scoped.at, time::parse("2026-12-08T00:30:00Z").unwrap());
        // A TOML date is read as the same date written as text.
        let toml_date = events.named("toml-date").unwrap();
        assert_eq!(
            toml_date.at,
            time::parse_bound("2026-12-02", tokyo).unwrap()
        );
        assert!(toml_date.at > Timestamp::from_millis(0));
    }

    #[test]
    fn what_is_not_of_the_form_is_refused_with_its_reason() {
        for (text, part) in [
            ("v = 2", "version 2"),
            (
                "v = 1\n[[event]]\nname = \"a\"\nat = \"2026-12-01\"\ncolour = 1",
                "colour",
            ),
            (
                "v = 1\n[[event]]\nname = \"a\"\nat = \"soon\"",
                "event \"a\": \"at\"",
            ),
            (
                "v = 1\n[[event]]\nname = \"a\"\nat = 5",
                "\"at\" is a date or a moment",
            ),
            (
                "v = 1\n[[event]]\nname = \"a\"\nat = \"2026-12-01\"\nscope = { a = \"1\", b = \"2\" }",
                "\"scope\" holds one condition",
            ),
            (
                "v = 1\n[[event]]\nname = \"a\"\nat = \"2026-12-01\"\n[[event]]\nname = \"a\"\nat = \"2026-12-02\"",
                "two events are named a",
            ),
            (
                "v = 1\n[[event]]\nname = \"a\"\nat = \"2026-12-01\"\nscope = { \"@day\" = \"2026-12-01\" }",
                "a key derived from the time",
            ),
        ] {
            let error = parse(text, UtcOffset::UTC).unwrap_err();
            assert!(error.contains(part), "{text:?} gave {error:?}");
        }
    }

    #[test]
    fn a_missing_file_is_not_found() {
        let missing = TomlEvents::new(PathBuf::from("/nonexistent/events.toml"), UtcOffset::UTC);
        assert!(matches!(
            missing.events(),
            Err(SourceError::NotFound { .. })
        ));
    }
}
