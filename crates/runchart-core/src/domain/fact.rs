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
//! - A trial may name the case it is an instance of ([`CaseId`]): the same
//!   piece of work done under two conditions has one case, so two groups can
//!   be paired by it.
//! - A condition is read by its key through [`Trial::condition`]: a recorded
//!   condition, or a key derived from the trial's time (`@day`, `@week`,
//!   `@month`, `@hour`, `@weekday`, see [`super::period`]).
//!
//! Two ways put [`Records`] together, and they differ only on a trial id
//! seen twice:
//!
//! ```text
//! Records::new           a second trial of an id ──► DuplicateTrial, nothing built
//! Records::keeping_first a second trial of an id ──► left out, returned as a
//!                        RejectedTrial: the same trial again (equal in every
//!                        field), or another trial with the id of an earlier one
//! ```
//!
//! The rules of an id as a records file states them are in the doc of the
//! records file adapter (`infra::facts_jsonl`); here only the rule both ways
//! keep: the first trial of an id stands.
//!
//! Invariants:
//!
//! - a value that could not be measured is [`Measure::Absent`] with a reason,
//!   never 0, and it cannot be read as a number without handling the absence;
//! - the ids of the trials in [`Records`] are distinct;
//! - a judgement is never left out for its subject: several judgements of one
//!   unit are meant, and which stands is the rule of a metric.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use super::period::{DERIVED_MARK, DerivedKey, UtcOffset, civil_from_days};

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
checked_text!(
    /// The case a trial is an instance of: the same piece of work given under
    /// two conditions (two models, two prompts) carries one case in both, so
    /// that two groups can be compared case by case.
    CaseId,
    "a case"
);

impl ConditionKey {
    /// Whether the key is derived from the time of a trial (it starts with
    /// [`DERIVED_MARK`]) rather than recorded with it.
    #[must_use]
    pub fn is_derived(&self) -> bool {
        self.0.starts_with(DERIVED_MARK)
    }
}

/// A moment, in milliseconds since 1970-01-01T00:00:00Z. The domain never
/// reads a clock: every moment comes from the records or the definitions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

impl fmt::Display for Timestamp {
    /// RFC 3339 in UTC, with milliseconds only when it has any: the moment
    /// as [`Timestamp::at_offset`] writes it at no offset.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.at_offset(UtcOffset::UTC).fmt(f)
    }
}

/// A moment as it is written at an offset from UTC
/// ([`Timestamp::at_offset`]): the one place a moment is written as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtOffset {
    moment: Timestamp,
    offset: UtcOffset,
}

impl fmt::Display for AtOffset {
    /// RFC 3339: the date and the time of day at the offset, with
    /// milliseconds only when the moment has any, then `Z` for UTC or the
    /// offset as `+hh:mm` / `-hh:mm`. The text names the same moment
    /// whatever the offset.
    ///
    /// RFC 3339 has the years 0000 to 9999. A moment whose date at the
    /// offset is in another year (the first or the last hours of that
    /// span) is written in UTC instead, so that a moment the records can
    /// hold is always written as text that reads back.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const MILLIS_A_DAY: i64 = 86_400_000;
        let civil = |millis: i64| {
            let (year, month, day) = civil_from_days(millis.div_euclid(MILLIS_A_DAY));
            (year, month, day, millis.rem_euclid(MILLIS_A_DAY))
        };
        let at_offset = self
            .moment
            .0
            .checked_add(i64::from(self.offset.minutes()) * 60_000)
            .map(civil)
            .filter(|(year, ..)| (0..=9999).contains(year));
        let (offset, (year, month, day, rest)) = match at_offset {
            Some(local) => (self.offset, local),
            None => (UtcOffset::UTC, civil(self.moment.0)),
        };
        let (hour, minute, second, millis) = (
            rest / 3_600_000,
            rest / 60_000 % 60,
            rest / 1000 % 60,
            rest % 1000,
        );
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}"
        )?;
        if millis != 0 {
            write!(f, ".{millis:03}")?;
        }
        if offset == UtcOffset::UTC {
            f.write_str("Z")
        } else {
            write!(f, "{offset}")
        }
    }
}

impl Timestamp {
    /// This moment as text at an offset from UTC: the date and the time a
    /// reader at that offset would write for it, with the offset. A date
    /// given at the offset of a command is read back as that date.
    #[must_use]
    pub fn at_offset(self, offset: UtcOffset) -> AtOffset {
        AtOffset {
            moment: self,
            offset,
        }
    }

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
    /// The case it is an instance of, if the record names one.
    pub case: Option<CaseId>,
}

