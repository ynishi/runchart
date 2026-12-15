//! Analyses: the one place a computation is plugged in.
//!
//! An analysis is a type with its parameters as fields. It reads one of five
//! input shapes and always answers with a [`Finding`]:
//!
//! ```text
//! definitions:  method = "bayes", prior = { mean = 0.8, strength = 5 }
//!                    │
//!                    ▼  build(name, parameters)       METHODS: name -> constructor
//!               Analysis (parameters checked: one that exists can run)
//!                    │
//!   ┌──────────────┬─┴────────────┬─────────────────┬────────────────┐
//!   ▼              ▼              ▼                 ▼                ▼
//! RateAnalysis  ValueAnalysis  GroupAnalysis     FactorAnalysis   LensAnalysis
//! a series of   a series of    two groups of     the units of a   two lenses
//! verdicts,     values, with   one rate, with    rate with their  over the units
//! with each     the units'     values and each   factors          each judged
//! unit's rounds conditions     unit's latest
//!                              trial
//!   └──────────────┴──────────────┴─────────────────┴────────────────┘
//!                    ▼
//!                 Finding: method, evidence, labelled figures, parts,
//!                          an optional conclusion in words
//! ```
//!
//! An input carries what any method of its shape may read, so a method that
//! needs more of the records extends the input of its shape once, and every
//! method of the shape gets it: the rounds of each unit in [`RateInput`],
//! the latest trial of each unit (its case) in [`ComparedGroup`].
//!
//! Adding an analysis: one file in this directory with the type, its
//! `build` function and its [`Method`] (made with `Method::new`), and one
//! line in [`METHODS`]. Nothing in `app` and nothing in the views changes: a
//! use case runs whatever the definitions hold, and a view prints a
//! [`Finding`] without knowing its method. The definitions file reserves the
//! keys `metric`, `experiment` and `method` of an `[[analysis]]` for the
//! target and the method's name, so a method cannot use them as parameters.
//! A lens analysis has no target in the definitions file: the command
//! `agree` names its two lenses.
//!
//! Invariants:
//!
//! - the public route to an [`Analysis`] from a method name and parameters is
//!   [`build`], which checks every parameter and refuses a parameter the
//!   method does not read; the build of a [`Method`] is private, so no caller
//!   skips that check. The variants of [`Analysis`] are public so that a
//!   caller can run an analysis;
//! - a [`Finding`] without enough evidence carries no conclusion
//!   ([`Finding::with_conclusion`] refuses it); evidence that is not
//!   representative ([`Evidence::Unrepresentative`]: the units the figures
//!   rest on leave out units in a way that can change the answer) is not
//!   enough;
//! - an analysis is a pure function of its input and its parameters. One that
//!   draws random numbers takes its seed as a parameter and makes its own
//!   [`random::Generator`], so the same records give the same figures;
//! - [`METHODS`] is the only list of the methods.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use super::estimate::Baseline;
use super::fact::{Amount, Conditions, Lens, Timestamp, Trial, UnitId, Verdict};
use super::metric::{JudgedByBoth, MetricId, MetricKind, Rounds, Series};
use super::period::UtcOffset;

pub mod agreement;
pub mod bayes;
pub mod breakdown;
pub mod classic;
pub mod decision;
pub mod logit;
pub mod paired;
pub mod random;
pub mod resample;
pub mod rounds;
pub mod special;
pub mod window;

// ---------------------------------------------------------------- the result

/// What a number is, so that a view can print it without knowing the method.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    /// A proportion between 0 and 1, such as a rate.
    Proportion,
    /// A probability between 0 and 1.
    Probability,
    /// A plain number: a statistic of a method (a CUSUM statistic, a kappa,
    /// a parameter of a prior), not a value of a metric.
    Number,
    /// A value of a metric, in the unit it is measured in (a cost, a time, a
    /// count of tokens): a median, a mean, a sum, a limit of such values.
    /// It is what a reader sets beside the values `report` prints, and it is
    /// printed by the same rule ([`Unit::decimals_of`]).
    Amount,
    /// A difference of two proportions, in percentage points.
    Points,
    /// A relative change, in percent.
    Percent,
    /// A ratio of two quantities.
    Ratio,
}

impl Unit {
    /// The decimals a number of this unit is printed with: the one place
    /// they are written. A view prints with them, and a method that needs
    /// to know whether two numbers print alike asks here. A ratio that would
    /// print as 1 and is not takes more (the view says how), an amount
    /// that rounds to less than 0.1 takes more ([`Unit::decimals_of`]), and
    /// a probability they would print as 0 or as 1 is printed as a bound
    /// ([`probability_text`]).
    #[must_use]
    pub const fn decimals(self) -> usize {
        match self {
            Self::Proportion | Self::Number | Self::Ratio => 3,
            Self::Amount => AMOUNT_FIGURES,
            Self::Probability => 4,
            Self::Points | Self::Percent => 1,
        }
    }

