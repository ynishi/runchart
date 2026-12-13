//! Dated events: what was changed, and when.
//!
//! An event is a moment with a name: a rule added to a review, a template
//! changed, a model swapped. It is the user's account of what changed, kept
//! apart from the records (which say what happened to each unit), so it can
//! be written after the fact and corrected without touching them.
//!
//! ```text
//! events file ──(infra adapter)──► Events: in order of time, names distinct
//!                                     │
//!   chart  ──► the events in the series; for a signal, the events within a
//!              declared distance before it (Events::before)
//!   compare --around NAME ──► the moment of the event ──► Slice::split_at:
//!              the units before it against the units from it on
//! ```
//!
//! An event may carry a note (words for a reader) and a scope: one condition
//! key with its value, such as `model = m`, for a change that touched only
//! the units with that condition. A chart lists an event with its scope and
//! does not narrow its units by it; a before/after reading of an event with
//! a scope reads only the units with that condition, on both sides.
//!
//! A before/after reading is of records split after the fact at a moment:
//! the units before it were not assigned to one side and the units after it
//! to the other, and everything else that changed around that moment is in
//! the difference. It is not an experiment, and nothing built from it says
//! "effect".
//!
//! Invariants, checked by [`Events::new`]:
//!
//! - the names are distinct, so a name finds one event;
//! - the events are in order of time (the order of the input for equal
//!   moments);
//! - a scope's key is a recorded condition, not one derived from the time:
//!   a period is said with the moment of the event itself.

use std::collections::BTreeSet;
use std::fmt;

use super::fact::{ConditionKey, Timestamp, checked_text};
use super::period::TimeRange;

checked_text!(
    /// The name of an event: what a comparison names with `--around`.
    EventName,
    "an event name"
);

checked_text!(
    /// Words about an event, for a reader.
    EventNote,
    "the note of an event"
);

/// The units an event touched: those with one condition at one value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventScope {
    /// The condition.
    pub key: ConditionKey,
    /// Its value.
    pub value: String,
}

impl fmt::Display for EventScope {
    /// `key=value`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}={}", self.key, self.value)
    }
}

/// One dated event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// When it happened.
    pub at: Timestamp,
    /// Its name.
    pub name: EventName,
    /// Words about it.
    pub note: Option<EventNote>,
    /// The units it touched; every unit when `None`.
    pub scope: Option<EventScope>,
}

/// What is wrong with a list of events. Each is fixed in the events file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventsError {
    /// Two events have one name; give each its own.
    DuplicateName(EventName),
    /// An event's scope names a key derived from the time; a period is said
    /// with the moment of the event, and a scope names a recorded condition.
    DerivedScope {
        /// The event.
        name: EventName,
        /// The key its scope names.
        key: ConditionKey,
    },
}

impl fmt::Display for EventsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateName(name) => write!(f, "two events are named {name}"),
            Self::DerivedScope { name, key } => write!(
                f,
                "the scope of the event {name} names {key}, a key derived from the time; a scope names a recorded condition"
            ),
        }
    }
}

impl std::error::Error for EventsError {}

/// The events, checked: names distinct, in order of time.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Events(Vec<Event>);

impl Events {
    /// Checks the events and puts them in order of time.
    ///
    /// # Errors
    ///
    /// See [`EventsError`].
    pub fn new(mut events: Vec<Event>) -> Result<Self, EventsError> {
        let mut seen = BTreeSet::new();
        for event in &events {
            if !seen.insert(&event.name) {
                return Err(EventsError::DuplicateName(event.name.clone()));
            }
            if let Some(scope) = &event.scope
                && scope.key.is_derived()
            {
                return Err(EventsError::DerivedScope {
                    name: event.name.clone(),
                    key: scope.key.clone(),
                });
            }
        }
        events.sort_by_key(|event| event.at);
        Ok(Self(events))
    }

    /// The events, in order of time.
    #[must_use]
    pub fn list(&self) -> &[Event] {
        &self.0
    }

