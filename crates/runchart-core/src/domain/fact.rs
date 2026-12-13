//! The records: what happened, whatever tool wrote it down.
//!
//! - A [`Trial`] is one run of a piece of work.
//! - A [`Judgement`] is the verdict of one [`Lens`] on the output of a unit of
//!   work or of a trial.
//! - A unit of work ([`UnitId`]) is what is counted as one independent
//!   observation. Several trials may belong to one unit (a piece of work that
//!   was run again).
//!
//! - A trial may carry named values besides its cost and its time (a wait in
//!   a queue, the size of a brief), each measured or absent as they are.
//! - A bad verdict may carry its [`Reason`], a short label.
//!
//! Invariants:
//!
//! - a value that could not be measured is [`Measure::Absent`] with a reason,
//!   never 0, and it cannot be read as a number without handling the absence;
//! - the ids of the trials in [`Records`] are distinct.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// What is wrong with a text that a checked type refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextProblem {
    /// The text is empty.
    Empty,
    /// The text holds a control character.
    Control,
    /// The text starts or ends with white space.
    Padded,
}

/// A text refused by a checked type. Fix the text in the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextError {
    /// What the text was meant to be, such as "a lens".
    pub what: &'static str,
    /// What is wrong with it.
    pub problem: TextProblem,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let problem = match self.problem {
            TextProblem::Empty => "is empty",
            TextProblem::Control => "holds a control character",
            TextProblem::Padded => "starts or ends with white space",
        };
        write!(f, "{} {problem}", self.what)
    }
}

impl std::error::Error for TextError {}

pub(crate) fn check_text(text: String, what: &'static str) -> Result<String, TextError> {
    let problem = if text.is_empty() {
        Some(TextProblem::Empty)
    } else if text.chars().any(char::is_control) {
        Some(TextProblem::Control)
    } else if text.trim() != text {
        Some(TextProblem::Padded)
    } else {
        None
    };
    match problem {
        Some(problem) => Err(TextError { what, problem }),
        None => Ok(text),
    }
}

macro_rules! checked_text {
    ($(#[$doc:meta])* $name:ident, $what:literal) => {
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            /// Checks the text and wraps it.
            ///
            /// # Errors
            ///
            /// The text is empty, holds a control character, or starts or
            /// ends with white space.
            pub fn new(
                text: impl Into<String>,
            ) -> Result<Self, $crate::domain::fact::TextError> {
                $crate::domain::fact::check_text(text.into(), $what).map(Self)
            }

            /// The text.
            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}
pub(crate) use checked_text;

checked_text!(
    /// The id of a trial, given by the input.
    TrialId,
    "a trial id"
);
checked_text!(
    /// The id of a unit of work: what is counted as one observation.
    UnitId,
    "a unit id"
);
checked_text!(
    /// The kind of work a trial did. A free label: a new cell needs no code.
    Cell,
    "a cell"
);
checked_text!(
    /// The key that joins a trial to what another tool measured about its run.
    RunKey,
    "a run key"
);
checked_text!(
    /// Who or what judges: a reviewer, a test run, a merge, a fix found later.
    Lens,
    "a lens"
);
checked_text!(
    /// The name of a condition of a trial, such as `model`.
    ConditionKey,
    "a condition key"
);
checked_text!(
    /// Why a value could not be measured.
    AbsentReason,
    "the reason a value is absent"
);
checked_text!(
    /// The name of a measured value of a trial, such as `queue_wait`.
    ValueName,
    "a value name"
);
checked_text!(
    /// Why a verdict is bad: a short label such as `spec` or `environment`.
    Reason,
    "the reason of a bad verdict"
);

/// A moment, in milliseconds since 1970-01-01T00:00:00Z. The domain never
/// reads a clock: every moment comes from the records or the definitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl Timestamp {
    /// A moment from its milliseconds since the epoch.
    #[must_use]
    pub fn from_millis(millis: i64) -> Self {
        Self(millis)
    }

    /// Milliseconds since the epoch.
    #[must_use]
    pub fn millis(self) -> i64 {
        self.0
    }
}

/// A number refused by a checked type. Fix the number in the input.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberError {
    /// What the number was meant to be.
    pub what: &'static str,
    /// The number refused.
    pub value: f64,
}

impl fmt::Display for NumberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} cannot be {}", self.what, self.value)
    }
}

impl std::error::Error for NumberError {}

/// A measured quantity that cannot be negative: a cost, a time.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Amount(f64);

impl Amount {
    /// Checks the number and wraps it.
    ///
    /// # Errors
    ///
    /// The number is negative, infinite or not a number.
    pub fn new(value: f64) -> Result<Self, NumberError> {
        if value.is_finite() && value >= 0.0 {
            Ok(Self(value))
        } else {
            Err(NumberError {
                what: "an amount",
                value,
            })
        }
    }

    /// The number.
    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }
}

/// A proportion between 0 and 1, both included.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Rate(f64);

impl Rate {
    /// Checks the number and wraps it.
    ///
    /// # Errors
    ///
    /// The number is outside 0 to 1, or not a number.
    pub fn new(value: f64) -> Result<Self, NumberError> {
        if (0.0..=1.0).contains(&value) {
            Ok(Self(value))
        } else {
            Err(NumberError {
                what: "a rate",
                value,
            })
        }
    }

    /// The number.
    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }
}

/// A value that was measured, or the reason it was not. There is no way to
/// read the number without saying what to do when it is absent.
#[derive(Debug, Clone, PartialEq)]
pub enum Measure<T> {
    /// The value measured.
    Present(T),
    /// Not measured, and why.
    Absent(AbsentReason),
    /// Measured together with another trial, which carries the value: it
    /// adds nothing of its own and is not absent.
    Carried(TrialId),
}