    /// The decimals this number of this unit is printed with:
    /// [`Unit::decimals`], and for an amount that rounds to less than 0.1 as
    /// many decimals as show [`AMOUNT_FIGURES`] significant figures (never
    /// more than [`MAX_AMOUNT_DECIMALS`]), so that two small values that
    /// differ do not both print as `0.000`. An amount of 0 keeps
    /// [`Unit::decimals`]. A ratio has [`Unit::decimals`] here; the view
    /// gives one near 1 more, as it says.
    ///
    /// The decimals of a small amount are read from the value rounded to its
    /// significant figures (its exponent in the form `d.dde-n`), so a value
    /// just under a power of ten prints with three figures like the others
    /// (`0.09996` as `0.100`).
    #[must_use]
    pub fn decimals_of(self, value: f64) -> usize {
        if self != Self::Amount {
            return self.decimals();
        }
        let rounded = format!("{:.*e}", AMOUNT_FIGURES - 1, value.abs());
        let exponent = rounded
            .rsplit_once('e')
            .and_then(|(_, exponent)| exponent.parse::<i32>().ok())
            .unwrap_or(0);
        if exponent >= -1 {
            AMOUNT_FIGURES
        } else {
            let leading = usize::try_from(exponent.unsigned_abs()).unwrap_or(MAX_AMOUNT_DECIMALS);
            (leading + AMOUNT_FIGURES - 1).min(MAX_AMOUNT_DECIMALS)
        }
    }
}

/// A probability as text: the decimals of [`Unit::Probability`], unless
/// they print it as 0 or as 1; then the bound those decimals give,
/// `< 0.0001` or `> 0.9999`. The one place a probability is written as
/// text: a view prints a figure of the unit through here, and a method that
/// names a probability in its words does too.
///
/// A probability worked out as exactly 0 or 1 is printed as the bound as
/// well. The tail of a test or of a posterior is never nothing, and one
/// below what a number can hold is worked out as 0 (or its complement as
/// 1); a share of draws that is 0 or 1 says what the draws showed, not that
/// the thing is impossible or certain. The bound is true of each of these,
/// and of a probability that is exactly 1, where `1.0000` would claim more
/// than most of them can.
#[must_use]
pub fn probability_text(value: f64) -> String {
    let decimals = Unit::Probability.decimals();
    let plain = format!("{value:.decimals$}");
    // The smallest number the decimals show, and the largest below 1.
    let step = 10f64.powi(-i32::try_from(decimals).unwrap_or(i32::MAX));
    if plain == format!("{:.decimals$}", 0.0) {
        format!("< {step:.decimals$}")
    } else if plain == format!("{:.decimals$}", 1.0) {
        format!("> {:.decimals$}", 1.0 - step)
    } else {
        plain
    }
}

/// The decimals a value of a metric is printed with at or above 0.1, and
/// the significant figures it keeps below.
pub const AMOUNT_FIGURES: usize = 3;

/// The most decimals a small value of a metric is printed with.
pub const MAX_AMOUNT_DECIMALS: usize = 12;

/// One figure of a finding.
#[derive(Debug, Clone, PartialEq)]
pub enum Quantity {
    /// How many.
    Count(u64),
    /// `part` out of `whole`.
    Fraction {
        /// The part.
        part: u64,
        /// The whole.
        whole: u64,
    },
    /// A number of a unit.
    Scalar {
        /// The number.
        value: f64,
        /// What it is.
        unit: Unit,
    },
    /// An interval of a unit, with the level it was built at (0.95 for 95%).
    Interval {
        /// The lower end.
        lower: f64,
        /// The upper end.
        upper: f64,
        /// The level.
        level: f64,
        /// What the ends are.
        unit: Unit,
    },
    /// A point of the series.
    Point {
        /// Its number among the points looked at, from 1.
        number: usize,
        /// The unit of work.
        unit: UnitId,
        /// Its moment.
        at: Timestamp,
    },
    /// Words: a name, a list of names.
    Text(String),
    /// The figure has no value, and why.
    Missing(String),
}

impl Quantity {
    /// A number of a unit.
    #[must_use]
    pub fn scalar(value: f64, unit: Unit) -> Self {
        Self::Scalar { value, unit }
    }

    /// A 95% interval of a unit.
    #[must_use]
    pub fn interval95(lower: f64, upper: f64, unit: Unit) -> Self {
        Self::Interval {
            lower,
            upper,
            level: 0.95,
            unit,
        }
    }
}