    /// The event of a name.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&Event> {
        self.0.iter().find(|event| event.name.as_str() == name)
    }

    /// The events within a range of time, its ends included: the events in
    /// a series whose points span the range.
    #[must_use]
    pub fn within(&self, range: TimeRange) -> Vec<&Event> {
        self.0
            .iter()
            .filter(|event| event.at >= range.first() && event.at <= range.last())
            .collect()
    }

    /// The events at a moment or up to `distance` before it: what may have
    /// led to a signal raised at that moment.
    #[must_use]
    pub fn before(&self, at: Timestamp, distance: Distance) -> Vec<&Event> {
        let from = Timestamp::from_millis(at.millis().saturating_sub(distance.millis()));
        self.0
            .iter()
            .filter(|event| event.at >= from && event.at <= at)
            .collect()
    }
}

/// A span of time before a signal in which an event is listed beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Distance(i64);

/// The distance when none is declared: seven days.
pub const DEFAULT_DISTANCE: Distance = Distance(7 * 86_400_000);

/// A distance refused: not a positive number of milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DistanceError {
    /// The milliseconds given.
    pub millis: i64,
}

impl fmt::Display for DistanceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a distance before a signal is a positive span of time, not {} ms",
            self.millis
        )
    }
}

impl std::error::Error for DistanceError {}

impl Distance {
    /// A distance of a positive number of milliseconds.
    ///
    /// # Errors
    ///
    /// The number is not positive.
    pub fn from_millis(millis: i64) -> Result<Self, DistanceError> {
        if millis > 0 {
            Ok(Self(millis))
        } else {
            Err(DistanceError { millis })
        }
    }

    /// The milliseconds.
    #[must_use]
    pub fn millis(self) -> i64 {
        self.0
    }
}

impl fmt::Display for Distance {
    /// In the largest whole unit: `7d`, `12h`, `30m`, or milliseconds.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const DAY: i64 = 86_400_000;
        const HOUR: i64 = 3_600_000;
        const MINUTE: i64 = 60_000;
        let millis = self.0;
        if millis % DAY == 0 {
            write!(f, "{}d", millis / DAY)
        } else if millis % HOUR == 0 {
            write!(f, "{}h", millis / HOUR)
        } else if millis % MINUTE == 0 {
            write!(f, "{}m", millis / MINUTE)
        } else {
            write!(f, "{millis}ms")
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn event(name: &str, at: i64) -> Event {
        Event {
            at: Timestamp::from_millis(at),
            name: EventName::new(name).unwrap(),
            note: None,
            scope: None,
        }
    }

    #[test]
    fn events_are_put_in_order_of_time_and_a_name_finds_one() {
        let events = Events::new(vec![event("b", 20), event("a", 10)]).unwrap();
        let names: Vec<&str> = events.list().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["a", "b"]);
        assert_eq!(
            events.named("b").map(|e| e.at),
            Some(Timestamp::from_millis(20))
        );
        assert_eq!(events.named("c"), None);
    }

    #[test]
    fn two_events_of_one_name_and_a_scope_on_a_derived_key_are_refused() {
        assert_eq!(
            Events::new(vec![event("a", 1), event("a", 2)]),
            Err(EventsError::DuplicateName(EventName::new("a").unwrap()))
        );
        let mut scoped = event("weekly", 1);
        scoped.scope = Some(EventScope {
            key: ConditionKey::new("@week").unwrap(),
            value: "2026-W50".to_owned(),
        });
        assert!(matches!(
            Events::new(vec![scoped]),
            Err(EventsError::DerivedScope { .. })
        ));
    }

    #[test]
    fn the_events_before_a_moment_are_those_within_the_distance() {
        let events = Events::new(vec![
            event("old", 0),
            event("near", 900),
            event("after", 1100),
        ])
        .unwrap();
        let distance = Distance::from_millis(500).unwrap();
        let before: Vec<&str> = events
            .before(Timestamp::from_millis(1000), distance)
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(before, ["near"]);
        // The ends are included.
        let at_the_edge = events.before(Timestamp::from_millis(1400), distance);
        assert_eq!(at_the_edge.len(), 2);
        let range =
            TimeRange::of([Timestamp::from_millis(0), Timestamp::from_millis(1000)]).unwrap();
        assert_eq!(events.within(range).len(), 2);
        assert!(Distance::from_millis(0).is_err());
        assert_eq!(DEFAULT_DISTANCE.to_string(), "7d");
        assert_eq!(Distance::from_millis(3_600_000).unwrap().to_string(), "1h");
    }
}