/// The conditions of a trial: attributes such as the model or the group of an
/// experiment. Only the value of a condition is free text.
pub type Conditions = BTreeMap<ConditionKey, String>;

/// One run of a piece of work.
#[derive(Debug, Clone, PartialEq)]
pub struct Trial {
    /// The trial's id.
    pub id: TrialId,
    /// The unit of work it belongs to.
    pub unit: UnitId,
    /// The kind of work done.
    pub cell: Cell,
    /// The key to join what another tool measured about this run, if any.
    pub run: Option<RunKey>,
    /// When it ran.
    pub at: Timestamp,
    /// Its conditions.
    pub conditions: Conditions,
    /// What it cost.
    pub cost: Measure<Amount>,
    /// How long it took, in seconds.
    pub duration: Measure<Amount>,
    /// Its other measured values, by name. A name the trial does not carry
    /// is not measured for it, the same as an absent value.
    pub values: BTreeMap<ValueName, Measure<Amount>>,
}

/// The two results a judgement can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// The output was good.
    Good,
    /// The output was not.
    Bad,
}

/// What a judgement is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// The output of a unit of work.
    Unit(UnitId),
    /// The output of one trial; it counts for the unit the trial belongs to.
    Trial(TrialId),
}

/// The verdict of one lens on an output. A judgement belongs to one lens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    /// Who or what judged.
    pub lens: Lens,
    /// What was judged.
    pub subject: Subject,
    /// The result.
    pub verdict: Verdict,
    /// When.
    pub at: Timestamp,
    /// Why the verdict is bad, when the judgement says. Only a bad verdict
    /// has one.
    pub reason: Option<Reason>,
}

/// Two trials of the records have the same id. Give each trial its own id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateTrial {
    /// The id seen twice.
    pub id: TrialId,
}

impl fmt::Display for DuplicateTrial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "two trials have the id {}", self.id)
    }
}

impl std::error::Error for DuplicateTrial {}

/// Everything read: the trials and the judgements.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Records {
    trials: Vec<Trial>,
    judgements: Vec<Judgement>,
}

impl Records {
    /// Puts trials and judgements together.
    ///
    /// # Errors
    ///
    /// Two trials have the same id.
    pub fn new(trials: Vec<Trial>, judgements: Vec<Judgement>) -> Result<Self, DuplicateTrial> {
        let mut seen = BTreeSet::new();
        for trial in &trials {
            if !seen.insert(&trial.id) {
                return Err(DuplicateTrial {
                    id: trial.id.clone(),
                });
            }
        }
        Ok(Self { trials, judgements })
    }

    /// The trials, in the order they were read.
    #[must_use]
    pub fn trials(&self) -> &[Trial] {
        &self.trials
    }

    /// The judgements, in the order they were read.
    #[must_use]
    pub fn judgements(&self) -> &[Judgement] {
        &self.judgements
    }

    /// Takes the records apart, to put them together again after a change.
    #[must_use]
    pub fn into_parts(self) -> (Vec<Trial>, Vec<Judgement>) {
        (self.trials, self.judgements)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;

    /// A trial for tests: cost and duration measured, no conditions.
    pub(crate) fn trial(id: &str, unit: &str, cell: &str, at: i64) -> Trial {
        Trial {
            id: TrialId::new(id).unwrap(),
            unit: UnitId::new(unit).unwrap(),
            cell: Cell::new(cell).unwrap(),
            run: None,
            at: Timestamp::from_millis(at),
            conditions: Conditions::new(),
            cost: Measure::Present(Amount::new(1.0).unwrap()),
            duration: Measure::Present(Amount::new(10.0).unwrap()),
            values: BTreeMap::new(),
        }
    }

    /// A judgement of a unit for tests, with no reason.
    pub(crate) fn judgement(lens: &str, unit: &str, good: bool, at: i64) -> Judgement {
        Judgement {
            lens: Lens::new(lens).unwrap(),
            subject: Subject::Unit(UnitId::new(unit).unwrap()),
            verdict: if good { Verdict::Good } else { Verdict::Bad },
            at: Timestamp::from_millis(at),
            reason: None,
        }
    }

    #[test]
    fn a_checked_text_refuses_empty_control_and_padded() {
        assert_eq!(Lens::new("").unwrap_err().problem, TextProblem::Empty);
        assert_eq!(Lens::new("a\nb").unwrap_err().problem, TextProblem::Control);
        assert_eq!(Lens::new(" a").unwrap_err().problem, TextProblem::Padded);
        assert_eq!(Lens::new("review").unwrap().as_str(), "review");
    }

    #[test]
    fn an_amount_refuses_negative_and_not_a_number() {
        assert!(Amount::new(-0.1).is_err());
        assert!(Amount::new(f64::NAN).is_err());
        assert!(Amount::new(f64::INFINITY).is_err());
        assert!(Amount::new(0.0).is_ok());
    }

    #[test]
    fn a_rate_is_between_0_and_1() {
        assert!(Rate::new(-0.01).is_err());
        assert!(Rate::new(1.01).is_err());
        assert!(Rate::new(f64::NAN).is_err());
        assert!(Rate::new(0.0).is_ok());
        assert!(Rate::new(1.0).is_ok());
    }

    #[test]
    fn records_refuse_two_trials_with_one_id() {
        let twice = vec![trial("t1", "u1", "c", 1), trial("t1", "u2", "c", 2)];
        assert!(Records::new(twice, Vec::new()).is_err());
    }
}