/// A figure with its label. The label is part of the output's contract: a
/// method names its labels in its module doc and keeps them.
#[derive(Debug, Clone, PartialEq)]
pub struct Labelled {
    /// The label, lower case words separated by spaces.
    pub label: String,
    /// The figure.
    pub quantity: Quantity,
}

/// A group of figures under one heading: one group of a comparison, one value
/// of a factor, one variable of a regression.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The heading.
    pub heading: String,
    /// The figures.
    pub figures: Vec<Labelled>,
}

/// Whether the data was enough for the method to conclude.
#[derive(Debug, Clone, PartialEq)]
pub enum Evidence {
    /// Enough.
    Enough,
    /// Fewer observations than the method needs. Figures may still be given.
    TooFew {
        /// The observations there are.
        have: u64,
        /// The observations needed.
        need: u64,
    },
    /// The method could not run on this data, and why.
    Unavailable(String),
    /// The method ran, and the units its figures rest on leave out units in
    /// a way that can change the answer (every bad unit of a group, or a
    /// shift of a group's rate past a declared margin), and why. The figures
    /// are given; there is no conclusion.
    Unrepresentative(String),
}

/// What a method concludes, in words, with a stable code for other tools.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conclusion {
    /// A stable code, lower case with underscores, such as `adopt`.
    pub code: &'static str,
    /// The conclusion in words.
    pub words: String,
}

/// A conclusion was given to a finding without enough evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoEvidence;

impl fmt::Display for NoEvidence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a finding without enough evidence carries no conclusion")
    }
}

impl std::error::Error for NoEvidence {}

/// The answer of an analysis.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    method: &'static str,
    evidence: Evidence,
    figures: Vec<Labelled>,
    parts: Vec<Part>,
    conclusion: Option<Conclusion>,
    notes: Vec<String>,
}

impl Finding {
    /// A finding of a method, with the evidence it rests on and no figure yet.
    #[must_use]
    pub fn new(method: &'static str, evidence: Evidence) -> Self {
        Self {
            method,
            evidence,
            figures: Vec::new(),
            parts: Vec::new(),
            conclusion: None,
            notes: Vec::new(),
        }
    }

    /// A finding of a method that could not run, and why.
    #[must_use]
    pub fn unavailable(method: &'static str, why: impl Into<String>) -> Self {
        Self::new(method, Evidence::Unavailable(why.into()))
    }

    /// This finding with one more figure.
    #[must_use]
    pub fn figure(mut self, label: impl Into<String>, quantity: Quantity) -> Self {
        self.figures.push(Labelled {
            label: label.into(),
            quantity,
        });
        self
    }

    /// This finding with one more part.
    #[must_use]
    pub fn part(mut self, part: Part) -> Self {
        self.parts.push(part);
        self
    }

    /// This finding with one more note: a caveat a reader needs with the
    /// figures, such as "the prior is an assumption, not a measurement".
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// This finding with its conclusion.
    ///
    /// # Errors
    ///
    /// The evidence is not [`Evidence::Enough`].
    pub fn with_conclusion(
        mut self,
        code: &'static str,
        words: impl Into<String>,
    ) -> Result<Self, NoEvidence> {
        if self.evidence != Evidence::Enough {
            return Err(NoEvidence);
        }
        self.conclusion = Some(Conclusion {
            code,
            words: words.into(),
        });
        Ok(self)
    }

    /// The name of the method that gave it.
    #[must_use]
    pub fn method(&self) -> &'static str {
        self.method
    }

    /// The evidence it rests on.
    #[must_use]
    pub fn evidence(&self) -> &Evidence {
        &self.evidence
    }

    /// The figures, in the order the method gives them.
    #[must_use]
    pub fn figures(&self) -> &[Labelled] {
        &self.figures
    }

    /// The parts, in the order the method gives them.
    #[must_use]
    pub fn parts(&self) -> &[Part] {
        &self.parts
    }

    /// The conclusion; `None` when the method concludes nothing or the
    /// evidence was not enough.
    #[must_use]
    pub fn conclusion(&self) -> Option<&Conclusion> {
        self.conclusion.as_ref()
    }

    /// The notes.
    #[must_use]
    pub fn notes(&self) -> &[String] {
        &self.notes
    }
}

/// The note of a finding on groups split after the fact.
pub(super) const AFTER_THE_FACT: &str =
    "the groups were split after the fact: a difference here says nothing about cause";
/// A figure with its label.
pub(super) fn labelled(label: impl Into<String>, quantity: Quantity) -> Labelled {
    Labelled {
        label: label.into(),
        quantity,
    }
}

// ---------------------------------------------------------------- the inputs

pub use super::fact::{Reason, ValueName};

