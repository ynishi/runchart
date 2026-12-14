//! The rules and types of the problem, in its own words.
//!
//! Pure: nothing here touches the file system, a process, the environment, the
//! network, the clock or a random source. A value that comes from outside
//! (a file's contents, the current time) is passed in by the caller.
//! A value with rules is a type, not a `String`: an enum for a closed set,
//! a newtype that checks its input for anything else.
//!
//! ```text
//! fact         trials (with named values) and judgements (with the reason
//!   │          of a bad verdict): what happened; period: the day, week,
//!   │          month, hour and weekday of a trial's time, read as
//!   │          conditions (`@day` ...)
//!   ▼ a definition is applied            (slice: the whole, or a part;
//!   │                                     group: the groups of one key)
//! metric       a series: one point for each unit of work, with its counts;
//!   │          for a rate, also the units with their factors
//!   ├─► estimate   a rate with its interval, and its standing against a baseline
//!   ├─► chart      in control, or a signal
//!   ├─► compare    the difference of two groups, judged by an experiment
//!   └─► analysis   any method of the registry, on a series, two groups,
//!                  the units with their factors, or two lenses over the
//!                  units both judged: one Finding each
//!
//! definitions  what the user decided: metrics (a rate with its baseline),
//!              charts, experiments, and the analyses to run on them
//! event        what the user says was changed and when: listed beside the
//!              signals of a chart, and a moment a before/after reading
//!              splits the units at
//! ```
//!
//! An [`analysis`] reuses the computations of `estimate`, `chart` and
//! `compare` rather than repeating them.
//!
//! No module here names an input format, and none holds the order in which
//! cells ran: a cell is a label on a trial.

pub mod analysis;
pub mod chart;
pub mod compare;
pub mod definitions;
pub mod estimate;
pub mod event;
pub mod fact;
pub mod group;
pub mod metric;
pub mod period;
pub mod slice;
