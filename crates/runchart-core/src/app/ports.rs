//! The ports: what the use cases need from the outside world.
//!
//! An adapter that implements a port translates one format of the outside
//! world into the types of the domain, and the words of that format end in
//! the adapter. A line it cannot read is not dropped in silence: it comes
//! back as an [`Unread`], with where it was and why.
//!
//! Errors ([`SourceError`]) are about a whole source; fix them at the path
//! they name:
//!
//! - `NotFound`: there is no file at the path;
//! - `Unreadable`: the file is there and could not be read;
//! - `Invalid`: the file was read and, as a whole, is not of the form.

use std::collections::BTreeMap;

use crate::domain::definitions::Definitions;
use crate::domain::event::Events;
use crate::domain::fact::{Amount, Judgement, RunKey, Trial};

/// A source that could not be used at all.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    /// There is no file at the path.
    #[error("{path}: no such file")]
    NotFound {
        /// The path asked for.
        path: String,
    },
    /// The file is there and could not be read.
    #[error("{path}: cannot be read: {reason}")]
    Unreadable {
        /// The path asked for.
        path: String,
        /// What the system said.
        reason: String,
    },
    /// The file was read and is not of the form.
    #[error("{path}: {reason}")]
    Invalid {
        /// The path asked for.
        path: String,
        /// What is wrong, with where in the file when known.
        reason: String,
    },
}

/// A line of an input that was not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// The source, such as a file's path.
    pub source: String,
    /// The line, counted from 1.
    pub line: usize,
    /// Why it was not read, in full: what the line says of itself is in it.
    pub reason: String,
    /// The fault apart from what names this line, when the reason holds
    /// something of its own line (an id, the line of an earlier trial).
    /// Without it the reason is the kind.
    pub kind: Option<UnreadKind>,
}

impl Unread {
    /// What a listing groups the line by: the name of its kind, or the
    /// reason when it has no kind of its own.
    #[must_use]
    pub fn group(&self) -> &str {
        self.kind
            .as_ref()
            .map_or(self.reason.as_str(), |kind| kind.name.as_str())
    }
}

/// The kind of a fault that many lines can share, and what this line adds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreadKind {
    /// The fault, in words that hold nothing of one line: equal for every
    /// line of the kind.
    pub name: String,
    /// What this line adds to it, such as the id and the line of the trial
    /// that stands.
    pub detail: String,
}

/// Where a record was read: the source and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    /// The source, such as a file's path.
    pub source: String,
    /// The line, counted from 1.
    pub line: usize,
}

/// A trial with where it was read: the two travel together, so a trial
/// always has its origin.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadTrial {
    /// The trial.
    pub trial: Trial,
    /// Where it was read.
    pub origin: Origin,
}

/// What a source of facts gave.
///
/// Each trial comes with where it was read ([`ReadTrial`]), so that a trial
/// the use case cannot take (a second trial of an id) is reported at its
/// line as an unread line is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    /// The trials read, each with where it was read.
    pub trials: Vec<ReadTrial>,
    /// The judgements read.
    pub judgements: Vec<Judgement>,
    /// How many lines were read into a trial or a judgement.
    pub lines_read: usize,
    /// The lines that were not.
    pub unread: Vec<Unread>,
}

/// Hands over the trials and the judgements.
pub trait FactSource {
    /// Reads the facts.
    ///
    /// # Errors
    ///
    /// The source could not be used at all; see [`SourceError`].
    fn facts(&self) -> Result<Facts, SourceError>;
}

/// A run a source of costs knows of and could not give a cost for, such as a
/// run that used a model the price table does not hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unpriced {
    /// The run.
    pub run: RunKey,
    /// Why it has no cost.
    pub reason: String,
}

/// What a source of costs gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Costs {
    /// The cost of each run, by the key that joins it to a trial.
    pub by_run: BTreeMap<RunKey, Amount>,
    /// How many lines carried a cost that was read.
    pub lines_read: usize,
    /// The lines that were not read.
    pub unread: Vec<Unread>,
    /// The runs that have no cost, each with why.
    pub unpriced: Vec<Unpriced>,
}

/// Hands over what runs cost, as measured by another tool.
pub trait CostSource {
    /// Reads the costs.
    ///
    /// # Errors
    ///
    /// The source could not be used at all; see [`SourceError`].
    fn costs(&self) -> Result<Costs, SourceError>;
}

/// Hands over the dated events: what was changed and when.
pub trait EventSource {
    /// Reads the events, checked ([`Events::new`]).
    ///
    /// # Errors
    ///
    /// The source could not be used at all; see [`SourceError`]. An event
    /// not of the form, or a list [`Events::new`] refuses, makes the whole
    /// source invalid: the events are few and written by hand, and a
    /// reading that left one out would split at the wrong moment in
    /// silence.
    fn events(&self) -> Result<Events, SourceError>;
}

/// Hands over the definitions.
pub trait DefinitionSource {
    /// Reads the definitions.
    ///
    /// # Errors
    ///
    /// The source could not be used at all; see [`SourceError`].
    fn definitions(&self) -> Result<Definitions, SourceError>;
}