/// What a rate analysis reads.
#[derive(Debug, Clone, Copy)]
pub struct RateInput<'a> {
    /// The series: one verdict a unit, in order of time.
    pub series: &'a Series<Verdict>,
    /// The baseline of the metric.
    pub baseline: Baseline,
    /// For each unit the lens judged, how many judgements it took to the
    /// first good one ([`Rounds`]); a unit the lens did not judge is not in
    /// it. A method that reads no rounds ignores it.
    pub rounds: &'a BTreeMap<UnitId, Rounds>,
}

/// What a value analysis reads.
#[derive(Debug, Clone, Copy)]
pub struct ValueInput<'a> {
    /// The series: one value a unit, in order of time.
    pub series: &'a Series<Amount>,
    /// The conditions of each unit the metric selects, with the keys
    /// derived from its time: what a breakdown of the value splits by. A
    /// method that reads no condition ignores it.
    pub conditions: &'a BTreeMap<UnitId, Conditions>,
}

/// One group of a comparison.
#[derive(Debug, Clone)]
pub struct ComparedGroup<'a> {
    /// The value of the condition in this group.
    pub name: &'a str,
    /// The group's series of the rate compared.
    pub rate: &'a Series<Verdict>,
    /// The group's series of each value metric the analysis asked for
    /// ([`GroupAnalysis::values`]).
    pub values: BTreeMap<&'a MetricId, &'a Series<Amount>>,
    /// The latest trial of each unit of the group the rate selects, as the
    /// slice decides it: the trial the unit's case is read at. A method that
    /// reads no trial ignores it.
    pub latest: BTreeMap<&'a UnitId, &'a Trial>,
}

/// What a group analysis reads: two groups of one rate.
#[derive(Debug, Clone)]
pub struct GroupInput<'a> {
    /// The reference group.
    pub reference: ComparedGroup<'a>,
    /// The other group.
    pub other: ComparedGroup<'a>,
    /// Whether the groups were assigned by an experiment declared before the
    /// work. Groups split after the fact say nothing about cause, and an
    /// analysis gives no conclusion that reads as one for them.
    pub assigned: bool,
}

/// One unit of a rate, with what may explain its verdict.
#[derive(Debug, Clone, PartialEq)]
pub struct FactorUnit {
    /// The unit.
    pub unit: UnitId,
    /// The moment of its standing judgement.
    pub at: Timestamp,
    /// Its verdict.
    pub verdict: Verdict,
    /// The reason of a bad verdict, when the judgement gives one.
    pub reason: Option<Reason>,
    /// The conditions of the unit's latest trial, with the keys derived
    /// from its time (`@day`, `@week`, `@month`, `@hour`, `@weekday`).
    pub conditions: Conditions,
    /// The measured values of the unit: the sum over its trials of each
    /// named value, with `cost` and `duration` under those names. A value
    /// absent in one of its trials is not in the map.
    pub values: BTreeMap<ValueName, f64>,
}

/// What a factor analysis reads: the units of a rate, in order of time.
#[derive(Debug, Clone, Copy)]
pub struct FactorInput<'a> {
    /// The units.
    pub units: &'a [FactorUnit],
    /// The baseline of the metric.
    pub baseline: Baseline,
}

/// What a lens analysis reads: two lenses over the units of one slice.
#[derive(Debug, Clone, Copy)]
pub struct LensInput<'a> {
    /// The first lens.
    pub first: &'a Lens,
    /// The second lens.
    pub second: &'a Lens,
    /// The verdicts of the units both lenses judged and the counts of the
    /// units only one judged, as [`judged_by_both`](super::metric::judged_by_both)
    /// decides them (the last judgement of each lens stands).
    pub judged: &'a JudgedByBoth,
}

// ---------------------------------------------------------------- the traits

/// An analysis of a series of verdicts.
pub trait RateAnalysis: fmt::Debug + Send + Sync {
    /// Runs it.
    fn analyse(&self, input: &RateInput<'_>) -> Finding;
}

/// An analysis of a series of values.
pub trait ValueAnalysis: fmt::Debug + Send + Sync {
    /// Runs it.
    fn analyse(&self, input: &ValueInput<'_>) -> Finding;
}

/// An analysis of two groups of one rate.
pub trait GroupAnalysis: fmt::Debug + Send + Sync {
    /// The value metrics it reads beside the rate; none by default.
    fn values(&self) -> Vec<MetricId> {
        Vec::new()
    }