impl Trial {
    /// The value of a condition key for this trial: a recorded condition, or
    /// for a derived key (one of [`DerivedKey::ALL`]) its value for the
    /// trial's time read at the offset. `None` when the trial does not
    /// record the key, or the key starts with the mark and is none of the
    /// derived keys. Every lookup of a condition by its key goes through
    /// here, so a slice, a breakdown and a comparison all read the derived
    /// keys the same way.
    #[must_use]
    pub fn condition(&self, key: &ConditionKey, offset: UtcOffset) -> Option<Cow<'_, str>> {
        if key.is_derived() {
            DerivedKey::of(key).map(|derived| Cow::Owned(derived.value(self.at, offset)))
        } else {
            self.conditions
                .get(key)
                .map(|value| Cow::Borrowed(value.as_str()))
        }
    }

    /// The recorded conditions of the trial with the derived keys added,
    /// each read by [`Trial::condition`] at the offset.
    #[must_use]
    pub fn conditions_with_derived(&self, offset: UtcOffset) -> Conditions {
        let mut conditions = self.conditions.clone();
        for derived in DerivedKey::ALL {
            if let Ok(key) = ConditionKey::new(derived.name())
                && let Some(value) = self.condition(&key, offset)
            {
                let value = value.into_owned();
                conditions.insert(key, value);
            }
        }
        conditions
    }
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

/// How a trial left out by [`Records::keeping_first`] stands to the first
/// trial of its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeenAgain {
    /// Equal to the first in every field: the same trial written again.
    /// Leaving it out changes no figure.
    SameTrial,
    /// Another trial under the id of the first: its content is not read, and
    /// the records lack whatever it held.
    OtherTrial,
}

/// A trial [`Records::keeping_first`] left out, with what the caller gave
/// with it (`T`, such as where it was read) and with the first trial of its
/// id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedTrial<T> {
    /// What was given with it.
    pub at: T,
    /// What was given with the first trial of the same id.
    pub first: T,
    /// Its id.
    pub id: TrialId,
    /// How it stands to the first.
    pub seen: SeenAgain,
}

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

    /// Puts trials and judgements together, keeping the first trial of each
    /// id: a later trial of an id already taken is left out and returned, in
    /// the order given, told as the same trial again or as another trial
    /// (see [`SeenAgain`]). Each trial comes with a value of the caller's
    /// (`T`, such as where it was read), and a trial left out carries its
    /// own and that of the first trial of its id, so the two cannot be
    /// mismatched. Every judgement is kept. For a caller that would rather
    /// refuse such input whole, [`Records::new`].
    #[must_use]
    pub fn keeping_first<T: Clone>(
        trials: Vec<(Trial, T)>,
        judgements: Vec<Judgement>,
    ) -> (Self, Vec<RejectedTrial<T>>) {
        // For each id: what came with its first trial, and the place of that
        // trial among those kept.
        let mut first_of: BTreeMap<TrialId, (T, usize)> = BTreeMap::new();
        let mut kept: Vec<Trial> = Vec::with_capacity(trials.len());
        let mut rejected = Vec::new();
        for (trial, at) in trials {
            match first_of.get(&trial.id) {
                None => {
                    first_of.insert(trial.id.clone(), (at, kept.len()));
                    kept.push(trial);
                }
                Some((first, place)) => {
                    let same = kept.get(*place).is_some_and(|earlier| *earlier == trial);
                    rejected.push(RejectedTrial {
                        at,
                        first: first.clone(),
                        id: trial.id,
                        seen: if same {
                            SeenAgain::SameTrial
                        } else {
                            SeenAgain::OtherTrial
                        },
                    });
                }
            }
        }
        (
            Self {
                trials: kept,
                judgements,
            },
            rejected,
        )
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
            case: None,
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
    fn a_condition_is_recorded_or_derived_from_the_time_of_the_trial() {
        let model = ConditionKey::new("model").unwrap();
        let month = ConditionKey::new("@month").unwrap();
        // 2026-11-30T20:00:00Z.
        let mut one = trial("t1", "u1", "c", 1_796_068_800_000);
        one.conditions.insert(model.clone(), "m".to_owned());
        assert_eq!(one.condition(&model, UtcOffset::UTC).as_deref(), Some("m"));
        assert_eq!(
            one.condition(&month, UtcOffset::UTC).as_deref(),
            Some("2026-11")
        );
        let tokyo = UtcOffset::from_minutes(540).unwrap();
        assert_eq!(one.condition(&month, tokyo).as_deref(), Some("2026-12"));
        let unknown = ConditionKey::new("@year").unwrap();
        assert_eq!(one.condition(&unknown, UtcOffset::UTC), None);
        assert!(month.is_derived() && !model.is_derived());
        // The one recorded condition, and every derived key.
        let all = one.conditions_with_derived(tokyo);
        assert_eq!(all.len(), 1 + DerivedKey::ALL.len());
        let derived = |key: &str| {
            all.get(&ConditionKey::new(key).unwrap())
                .map(String::as_str)
        };
        assert_eq!(derived("@day"), Some("2026-12-01"));
        // 2026-11-30T20:00Z is 05:00 on Tuesday the 1st at +09:00.
        assert_eq!(derived("@hour"), Some("05"));
        assert_eq!(derived("@weekday"), Some("Tuesday"));
    }

    #[test]
    fn a_moment_is_written_as_rfc_3339_in_utc() {
        assert_eq!(
            Timestamp::from_millis(0).to_string(),
            "1970-01-01T00:00:00Z"
        );
        assert_eq!(
            Timestamp::from_millis(-1).to_string(),
            "1969-12-31T23:59:59.999Z"
        );
        assert_eq!(
            Timestamp::from_millis(1_796_068_800_250).to_string(),
            "2026-11-30T20:00:00.250Z"
        );
    }

    #[test]
    fn a_moment_is_written_at_an_offset_as_the_date_and_the_time_there() {
        // 2026-11-30T15:00:00Z is the start of December the 1st at +09:00.
        let start = Timestamp::from_millis(1_796_050_800_000);
        let tokyo = UtcOffset::from_minutes(9 * 60).unwrap();
        assert_eq!(start.to_string(), "2026-11-30T15:00:00Z");
        assert_eq!(
            start.at_offset(tokyo).to_string(),
            "2026-12-01T00:00:00+09:00"
        );
        // No offset is UTC, written `Z` as before.
        assert_eq!(
            start.at_offset(UtcOffset::UTC).to_string(),
            start.to_string()
        );
        // West of UTC by half an hour and more, with milliseconds: the
        // fraction stays before the offset.
        let later = Timestamp::from_millis(1_796_068_800_250);
        let west = UtcOffset::from_minutes(-(5 * 60 + 30)).unwrap();
        assert_eq!(
            later.at_offset(west).to_string(),
            "2026-11-30T14:30:00.250-05:30"
        );
        assert_eq!(
            later.at_offset(tokyo).to_string(),
            "2026-12-01T05:00:00.250+09:00"
        );
        // Across the epoch, to the day before.
        assert_eq!(
            Timestamp::from_millis(0).at_offset(west).to_string(),
            "1969-12-31T18:30:00-05:30"
        );
        // RFC 3339 has no year before 0000 or after 9999: a moment whose
        // date at the offset would be in one is written in UTC.
        let day = 86_400_000_i64;
        let first = Timestamp::from_millis(crate::domain::period::days_from_civil(0, 1, 1) * day);
        assert_eq!(first.at_offset(west).to_string(), "0000-01-01T00:00:00Z");
        assert_eq!(
            first.at_offset(tokyo).to_string(),
            "0000-01-01T09:00:00+09:00"
        );
        let last = Timestamp::from_millis(
            crate::domain::period::days_from_civil(9999, 12, 31) * day + 20 * 3_600_000,
        );
        assert_eq!(last.at_offset(tokyo).to_string(), "9999-12-31T20:00:00Z");
        assert_eq!(
            last.at_offset(west).to_string(),
            "9999-12-31T14:30:00-05:30"
        );
        // The ends of what a moment can hold do not overflow.
        assert!(
            Timestamp::from_millis(i64::MAX)
                .at_offset(tokyo)
                .to_string()
                .ends_with('Z')
        );
    }

    #[test]
    fn records_refuse_two_trials_with_one_id() {
        let twice = vec![trial("t1", "u1", "c", 1), trial("t1", "u2", "c", 2)];
        assert!(Records::new(twice, Vec::new()).is_err());
    }

    #[test]
    fn keeping_first_keeps_the_first_trial_of_an_id_and_tells_a_repeat_from_a_conflict() {
        let mut other = trial("t1", "u9", "c", 5);
        other.cost = Measure::Present(Amount::new(2.0).unwrap());
        let given = vec![
            trial("t1", "u1", "c", 1),
            trial("t2", "u2", "c", 2),
            trial("t1", "u1", "c", 1),
            other,
        ];
        let judgements = vec![
            judgement("review", "u1", true, 3),
            judgement("review", "u1", true, 3),
        ];
        // Each trial comes with its place, which a trial left out carries
        // with the place of the first trial of its id.
        let placed = given.into_iter().zip(0_usize..).collect();
        let (records, rejected) = Records::keeping_first(placed, judgements);
        let ids: Vec<&str> = records.trials().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["t1", "t2"]);
        assert_eq!(records.trials()[0].unit.as_str(), "u1");
        // Judgements are never left out, not even one written twice.
        assert_eq!(records.judgements().len(), 2);
        let id = TrialId::new("t1").unwrap();
        assert_eq!(
            rejected,
            [
                RejectedTrial {
                    at: 2,
                    first: 0,
                    id: id.clone(),
                    seen: SeenAgain::SameTrial
                },
                RejectedTrial {
                    at: 3,
                    first: 0,
                    id,
                    seen: SeenAgain::OtherTrial
                },
            ]
        );
        // Without a repeat it is `new`.
        let clean = vec![trial("t1", "u1", "c", 1), trial("t2", "u2", "c", 2)];
        let tagged = clean.iter().cloned().map(|one| (one, ())).collect();
        let (records, rejected) = Records::keeping_first(tagged, Vec::new());
        assert!(rejected.is_empty());
        assert_eq!(records, Records::new(clean, Vec::new()).unwrap());
    }

    #[test]
    fn a_case_is_a_checked_text() {
        assert!(CaseId::new("").is_err());
        assert_eq!(CaseId::new("task-9").unwrap().as_str(), "task-9");
        assert_eq!(trial("t1", "u1", "c", 1).case, None);
    }
}