    /// Runs it.
    fn analyse(&self, input: &GroupInput<'_>) -> Finding;
}

/// An analysis of the units of a rate with their factors.
pub trait FactorAnalysis: fmt::Debug + Send + Sync {
    /// Runs it.
    fn analyse(&self, input: &FactorInput<'_>) -> Finding;
}

/// An analysis of two lenses over the units both judged.
pub trait LensAnalysis: fmt::Debug + Send + Sync {
    /// Runs it.
    fn analyse(&self, input: &LensInput<'_>) -> Finding;
}

/// The input shape of an analysis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// A series of verdicts: the target is a rate metric.
    Rate,
    /// A series of values: the target is a value metric.
    Value,
    /// Two groups: the target is an experiment, or a split given by hand.
    Groups,
    /// Units with factors: the target is a rate metric.
    Factors,
    /// Two lenses over the units both judged: the target is two lenses, given
    /// to the command `agree`.
    Lenses,
}

impl Shape {
    /// Whether a metric of this kind is a target of this shape: a rate or
    /// factor analysis takes a rate metric, a value analysis a value metric,
    /// and a group analysis and a lens analysis no metric (the groups come
    /// from an experiment or a split, the lenses are named). This is the one
    /// place a shape is paired with a metric kind.
    #[must_use]
    pub fn fits(self, kind: &MetricKind) -> bool {
        match (self, kind) {
            (Self::Rate | Self::Factors, MetricKind::Rate { .. })
            | (Self::Value, MetricKind::Value { .. }) => true,
            (Self::Rate | Self::Factors, MetricKind::Value { .. })
            | (Self::Value, MetricKind::Rate { .. })
            | (Self::Groups | Self::Lenses, _) => false,
        }
    }
}

impl fmt::Display for Shape {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Rate => "a rate metric",
            Self::Value => "a value metric",
            Self::Groups => "two groups of a rate metric",
            Self::Factors => "a rate metric with its factors",
            Self::Lenses => "two lenses over the units both judged",
        })
    }
}

/// An analysis, ready to run.
#[derive(Debug, Clone)]
pub enum Analysis {
    /// Of a series of verdicts.
    Rate(Arc<dyn RateAnalysis>),
    /// Of a series of values.
    Value(Arc<dyn ValueAnalysis>),
    /// Of two groups.
    Groups(Arc<dyn GroupAnalysis>),
    /// Of units with factors.
    Factors(Arc<dyn FactorAnalysis>),
    /// Of two lenses.
    Lenses(Arc<dyn LensAnalysis>),
}

impl Analysis {
    /// The input shape it reads.
    #[must_use]
    pub fn shape(&self) -> Shape {
        match self {
            Self::Rate(_) => Shape::Rate,
            Self::Value(_) => Shape::Value,
            Self::Groups(_) => Shape::Groups,
            Self::Factors(_) => Shape::Factors,
            Self::Lenses(_) => Shape::Lenses,
        }
    }
}

// ------------------------------------------------------------ the parameters

/// A parameter as the definitions give it. No file format is named here: an
/// adapter turns its own values into these.
#[derive(Debug, Clone, PartialEq)]
pub enum Param {
    /// A number.
    Number(f64),
    /// Text.
    Text(String),
    /// True or false.
    Flag(bool),
    /// A list.
    List(Vec<Param>),
    /// A table of named parameters.
    Table(BTreeMap<String, Param>),
    /// A moment or a date.
    Moment(Moment),
}

/// A moment as a parameter gives it: one instant, or a date, which stands
/// for the start of that day at the offset the records are read at. The date
/// is kept as a date because the offset is not known when the definitions
/// are read: it comes with the slice ([`Moment::at`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    /// One instant.
    At(Timestamp),
    /// The start of a day, counted from 1970-01-01.
    StartOf(i64),
}

impl Moment {
    /// The instant: of a date, the start of that day at the offset, as
    /// `--since` and `--until` read a date.
    #[must_use]
    pub fn at(self, offset: UtcOffset) -> Timestamp {
        match self {
            Self::At(at) => at,
            Self::StartOf(days) => offset.start_of_day(days),
        }
    }
}

/// What is wrong with the parameters of a method. Each is fixed in the
/// definitions.
#[derive(Debug, Clone, PartialEq)]
pub enum ParamError {
    /// No method of that name; the names there are follow.
    UnknownMethod {
        /// The name given.
        method: String,
        /// The names of [`METHODS`].
        known: Vec<&'static str>,
    },
    /// The method does not read this key.
    UnknownKey {
        /// The method.
        method: String,
        /// The key.
        key: String,
    },
    /// The method needs this key.
    Missing {
        /// The method.
        method: String,
        /// The key.
        key: String,
    },
    /// The key holds a value of another kind, or one outside what the method
    /// takes.
    Invalid {
        /// The method.
        method: String,
        /// The key.
        key: String,
        /// What the method takes there.
        expected: String,
    },
}

impl fmt::Display for ParamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownMethod { method, known } => write!(
                f,
                "no method named {method:?}; the methods are {}",
                known.join(", ")
            ),
            Self::UnknownKey { method, key } => {
                write!(f, "the method {method} does not read the key {key:?}")
            }
            Self::Missing { method, key } => {
                write!(f, "the method {method} needs the key {key:?}")
            }
            Self::Invalid {
                method,
                key,
                expected,
            } => write!(f, "the method {method} takes {expected} under {key:?}"),
        }
    }
}

impl std::error::Error for ParamError {}

/// The parameters given to one method. A constructor takes the keys it reads;
/// [`build`] then refuses any key left, so a mistyped key is never ignored.
#[derive(Debug, Clone, PartialEq)]
pub struct Params {
    method: String,
    given: BTreeMap<String, Param>,
}

impl Params {
    /// The parameters given to a method.
    #[must_use]
    pub fn new(method: impl Into<String>, given: BTreeMap<String, Param>) -> Self {
        Self {
            method: method.into(),
            given,
        }
    }

    /// The name of the method, with where in its parameters these are for a
    /// table inside them, such as `logit (variables[2])`.
    #[must_use]
    pub fn method(&self) -> &str {
        &self.method
    }

    /// An error about a key of this method: the value is not what the method
    /// takes there.
    #[must_use]
    pub fn invalid(&self, key: &str, expected: impl Into<String>) -> ParamError {
        ParamError::Invalid {
            method: self.method.clone(),
            key: key.to_owned(),
            expected: expected.into(),
        }
    }

    /// An error about a key of this method: the method needs it.
    #[must_use]
    pub fn missing(&self, key: &str) -> ParamError {
        ParamError::Missing {
            method: self.method.clone(),
            key: key.to_owned(),
        }
    }

    /// Whether a key is given and not taken yet.
    #[must_use]
    pub fn has(&self, key: &str) -> bool {
        self.given.contains_key(key)
    }

    /// Takes the value under a key, whatever it is.
    pub fn take(&mut self, key: &str) -> Option<Param> {
        self.given.remove(key)
    }

    /// Takes a number.
    ///
    /// # Errors
    ///
    /// The key holds something else, or a number that is not finite.
    pub fn number(&mut self, key: &str) -> Result<Option<f64>, ParamError> {
        match self.take(key) {
            None => Ok(None),
            Some(Param::Number(value)) if value.is_finite() => Ok(Some(value)),
            Some(_) => Err(self.invalid(key, "a number")),
        }
    }

    /// Takes a number, or the default when the key is not given.
    ///
    /// # Errors
    ///
    /// As [`Params::number`].
    pub fn number_or(&mut self, key: &str, default: f64) -> Result<f64, ParamError> {
        Ok(self.number(key)?.unwrap_or(default))
    }

    /// Takes a whole number of at least `least`.
    ///
    /// # Errors
    ///
    /// The key holds something else.
    pub fn whole(&mut self, key: &str, least: u64) -> Result<Option<u64>, ParamError> {
        const MOST: f64 = 9_007_199_254_740_992.0; // 2^53: every whole f64 below is exact
        match self.number(key)? {
            None => Ok(None),
            Some(value) if value.fract() == 0.0 && value >= least as f64 && value < MOST => {
                Ok(Some(value as u64))
            }
            Some(_) => Err(self.invalid(key, format!("a whole number of at least {least}"))),
        }
    }

    /// Takes a whole number of at least `least`, or the default.
    ///
    /// # Errors
    ///
    /// As [`Params::whole`].
    pub fn whole_or(&mut self, key: &str, least: u64, default: u64) -> Result<u64, ParamError> {
        Ok(self.whole(key, least)?.unwrap_or(default))
    }

    /// Takes text.
    ///
    /// # Errors
    ///
    /// The key holds something else.
    pub fn text(&mut self, key: &str) -> Result<Option<String>, ParamError> {
        match self.take(key) {
            None => Ok(None),
            Some(Param::Text(text)) => Ok(Some(text)),
            Some(_) => Err(self.invalid(key, "text")),
        }
    }

    /// Takes a moment or a date.
    ///
    /// # Errors
    ///
    /// The key holds something else: text in quotes is text, not a moment.
    pub fn moment(&mut self, key: &str) -> Result<Option<Moment>, ParamError> {
        match self.take(key) {
            None => Ok(None),
            Some(Param::Moment(moment)) => Ok(Some(moment)),
            Some(_) => Err(self.invalid(
                key,
                "a date (2026-12-01) or a moment with an offset (2026-12-01T09:00:00+09:00), without quotes",
            )),
        }
    }

    /// Takes a flag, or the default.
    ///
    /// # Errors
    ///
    /// The key holds something else.
    pub fn flag_or(&mut self, key: &str, default: bool) -> Result<bool, ParamError> {
        match self.take(key) {
            None => Ok(default),
            Some(Param::Flag(flag)) => Ok(flag),
            Some(_) => Err(self.invalid(key, "true or false")),
        }
    }

    /// Takes a list.
    ///
    /// # Errors
    ///
    /// The key holds something else.
    pub fn list(&mut self, key: &str) -> Result<Option<Vec<Param>>, ParamError> {
        match self.take(key) {
            None => Ok(None),
            Some(Param::List(list)) => Ok(Some(list)),
            Some(_) => Err(self.invalid(key, "a list")),
        }
    }

    /// Takes a table, as parameters of the same method: the keys left in it
    /// are refused by [`Params::finish`] of the table.
    ///
    /// # Errors
    ///
    /// The key holds something else.
    pub fn table(&mut self, key: &str) -> Result<Option<Params>, ParamError> {
        match self.take(key) {
            None => Ok(None),
            Some(Param::Table(table)) => {
                Ok(Some(Params::new(format!("{} ({key})", self.method), table)))
            }
            Some(_) => Err(self.invalid(key, "a table")),
        }
    }

    /// Takes a list of tables, each as parameters of the same method named
    /// `{method} ({key}[{i}])` with `i` from 1: the keys left in one are
    /// refused by [`Params::finish`] of that table.
    ///
    /// # Errors
    ///
    /// The key holds something else than a list, or an item of the list is
    /// not a table.
    pub fn tables(&mut self, key: &str) -> Result<Option<Vec<Params>>, ParamError> {
        let Some(items) = self.list(key)? else {
            return Ok(None);
        };
        items
            .into_iter()
            .enumerate()
            .map(|(index, item)| match item {
                Param::Table(table) => Ok(Params::new(
                    format!("{} ({key}[{}])", self.method, index + 1),
                    table,
                )),
                _ => Err(self.invalid(key, "a list of tables")),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some)
    }

    /// Ends the reading.
    ///
    /// # Errors
    ///
    /// A key was given that the method did not take.
    pub fn finish(self) -> Result<(), ParamError> {
        match self.given.into_keys().next() {
            None => Ok(()),
            Some(key) => Err(ParamError::UnknownKey {
                method: self.method,
                key,
            }),
        }
    }
}

// -------------------------------------------------------------- the registry

/// A method: its name in the definitions and how it is built. The build is
/// private: [`build`] is the one way to run it, so the keys left over are
/// always refused.
#[derive(Debug, Clone, Copy)]
pub struct Method {
    /// The name the definitions use (`method = "..."`).
    pub name: &'static str,
    /// What it answers, in one line; shown by the command's list of methods.
    pub summary: &'static str,
    /// The input shape it reads.
    pub shape: Shape,
    /// Builds it from its parameters, taking every key it reads.
    build: fn(&mut Params) -> Result<Analysis, ParamError>,
}

impl Method {
    /// A method of a module of this directory.
    pub(super) const fn new(
        name: &'static str,
        summary: &'static str,
        shape: Shape,
        build: fn(&mut Params) -> Result<Analysis, ParamError>,
    ) -> Self {
        Self {
            name,
            summary,
            shape,
            build,
        }
    }
}

/// Every method. The parameters of each are in its module's doc.
pub const METHODS: &[Method] = &[
    classic::WILSON,
    classic::SUMMARY,
    classic::CUSUM,
    classic::XMR,
    classic::NEWCOMBE,
    window::WINDOW_COMPARE,
    window::WINDOW_RULE,
    window::VALUE_WINDOW_COMPARE,
    window::VALUE_WINDOW_RULE,
    bayes::BAYES,
    breakdown::BY_FACTOR,
    breakdown::VALUE_BY_FACTOR,
    breakdown::BY_REASON,
    resample::POSTERIOR_DIFFERENCE,
    resample::BOOTSTRAP_CHANGE,
    decision::UTILITY,
    logit::LOGIT,
    paired::PAIRED,
    agreement::AGREEMENT,
    rounds::ROUNDS,
    rounds::DISTRIBUTION,
];

/// Builds the analysis of a method name from the parameters given.
///
/// # Errors
///
/// No method has the name, or a parameter is missing, of the wrong kind,
/// outside what the method takes, or not read by the method.
pub fn build(name: &str, given: BTreeMap<String, Param>) -> Result<Analysis, ParamError> {
    let method = METHODS
        .iter()
        .find(|method| method.name == name)
        .ok_or_else(|| ParamError::UnknownMethod {
            method: name.to_owned(),
            known: METHODS.iter().map(|method| method.name).collect(),
        })?;
    let mut params = Params::new(name, given);
    let analysis = (method.build)(&mut params)?;
    params.finish()?;
    Ok(analysis)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_finding_without_enough_evidence_takes_no_conclusion() {
        let few = Finding::new("wilson", Evidence::TooFew { have: 3, need: 10 });
        assert_eq!(few.with_conclusion("below", "below"), Err(NoEvidence));
        let enough = Finding::new("wilson", Evidence::Enough)
            .with_conclusion("below", "below the baseline")
            .unwrap();
        assert_eq!(enough.conclusion().map(|c| c.code), Some("below"));
    }

    #[test]
    fn a_small_amount_takes_the_decimals_that_show_three_figures() {
        for (value, decimals) in [
            (0.0, 3),
            (0.1, 3),
            (137_998.0, 3),
            (-2.5, 3),
            (0.05, 4),
            (0.004, 5),
            (0.0004, 6),
            (-0.004, 5),
            // Just under a power of ten: read after rounding.
            (0.09996, 3),
            (0.009_999_6, 4),
            // Never more than the most.
            (1e-14, MAX_AMOUNT_DECIMALS),
        ] {
            assert_eq!(Unit::Amount.decimals_of(value), decimals, "{value}");
        }
        // Every other unit has its decimals whatever the number.
        for unit in [
            Unit::Proportion,
            Unit::Probability,
            Unit::Number,
            Unit::Points,
            Unit::Percent,
            Unit::Ratio,
        ] {
            assert_eq!(unit.decimals_of(0.0004), unit.decimals(), "{unit:?}");
        }
        assert_eq!(Unit::Amount.decimals(), AMOUNT_FIGURES);
    }

    #[test]
    fn the_names_of_the_methods_are_distinct() {
        let mut names: Vec<_> = METHODS.iter().map(|method| method.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before);
    }

    #[test]
    fn an_unknown_method_is_refused_with_the_names_there_are() {
        let error = build("no-such", BTreeMap::new()).unwrap_err();
        assert!(matches!(error, ParamError::UnknownMethod { ref known, .. } if !known.is_empty()));
    }

    #[test]
    fn a_key_the_method_does_not_read_is_refused() {
        let given = BTreeMap::from([("typo".to_owned(), Param::Number(1.0))]);
        let error = build("wilson", given).unwrap_err();
        assert!(matches!(error, ParamError::UnknownKey { ref key, .. } if key == "typo"));
    }

    #[test]
    fn a_list_of_tables_is_named_by_its_place_and_refuses_another_item() {
        let one = Param::Table(BTreeMap::from([("n".to_owned(), Param::Number(1.0))]));
        let list = Param::List(vec![one.clone(), one]);
        let mut params = Params::new("m", BTreeMap::from([("items".to_owned(), list)]));
        let tables = params.tables("items").unwrap().unwrap();
        let names: Vec<&str> = tables.iter().map(Params::method).collect();
        assert_eq!(names, ["m (items[1])", "m (items[2])"]);
        let mixed = Param::List(vec![Param::Number(1.0)]);
        let mut params = Params::new("m", BTreeMap::from([("items".to_owned(), mixed)]));
        assert!(matches!(
            params.tables("items"),
            Err(ParamError::Invalid { ref key, .. }) if key == "items"
        ));
        assert_eq!(Params::new("m", BTreeMap::new()).tables("items"), Ok(None));
    }

    #[test]
    fn every_method_builds_the_shape_it_declares_or_names_what_it_needs() {
        for method in METHODS {
            match build(method.name, BTreeMap::new()) {
                Ok(analysis) => assert_eq!(analysis.shape(), method.shape, "{}", method.name),
                Err(ParamError::Missing { .. }) => {}
                Err(other) => panic!("{}: {other}", method.name),
            }
        }
    }

    #[test]
    fn a_probability_its_decimals_would_print_as_0_or_1_is_a_bound() {
        for (value, text) in [
            (0.0312, "0.0312"),
            (0.000_05, "0.0001"),
            (0.999_949, "0.9999"),
            (0.000_000_03, "< 0.0001"),
            (0.0, "< 0.0001"),
            (0.999_96, "> 0.9999"),
            (1.0, "> 0.9999"),
        ] {
            assert_eq!(probability_text(value), text, "{value}");
        }
        // The two-sided p value of a normal statistic 40 standard errors
        // from 0 is worked out as exactly 0: it is printed as the bound,
        // not as `0.0000`.
        let far = special::normal_cdf(-40.0).map(|tail| 2.0 * tail);
        assert_eq!(far, Some(0.0));
        assert_eq!(probability_text(far.unwrap()), "< 0.0001");
        // At 0 standard errors it is 1, printed as the bound on that side.
        let none = special::normal_cdf(0.0).map(|tail| (2.0 * tail).min(1.0));
        assert_eq!(none.map(probability_text).as_deref(), Some("> 0.9999"));
    }
}
