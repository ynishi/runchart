//! Control charts: whether a series is in control, or shows a signal.
//!
//! ```text
//! series ──(reference period)──► reference points │ points looked at
//!                                      │                   │
//!                         limits, fixed from here          ▼
//!                                      └──────────► in control / a signal
//! ```
//!
//! Invariants:
//!
//! - the limits come from the declared [`ReferencePeriod`] and do not move
//!   with new points; taking a new reference is a change of the definition;
//! - a chart always has a state, and "in control" is a state of its own: the
//!   absence of a signal is said, not left out;
//! - a signal on a rate ([`RateState::Signal`]) and a signal on a value
//!   ([`ValueState::LookAt`]) are different variants, so no reader can treat
//!   them as equally strong;
//! - a chart goes on after a signal. The state of a chart names its first
//!   signal, and its [`Signals`] give how many signals there were over all
//!   the points looked at, the latest one, the state at the end of the
//!   series, and the list of every signal (its length is the count);
//! - signals close to each other are read as [`Episode`]s by [`episodes`]:
//!   two signals that follow each other are in one episode when fewer than
//!   a declared number of points looked at lie between them
//!   ([`DEFAULT_EPISODE_GAP`] when none is declared).
//!
//! # Going on after a signal
//!
//! ```text
//! points looked at ──► signal? ──yes──► counted; CUSUM: statistic back to 0
//!        │                │                      XmR: a run counts once
//!        │                no
//!        ▼                ▼
//!   first signal     latest signal, count     state at the end: the last point
//! ```
//!
//! For the Bernoulli CUSUM the statistic is set back to 0 after each signal
//! and the chart continues. A CUSUM restarted in a sustained shift keeps
//! signalling: the shift is still there, so the statistic climbs past the
//! limit again, and each climb is counted. "In control at the end" means the
//! statistic at the last point is not above the limit `h`; that statistic,
//! the restarts included, is reported on its own
//! ([`RateChart::end_statistic`]).
//!
//! For XmR every point a rule flags is a signal, with two exceptions:
//!
//! - a run on one side counts once: at the point that makes it
//!   [`RUN_LENGTH`], and not again while the same run goes on. It can count
//!   again only after the run is broken (a point on the other side or on the
//!   centre line) and a new run reaches [`RUN_LENGTH`];
//! - a move above the limit of the range whose range includes a point that
//!   was itself beyond the limits (the point before it, the last reference
//!   point included) is the same event as that spike: it is not counted and
//!   is not the state at the end. A move above the limit of the range with
//!   no such neighbour counts.
//!
//! At the end of the series a chart is in a signal when its last point
//! raised one, or, for XmR, when the last point is part of a run of
//! [`RUN_LENGTH`] or more on one side of the centre line. The end state of a
//! value chart is, as its state, a point to look at, not a signal.
//!
//! # A rate: the Bernoulli CUSUM
//!
//! For binary results that arrive one at a time (after Reynolds and Stoumbos
//! 1999, Journal of Quality Technology 31(1)). A failure counts as 1, so the
//! chart watches for a rise of the rate of failure from `p0` to `p1`:
//!
//! ```text
//! C_0 = 0
//! C_t = max(0, C_{t-1} + x_t - k)
//! k   = ln((1-p0)/(1-p1)) / ln(p1(1-p0) / (p0(1-p1)))
//! signal when C_t > h
//! ```
//!
//! `k` is rounded to `1/m` for a whole `m`, which puts the statistic on a
//! grid of steps of `1/m`: a failure moves it up `m - 1` steps, a success
//! down one. On that grid the average number of observations to a false
//! signal is computed exactly from the distribution of the statistic, and `h`
//! is the smallest limit whose average reaches the target. Because the grid
//! is discrete the target is rarely met exactly; the value reached is part of
//! the [`CusumDesign`].
//!
//! # A value: XmR
//!
//! The chart of individual values and moving ranges, with the constants for a
//! moving range of two (NIST/SEMATECH e-Handbook of Statistical Methods):
//! limits at the mean plus and minus 2.66 times the mean moving range, and an
//! upper limit of the range at 3.267 times it.
//!
//! Costs and times are skewed and bounded at 0. The rate of false signals of
//! these limits on such values can be several times what a normal
//! distribution gives, and for clearly non-normal processes a fitted
//! distribution or a nonparametric chart is recommended instead
//! (Khakifirooz, Tercero-Gómez and Woodall 2021, Quality Engineering 33(3)).
//! So a signal on a value is a point to look at, not a call to act.
//!
//! A value cannot be negative ([`Amount`]), so the lower limit of a value is
//! never below 0: a lower limit computed below 0 is held at 0, and the limits
//! record that it was ([`XmrLimits::lower_held_at_zero`]) and the limit as
//! computed ([`XmrLimits::lower_computed`]).
//!
//! A skewed value can be charted on the logarithmic scale ([`Scale::Log`]):
//! the chart is drawn on the natural logarithm of the values, a value of 0
//! (which has no logarithm) is left out and counted
//! ([`ValueChart::left_out_at_zero`]), and the limits are reported back on
//! the original scale, each as `exp` of the limit on the log scale: the
//! centre line is then the geometric mean, and the mean moving range and the
//! limit of the range are factors between two values that follow each other,
//! not amounts of the value; a view prints them as factors.
//!
//! ```text
//! linear:  x        ──► limits ──► lower below 0? held at 0
//! log:     x > 0 ──► ln x ──► limits ──► exp ──► reported limits
//!          x = 0 ──► left out, counted
//! ```

use std::fmt;

use super::fact::{Amount, Rate, Timestamp, UnitId, Verdict};
use super::metric::{Point, Series};

/// The reference points a rate chart needs when it takes `p0` from them.
pub const MIN_REFERENCE_RATE: usize = 20;
/// The reference points an XmR chart needs.
pub const MIN_REFERENCE_VALUE: usize = 8;
/// Points in a row on one side of the centre line that make a signal.
pub const RUN_LENGTH: usize = 8;

/// The largest target average number of observations to a false signal. The
/// average a limit gives is summed until the chance of no signal is
/// negligible, which takes a number of steps in proportion to it; above this
/// the sum would be cut short and the value reached would be understated.
pub const MAX_ARL0: f64 = 10_000.0;

/// The average number of observations to a false signal of a Bernoulli
/// CUSUM whose definition does not give `arl0`.
pub const DEFAULT_ARL0: f64 = 370.0;

const XMR_LIMIT: f64 = 2.66;
const XMR_RANGE_LIMIT: f64 = 3.267;
const MAX_GRID: f64 = 1000.0;
const MAX_LIMIT_STEPS: usize = 5000;
const MAX_ITERATIONS: usize = 2_000_000;

/// The part of a series the limits are computed from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferencePeriod {
    /// The first points of the series, this many.
    First(usize),
    /// Every point up to this moment, included.
    Until(Timestamp),
}

/// The reference points, and the points looked at after them.
type Parts<'a, T> = (&'a [Point<T>], &'a [Point<T>]);

impl ReferencePeriod {
    /// Splits the points into the reference and the points looked at.
    /// `None` when the series does not yet hold the whole reference.
    fn split<'a, T>(&self, points: &'a [Point<T>]) -> Option<Parts<'a, T>> {
        match self {
            Self::First(count) => points.split_at_checked(*count),
            Self::Until(moment) => {
                Some(points.split_at(points.partition_point(|point| point.at <= *moment)))
            }
        }
    }

    fn declared(&self) -> usize {
        match self {
            Self::First(count) => *count,
            Self::Until(_) => 0,
        }
    }

    /// Whether the period can hold `need` points: a count declared below
    /// `need` never can, whatever the series grows to.
    #[must_use]
    pub fn can_hold(&self, need: usize) -> bool {
        match self {
            Self::First(count) => *count >= need,
            Self::Until(_) => true,
        }
    }
}

/// Where the reference rate of failure of a rate chart comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReferenceRate {
    /// Declared in the definition.
    Declared(Rate),
    /// The rate of failure over the reference period.
    FromReference,
}

/// Why a chart cannot be drawn. Each is fixed in the chart's definition.
#[derive(Debug, Clone, PartialEq)]
pub enum ChartError {
    /// The rates do not satisfy `0 < p0 < p1 < 1`. With `p0` taken from a
    /// reference period without failures, declare `p0` instead.
    RateOrder {
        /// The reference rate of failure.
        p0: f64,
        /// The rate of failure to detect.
        p1: f64,
    },
    /// The target average number of observations to a false signal is not a
    /// number above 1 and at most [`MAX_ARL0`].
    Target {
        /// The target given.
        arl0: f64,
    },
    /// No limit reaches the target within the range searched: `p0` and `p1`
    /// are too close together or too close to 0, or the target is too large.
    LimitNotFound,
    /// The method does not fit the series: a rate chart of a value, or a
    /// value chart of a rate.
    WrongKind,
}

impl fmt::Display for ChartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RateOrder { p0, p1 } => write!(
                f,
                "the rates of failure must satisfy 0 < p0 < p1 < 1, but p0 is {p0} and p1 is {p1}"
            ),
            Self::Target { arl0 } => write!(
                f,
                "the average number of observations to a false signal must be above 1 and at most {MAX_ARL0}, not {arl0}"
            ),
            Self::LimitNotFound => {
                f.write_str("no limit reaches the target within the range searched")
            }
            Self::WrongKind => f.write_str(
                "the method does not fit the metric: a rate takes the Bernoulli CUSUM (with p1), a value takes XmR (without p0, p1 or arl0)",
            ),
        }
    }
}

impl std::error::Error for ChartError {}

/// The inputs of a Bernoulli CUSUM.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CusumSpec {
    p0: ReferenceRate,
    p1: Rate,
    arl0: f64,
}

impl CusumSpec {
    /// The inputs: the reference rate of failure, the rate of failure to
    /// detect, and the average number of observations to a false signal.
    ///
    /// # Errors
    ///
    /// The target is not above 1, or a declared `p0` does not satisfy
    /// `0 < p0 < p1 < 1`.
    pub fn new(p0: ReferenceRate, p1: Rate, arl0: f64) -> Result<Self, ChartError> {
        check_target(arl0)?;
        if let ReferenceRate::Declared(declared) = p0 {
            check_rates(declared.get(), p1.get())?;
        }
        Ok(Self { p0, p1, arl0 })
    }

    /// The inputs as a definition gives them: `p0` left out is taken from
    /// the reference period, `arl0` left out is [`DEFAULT_ARL0`]. The charts
    /// of the definitions and the `cusum` analysis are both built here.
    ///
    /// # Errors
    ///
    /// As [`CusumSpec::new`].
    pub fn from_definition(
        p0: Option<Rate>,
        p1: Rate,
        arl0: Option<f64>,
    ) -> Result<Self, ChartError> {
        let p0 = p0.map_or(ReferenceRate::FromReference, ReferenceRate::Declared);
        Self::new(p0, p1, arl0.unwrap_or(DEFAULT_ARL0))
    }

    /// The reference points the chart needs before it can be designed: none
    /// when `p0` is declared.
    #[must_use]
    pub fn min_reference(&self) -> usize {
        match self.p0 {
            ReferenceRate::Declared(_) => 0,
            ReferenceRate::FromReference => MIN_REFERENCE_RATE,
        }
    }
}

fn check_target(arl0: f64) -> Result<(), ChartError> {
    if arl0 > 1.0 && arl0 <= MAX_ARL0 {
        Ok(())
    } else {
        Err(ChartError::Target { arl0 })
    }
}

fn check_rates(p0: f64, p1: f64) -> Result<(), ChartError> {
    if p0 > 0.0 && p0 < p1 && p1 < 1.0 {
        Ok(())
    } else {
        Err(ChartError::RateOrder { p0, p1 })
    }
}

/// A Bernoulli CUSUM, designed: its reference value and its limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CusumDesign {
    /// The reference rate of failure.
    pub p0: f64,
    /// The rate of failure to detect.
    pub p1: f64,
    /// The reference value by the formula.
    pub k: f64,
    /// The reference value used, `1/m`.
    pub k_used: f64,
    /// The limit: a signal when the statistic is above it.
    pub h: f64,
    /// The target average number of observations to a false signal.
    pub arl0_target: f64,
    /// The average this limit gives; at or above the target.
    pub arl0_reached: f64,
    grid: usize,
    limit_steps: usize,
}

impl CusumDesign {
    /// Designs the chart: the reference value on its grid and the smallest
    /// limit whose average number of observations to a false signal reaches
    /// the target.
    ///
    /// # Errors
    ///
    /// The rates do not satisfy `0 < p0 < p1 < 1`, or no limit reaches the
    /// target within the range searched.
    pub fn new(p0: f64, p1: f64, arl0: f64) -> Result<Self, ChartError> {
        check_rates(p0, p1)?;
        check_target(arl0)?;
        let k = ((1.0 - p0) / (1.0 - p1)).ln() / ((p1 * (1.0 - p0)) / (p0 * (1.0 - p1))).ln();
        // With m = 1 a failure would not move the statistic, so the grid has
        // at least two steps to a unit.
        let grid = (1.0 / k).round().max(2.0);
        if grid.is_nan() || grid > MAX_GRID {
            return Err(ChartError::LimitNotFound);
        }
        let grid = grid as usize;
        for limit_steps in 1..=MAX_LIMIT_STEPS {
            if run_length(p0, grid, limit_steps, Some(arl0)) >= arl0 {
                return Ok(Self {
                    p0,
                    p1,
                    k,
                    k_used: 1.0 / grid as f64,
                    h: limit_steps as f64 / grid as f64,
                    arl0_target: arl0,
                    arl0_reached: run_length(p0, grid, limit_steps, None),
                    grid,
                    limit_steps,
                });
            }
        }
        Err(ChartError::LimitNotFound)
    }
}

/// The average number of observations until the statistic passes the limit,
/// starting from 0, when failures come at rate `p`: the sum over `t` of the
/// probability that no signal came in the first `t` observations. With
/// `stop_at`, the sum stops as soon as it reaches that value.
fn run_length(p: f64, grid: usize, limit_steps: usize, stop_at: Option<f64>) -> f64 {
    let mut now = vec![0.0; limit_steps + 1];
    let mut next = vec![0.0; limit_steps + 1];
    if let Some(start) = now.first_mut() {
        *start = 1.0;
    }
    let mut total = 0.0;
    for _ in 0..MAX_ITERATIONS {
        let alive: f64 = now.iter().sum();
        total += alive;
        if alive < 1e-12 || stop_at.is_some_and(|target| total >= target) {
            break;
        }
        next.fill(0.0);
        for (state, mass) in now.iter().enumerate() {
            if let Some(down) = next.get_mut(state.saturating_sub(1)) {
                *down += mass * (1.0 - p);
            }
            // Above the limit is the signal: that mass leaves the chart.
            if let Some(up) = next.get_mut(state + grid - 1) {
                *up += mass * p;
            }
        }
        std::mem::swap(&mut now, &mut next);
    }
    total
}

/// The rule that raised a signal on a rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateRule {
    /// The CUSUM statistic rose above its limit.
    AboveLimit,
}

impl RateRule {
    /// The rule in words: the one wording every view and analysis prints.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::AboveLimit => "the CUSUM statistic rose above its limit",
        }
    }
}

/// The rule that raised a signal on a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueRule {
    /// A value outside the limits.
    BeyondLimits,
    /// A move from one value to the next above the limit of the range.
    RangeAboveLimit,
    /// [`RUN_LENGTH`] values in a row on one side of the centre line.
    RunOnOneSide,
}

impl ValueRule {
    /// The rule in words: the one wording every view and analysis prints.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::BeyondLimits => "a value outside the limits",
            Self::RangeAboveLimit => "a move between two values above the limit of the range",
            Self::RunOnOneSide => "a run of values on one side of the centre line",
        }
    }
}

/// The point a signal rose at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalPoint {
    /// Which of the points looked at, counted from 1.
    pub number: usize,
    /// The unit of work.
    pub unit: UnitId,
    /// Its moment.
    pub at: Timestamp,
}

impl SignalPoint {
    fn of<T>(index: usize, point: &Point<T>) -> Self {
        Self {
            number: index + 1,
            unit: point.unit.clone(),
            at: point.at,
        }
    }
}

/// One signal: where it rose and by which rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raised<R> {
    /// Where it rose.
    pub point: SignalPoint,
    /// By which rule.
    pub rule: R,
}

/// The state of a chart at the end of its series: whether its last point
/// leaves it in a signal. "In control" is said, as for the state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtEnd<R> {
    /// The last point raised no signal.
    InControl,
    /// The last point raised a signal, or ends a run that is still going on.
    InSignal(Raised<R>),
}

/// What a chart saw over every point looked at, going on after each signal.
/// The first signal stays in the chart's state; these are the rest a reader
/// needs to read a long series.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signals<R> {
    /// How many signals there were: the length of [`Signals::list`].
    pub count: usize,
    /// The latest signal; `None` when there was none.
    pub latest: Option<Raised<R>>,
    /// The state at the end of the series.
    pub at_end: AtEnd<R>,
    /// Every signal, in the order of the points.
    pub list: Vec<Raised<R>>,
}

/// The points looked at between two signals below which they belong to one
/// episode, when nothing else is declared.
pub const DEFAULT_EPISODE_GAP: usize = 20;

/// Signals close to each other: the first, the last, and how many.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Episode<R> {
    /// The first signal of the episode.
    pub first: Raised<R>,
    /// The last signal of the episode; the first when it holds one.
    pub last: Raised<R>,
    /// How many signals it holds.
    pub count: usize,
}

/// The episodes of a list of signals in the order of their points: two
/// signals that follow each other belong to one episode when fewer than
/// `gap` points looked at lie between them. A gap of 0 makes each signal an
/// episode of its own. The counts of the episodes add up to the signals.
#[must_use]
pub fn episodes<R: Clone>(list: &[Raised<R>], gap: usize) -> Vec<Episode<R>> {
    let mut found: Vec<Episode<R>> = Vec::new();
    for raised in list {
        let joins = found.last().is_some_and(|episode| {
            let between = raised
                .point
                .number
                .saturating_sub(episode.last.point.number)
                .saturating_sub(1);
            between < gap
        });
        match found.last_mut() {
            Some(episode) if joins => {
                episode.last = raised.clone();
                episode.count += 1;
            }
            _ => found.push(Episode {
                first: raised.clone(),
                last: raised.clone(),
                count: 1,
            }),
        }
    }
    found
}

/// Counts the signals of a chart point by point, keeping the first.
struct Tally<R> {
    first: Option<Raised<R>>,
    list: Vec<Raised<R>>,
    at_end: AtEnd<R>,
}

impl<R: Clone> Tally<R> {
    fn new() -> Self {
        Self {
            first: None,
            list: Vec::new(),
            at_end: AtEnd::InControl,
        }
    }

    /// One point: the signal it raised, if any, and the state it leaves the
    /// chart in.
    fn point(&mut self, raised: Option<Raised<R>>, at_end: AtEnd<R>) {
        self.at_end = at_end;
        if let Some(raised) = raised {
            if self.first.is_none() {
                self.first = Some(raised.clone());
            }
            self.list.push(raised);
        }
    }

    fn signals(self) -> (Option<Raised<R>>, Signals<R>) {
        (
            self.first,
            Signals {
                count: self.list.len(),
                latest: self.list.last().cloned(),
                at_end: self.at_end,
                list: self.list,
            },
        )
    }
}

/// The state of a rate chart.
#[derive(Debug, Clone, PartialEq)]
pub enum RateState {
    /// No signal: nothing calls for action.
    InControl,
    /// The rate of failure rose. The first signal is reported.
    Signal {
        /// Where it rose.
        point: SignalPoint,
        /// By which rule.
        rule: RateRule,
    },
    /// Too few points to chart.
    TooShort {
        /// The points the series has.
        have: usize,
        /// The points it needs.
        need: usize,
    },
    /// The reference period holds too few points, and more points in the
    /// series will not change that: the period of the definition has to.
    ReferenceTooShort {
        /// The points the reference period holds.
        have: usize,
        /// The points it needs.
        need: usize,
    },
}

/// A rate chart: the design, what was looked at, and the state.
#[derive(Debug, Clone, PartialEq)]
pub struct RateChart {
    /// The design; `None` when the series is too short to design from.
    pub design: Option<CusumDesign>,
    /// Points of the reference period.
    pub reference_points: usize,
    /// Points looked at after it.
    pub looked_at: usize,
    /// The statistic after the last point looked at, or at the first signal.
    pub statistic: f64,
    /// The state: in control, or the first signal.
    pub state: RateState,
    /// The signals over every point looked at, the statistic set back to 0
    /// after each; `None` when the chart was not drawn (too short).
    pub signals: Option<Signals<RateRule>>,
    /// The statistic at the last point looked at, the restarts after each
    /// signal included: above `h` when the last point raised a signal (as it
    /// stood before going back to 0), at or below `h` when the chart is in
    /// control at the end. `None` when the chart was not drawn (too short).
    pub end_statistic: Option<f64>,
}

impl RateChart {
    /// Draws the chart of a series of a rate.
    ///
    /// # Errors
    ///
    /// The chart cannot be designed from its inputs; see [`ChartError`].
    pub fn of(
        series: &Series<Verdict>,
        reference: &ReferencePeriod,
        spec: &CusumSpec,
    ) -> Result<Self, ChartError> {
        let have = series.points().len();
        let need_reference = spec.min_reference();
        let too_short = |reference_points: usize, need: usize| Self {
            design: None,
            reference_points,
            looked_at: 0,
            statistic: 0.0,
            state: RateState::TooShort { have, need },
            signals: None,
            end_statistic: None,
        };
        let Some((before, after)) = reference.split(series.points()) else {
            return Ok(too_short(
                have,
                reference.declared().max(need_reference) + 1,
            ));
        };
        if before.len() < need_reference {
            let mut chart = too_short(before.len(), need_reference);
            chart.state = RateState::ReferenceTooShort {
                have: before.len(),
                need: need_reference,
            };
            return Ok(chart);
        }
        let p0 = match spec.p0 {
            ReferenceRate::Declared(declared) => declared.get(),
            ReferenceRate::FromReference => {
                let failures = before.iter().filter(|p| p.value == Verdict::Bad).count();
                failures as f64 / before.len() as f64
            }
        };
        let design = CusumDesign::new(p0, spec.p1.get(), spec.arl0)?;
        if after.is_empty() {
            let mut chart = too_short(before.len(), before.len() + 1);
            chart.design = Some(design);
            return Ok(chart);
        }
        let mut steps = 0_usize;
        // The statistic at the first signal: version 1 reports that one.
        let mut at_first: Option<usize> = None;
        // The statistic at the last point, before a restart at 0.
        let mut at_last = 0_usize;
        let mut tally = Tally::new();
        for (index, point) in after.iter().enumerate() {
            steps = match point.value {
                Verdict::Bad => steps + design.grid - 1,
                Verdict::Good => steps.saturating_sub(1),
            };
            at_last = steps;
            if steps > design.limit_steps {
                let raised = Raised {
                    point: SignalPoint::of(index, point),
                    rule: RateRule::AboveLimit,
                };
                if at_first.is_none() {
                    at_first = Some(steps);
                }
                tally.point(Some(raised.clone()), AtEnd::InSignal(raised));
                // The chart goes on: the statistic starts again at 0.
                steps = 0;
            } else {
                tally.point(None, AtEnd::InControl);
            }
        }
        let (first, signals) = tally.signals();
        let state = match first {
            Some(Raised { point, rule }) => RateState::Signal { point, rule },
            None => RateState::InControl,
        };
        Ok(Self {
            design: Some(design),
            reference_points: before.len(),
            looked_at: after.len(),
            statistic: at_first.unwrap_or(steps) as f64 / design.grid as f64,
            state,
            signals: Some(signals),
            end_statistic: Some(at_last as f64 / design.grid as f64),
        })
    }
}

/// The scale an XmR chart is drawn on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scale {
    /// The values as they are.
    #[default]
    Linear,
    /// The natural logarithm of the values; a value of 0 is left out and
    /// counted, and the limits are reported back on the original scale.
    Log,
}

impl Scale {
    /// The scale of a name: `"linear"` or `"log"`; `None` for any other
    /// name. The one place a scale is read from its name: the definitions
    /// file and the parameters of an analysis both call it.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "linear" => Some(Self::Linear),
            "log" => Some(Self::Log),
            _ => None,
        }
    }

    /// The name of the scale, as [`Scale::from_name`] reads it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Linear => "linear",
            Self::Log => "log",
        }
    }

    /// A value on this scale; `None` for a value the scale cannot hold (0
    /// on the log scale).
    fn of(self, value: f64) -> Option<f64> {
        match self {
            Self::Linear => Some(value),
            Self::Log => (value > 0.0).then(|| value.ln()),
        }
    }

    /// A number of this scale back on the original scale.
    fn back(self, value: f64) -> f64 {
        match self {
            Self::Linear => value,
            Self::Log => value.exp(),
        }
    }
}

/// The limits of an XmR chart, on the original scale of the values.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XmrLimits {
    /// The centre line: the mean of the reference values (on the log scale,
    /// their geometric mean).
    pub centre: f64,
    /// The mean moving range of the reference values (on the log scale, the
    /// factor `exp` of the mean moving range of the logarithms).
    pub mean_range: f64,
    /// The lower limit of a value. Never below 0, where no value can go: see
    /// [`XmrLimits::lower_held_at_zero`].
    pub lower: f64,
    /// The lower limit as computed, before it is held at 0: below 0 when
    /// [`XmrLimits::lower_held_at_zero`], equal to [`XmrLimits::lower`]
    /// otherwise.
    pub lower_computed: f64,
    /// The upper limit of a value.
    pub upper: f64,
    /// The upper limit of a moving range (on the log scale, the largest
    /// factor between two values that follow each other).
    pub range_upper: f64,
    /// Whether the lower limit was computed below 0 and held at 0.
    pub lower_held_at_zero: bool,
}

/// The lines of an XmR chart on the scale it is drawn on: what each point is
/// compared with.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lines {
    centre: f64,
    mean_range: f64,
    lower: f64,
    lower_computed: f64,
    upper: f64,
    range_upper: f64,
    lower_held_at_zero: bool,
}

impl Lines {
    /// The lines from the reference values, already on the scale. On the
    /// linear scale a lower limit below 0 is held at 0.
    fn of(values: &[f64], scale: Scale) -> Self {
        let centre = values.iter().sum::<f64>() / values.len().max(1) as f64;
        let ranges: Vec<f64> = values.windows(2).map(range_of).collect();
        let mean_range = ranges.iter().sum::<f64>() / ranges.len().max(1) as f64;
        let computed = centre - XMR_LIMIT * mean_range;
        let held = scale == Scale::Linear && computed < 0.0;
        Self {
            centre,
            mean_range,
            lower: if held { 0.0 } else { computed },
            lower_computed: computed,
            upper: centre + XMR_LIMIT * mean_range,
            range_upper: XMR_RANGE_LIMIT * mean_range,
            lower_held_at_zero: held,
        }
    }

    /// Whether a value on the scale of the lines is outside the limits.
    fn beyond(&self, value: f64) -> bool {
        value > self.upper || value < self.lower
    }

    /// The limits as reported: each line back on the original scale.
    fn reported(&self, scale: Scale) -> XmrLimits {
        XmrLimits {
            centre: scale.back(self.centre),
            mean_range: scale.back(self.mean_range),
            lower: scale.back(self.lower),
            lower_computed: scale.back(self.lower_computed),
            upper: scale.back(self.upper),
            range_upper: scale.back(self.range_upper),
            lower_held_at_zero: self.lower_held_at_zero,
        }
    }
}

fn range_of(pair: &[f64]) -> f64 {
    match pair {
        [earlier, later] => (later - earlier).abs(),
        _ => 0.0,
    }
}

/// The state of a value chart. A signal here is weaker than one on a rate:
/// it names a point to look at.
#[derive(Debug, Clone, PartialEq)]
pub enum ValueState {
    /// No signal: nothing calls for action.
    InControl,
    /// A point to look at. The first is reported.
    LookAt {
        /// Which point.
        point: SignalPoint,
        /// By which rule.
        rule: ValueRule,
    },
    /// Too few points to chart.
    TooShort {
        /// The points the series has.
        have: usize,
        /// The points it needs.
        need: usize,
    },
    /// The reference period holds too few points, and more points in the
    /// series will not change that: the period of the definition has to.
    ReferenceTooShort {
        /// The points the reference period holds.
        have: usize,
        /// The points it needs.
        need: usize,
    },
}

/// A value chart: the limits, what was looked at, and the state.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueChart {
    /// The limits; `None` when the series is too short to compute them.
    pub limits: Option<XmrLimits>,
    /// Points of the reference period.
    pub reference_points: usize,
    /// Points looked at after it, values of 0 left out on the log scale
    /// included.
    pub looked_at: usize,
    /// The state: in control, or the first point to look at.
    pub state: ValueState,
    /// The scale the chart is drawn on.
    pub scale: Scale,
    /// Values of 0 left out, of the reference period and of the points
    /// looked at: on the log scale, where 0 has no logarithm; always 0 on
    /// the linear scale.
    pub left_out_at_zero: usize,
    /// The points to look at over every point looked at; `None` when the
    /// chart was not drawn (too short).
    pub signals: Option<Signals<ValueRule>>,
}

impl ValueChart {
    /// Draws the XmR chart of a series of a value on a scale.
    #[must_use]
    pub fn of(series: &Series<Amount>, reference: &ReferencePeriod, scale: Scale) -> Self {
        let have = series.points().len();
        let too_short = |reference_points: usize, need: usize| Self {
            limits: None,
            reference_points,
            looked_at: 0,
            state: ValueState::TooShort { have, need },
            scale,
            left_out_at_zero: 0,
            signals: None,
        };
        let Some((before, after)) = reference.split(series.points()) else {
            return too_short(have, reference.declared().max(MIN_REFERENCE_VALUE) + 1);
        };
        if before.len() < MIN_REFERENCE_VALUE {
            let mut chart = too_short(before.len(), MIN_REFERENCE_VALUE);
            chart.state = ValueState::ReferenceTooShort {
                have: before.len(),
                need: MIN_REFERENCE_VALUE,
            };
            return chart;
        }
        let reference_values: Vec<f64> = before
            .iter()
            .filter_map(|point| scale.of(point.value.get()))
            .collect();
        // Each point looked at keeps its number among the points looked at.
        let looked: Vec<(usize, &Point<Amount>, f64)> = after
            .iter()
            .enumerate()
            .filter_map(|(index, point)| {
                scale
                    .of(point.value.get())
                    .map(|value| (index, point, value))
            })
            .collect();
        let left_out = (before.len() - reference_values.len()) + (after.len() - looked.len());
        if reference_values.len() < MIN_REFERENCE_VALUE {
            let mut chart = too_short(before.len(), MIN_REFERENCE_VALUE);
            chart.state = ValueState::ReferenceTooShort {
                have: reference_values.len(),
                need: MIN_REFERENCE_VALUE,
            };
            chart.left_out_at_zero = left_out;
            return chart;
        }
        let lines = Lines::of(&reference_values, scale);
        let limits = lines.reported(scale);
        if after.is_empty() {
            let mut chart = too_short(before.len(), before.len() + 1);
            chart.limits = Some(limits);
            chart.left_out_at_zero = left_out;
            return chart;
        }
        let (first, signals) = value_signals(&lines, reference_values.last().copied(), &looked);
        let state = match first {
            Some(Raised { point, rule }) => ValueState::LookAt { point, rule },
            None => ValueState::InControl,
        };
        Self {
            limits: Some(limits),
            reference_points: before.len(),
            looked_at: after.len(),
            state,
            scale,
            left_out_at_zero: left_out,
            signals: Some(signals),
        }
    }
}

/// A run on one side of the centre line after one more value: positive while
/// the run is above the line, negative below, 0 on it.
fn run_after(run: isize, value: f64, centre: f64) -> isize {
    if value > centre {
        run.max(0) + 1
    } else if value < centre {
        run.min(0) - 1
    } else {
        0
    }
}

/// The points to look at among the points looked at, each with its number
/// and its value on the scale of the lines; the first is the state of the
/// chart.
///
/// A run on one side counts at the point that makes it [`RUN_LENGTH`] and
/// at no other: the run grows by one a point, so it is exactly
/// [`RUN_LENGTH`] once, and it is only broken by a point on the other side
/// or on the centre line. A move above the limit of the range from a point
/// beyond the limits is that spike again, and is neither counted nor the
/// state at the end.
fn value_signals(
    lines: &Lines,
    last_reference: Option<f64>,
    looked: &[(usize, &Point<Amount>, f64)],
) -> (Option<Raised<ValueRule>>, Signals<ValueRule>) {
    let mut previous = last_reference;
    let mut previous_beyond = last_reference.is_some_and(|value| lines.beyond(value));
    // The run on one side as it is: positive above the centre line.
    let mut side = 0_isize;
    let mut tally = Tally::new();
    for (index, point, value) in looked {
        let value = *value;
        let moved = previous.map_or(0.0, |earlier| (value - earlier).abs());
        let beyond = lines.beyond(value);
        // The range from a spike is the spike, already counted.
        let range = moved > lines.range_upper && !previous_beyond;
        previous = Some(value);
        previous_beyond = beyond;
        side = run_after(side, value, lines.centre);
        let rule = if beyond {
            Some(ValueRule::BeyondLimits)
        } else if range {
            Some(ValueRule::RangeAboveLimit)
        } else if side.unsigned_abs() == RUN_LENGTH {
            Some(ValueRule::RunOnOneSide)
        } else {
            None
        };
        let raised = rule.map(|rule| Raised {
            point: SignalPoint::of(*index, *point),
            rule,
        });
        let still =
            rule.or_else(|| (side.unsigned_abs() >= RUN_LENGTH).then_some(ValueRule::RunOnOneSide));
        let at_end = match still {
            Some(rule) => AtEnd::InSignal(Raised {
                point: SignalPoint::of(*index, *point),
                rule,
            }),
            None => AtEnd::InControl,
        };
        tally.point(raised, at_end);
    }
    tally.signals()
}

/// A chart of either kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Chart {
    /// The chart of a rate.
    Rate(RateChart),
    /// The chart of a value.
    Value(ValueChart),
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::metric::tests::{cost_series, rate_series};

    fn declared(p0: f64, p1: f64, arl0: f64) -> CusumSpec {
        CusumSpec::new(
            ReferenceRate::Declared(Rate::new(p0).unwrap()),
            Rate::new(p1).unwrap(),
            arl0,
        )
        .unwrap()
    }

    #[test]
    fn the_reference_value_follows_the_formula() {
        // p0 = 0.2, p1 = 0.4: ln(0.8/0.6) / ln(0.32/0.12) = 0.287682 / 0.980829.
        let design = CusumDesign::new(0.2, 0.4, 100.0).unwrap();
        assert!((design.k - 0.293_305).abs() < 1e-5, "{}", design.k);
        assert!((design.k_used - 1.0 / 3.0).abs() < 1e-12);
        assert!(design.arl0_reached >= 100.0);
    }

    #[test]
    fn a_limit_one_failure_passes_gives_a_geometric_run_length() {
        // On a grid of 3 a failure moves the statistic up 2 steps, above a
        // limit of 1 step, so the first failure is the signal: 1 / p.
        assert!((run_length(0.2, 3, 1, None) - 5.0).abs() < 1e-6);
    }

    #[test]
    fn the_limit_is_the_smallest_that_reaches_the_target() {
        let design = CusumDesign::new(0.2, 0.4, 200.0).unwrap();
        assert!(run_length(0.2, design.grid, design.limit_steps, None) >= 200.0);
        assert!(run_length(0.2, design.grid, design.limit_steps - 1, None) < 200.0);
    }

    #[test]
    fn the_inputs_are_checked() {
        assert!(matches!(
            CusumDesign::new(0.4, 0.2, 100.0),
            Err(ChartError::RateOrder { .. })
        ));
        assert!(matches!(
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 1.0),
            Err(ChartError::Target { .. })
        ));
    }

    #[test]
    fn a_stable_series_is_in_control() {
        // One failure in five, evenly spread.
        let verdicts: Vec<bool> = (0..60).map(|i| i % 5 != 0).collect();
        let chart = RateChart::of(
            &rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap();
        assert_eq!(chart.state, RateState::InControl);
        assert_eq!(chart.looked_at, 60);
    }

    #[test]
    fn a_run_of_failures_is_a_signal_at_the_point_it_rose() {
        let mut verdicts = vec![true; 20];
        verdicts.extend(vec![false; 20]);
        let chart = RateChart::of(
            &rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap();
        let RateState::Signal { point, rule } = chart.state else {
            panic!("a signal, not {:?}", chart.state);
        };
        assert_eq!(rule, RateRule::AboveLimit);
        assert!(point.number > 20 && point.number <= 40);
    }

    #[test]
    fn the_reference_rate_can_come_from_the_reference_period() {
        let mut verdicts: Vec<bool> = (0..40).map(|i| i % 5 != 0).collect();
        verdicts.extend(vec![true; 5]);
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        let chart =
            RateChart::of(&rate_series(&verdicts), &ReferencePeriod::First(40), &spec).unwrap();
        assert!((chart.design.unwrap().p0 - 0.2).abs() < 1e-12);
        assert_eq!((chart.reference_points, chart.looked_at), (40, 5));
        assert_eq!(chart.state, RateState::InControl);
    }

    #[test]
    fn a_series_shorter_than_its_reference_is_too_short() {
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        let chart =
            RateChart::of(&rate_series(&[true; 5]), &ReferencePeriod::First(30), &spec).unwrap();
        assert_eq!(chart.state, RateState::TooShort { have: 5, need: 31 });
    }

    #[test]
    fn the_xmr_limits_follow_the_constants() {
        let reference = [10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];
        let mut values = reference.to_vec();
        values.push(11.0);
        let chart = ValueChart::of(
            &cost_series(&values),
            &ReferencePeriod::First(8),
            Scale::Linear,
        );
        let limits = chart.limits.unwrap();
        // Mean 11.375; moving ranges 2 1 2 1 1 1 2, mean 10/7.
        assert!((limits.centre - 11.375).abs() < 1e-9);
        assert!((limits.mean_range - 10.0 / 7.0).abs() < 1e-9);
        assert!((limits.upper - 15.175).abs() < 1e-9);
        assert!((limits.lower - 7.575).abs() < 1e-9);
        assert!((limits.range_upper - 3.267 * 10.0 / 7.0).abs() < 1e-9);
        assert_eq!(chart.state, ValueState::InControl);
    }

    #[test]
    fn a_value_beyond_the_limits_is_a_point_to_look_at() {
        let mut values = vec![10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];
        values.extend([11.0, 30.0]);
        let chart = ValueChart::of(
            &cost_series(&values),
            &ReferencePeriod::First(8),
            Scale::Linear,
        );
        let ValueState::LookAt { point, rule } = chart.state else {
            panic!("a point to look at, not {:?}", chart.state);
        };
        assert_eq!((point.number, rule), (2, ValueRule::BeyondLimits));
    }

    #[test]
    fn eight_values_on_one_side_are_a_point_to_look_at() {
        let mut values = vec![10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];
        values.extend([12.0; 8]);
        let chart = ValueChart::of(
            &cost_series(&values),
            &ReferencePeriod::First(8),
            Scale::Linear,
        );
        let ValueState::LookAt { point, rule } = chart.state else {
            panic!("a point to look at, not {:?}", chart.state);
        };
        assert_eq!((point.number, rule), (8, ValueRule::RunOnOneSide));
    }

    #[test]
    fn a_value_series_shorter_than_its_reference_is_too_short() {
        let chart = ValueChart::of(
            &cost_series(&[1.0, 2.0]),
            &ReferencePeriod::First(8),
            Scale::Linear,
        );
        assert_eq!(chart.state, ValueState::TooShort { have: 2, need: 9 });
    }

    #[test]
    fn a_rate_reference_period_that_holds_too_few_points_says_so() {
        // The points are at 1, 1001, 2001, ...: five of them are up to 4001.
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        let chart = RateChart::of(
            &rate_series(&[true; 30]),
            &ReferencePeriod::Until(Timestamp::from_millis(4001)),
            &spec,
        )
        .unwrap();
        assert_eq!(
            chart.state,
            RateState::ReferenceTooShort { have: 5, need: 20 }
        );
        assert!(chart.design.is_none());
    }

    #[test]
    fn a_value_reference_period_that_holds_too_few_points_says_so() {
        // The points are at 0, 1000, 2000, ...: five of them are up to 4000.
        let chart = ValueChart::of(
            &cost_series(&[1.0; 20]),
            &ReferencePeriod::Until(Timestamp::from_millis(4000)),
            Scale::Linear,
        );
        assert_eq!(
            chart.state,
            ValueState::ReferenceTooShort { have: 5, need: 8 }
        );
        assert!(chart.limits.is_none());
    }

    const REFERENCE: [f64; 8] = [10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];

    fn value_chart(after: &[f64]) -> ValueChart {
        let mut values = REFERENCE.to_vec();
        values.extend_from_slice(after);
        ValueChart::of(
            &cost_series(&values),
            &ReferencePeriod::First(8),
            Scale::Linear,
        )
    }

    #[test]
    fn a_lower_limit_below_0_is_held_at_0_and_says_so() {
        // Mean 5.5, every moving range 9: computed lower limit 5.5 - 23.94.
        let values = [1.0, 10.0, 1.0, 10.0, 1.0, 10.0, 1.0, 10.0, 0.0, 5.0];
        let chart = ValueChart::of(
            &cost_series(&values),
            &ReferencePeriod::First(8),
            Scale::Linear,
        );
        let limits = chart.limits.unwrap();
        assert_eq!(limits.lower, 0.0);
        assert!(limits.lower_held_at_zero);
        assert!((limits.lower_computed - (5.5 - 2.66 * 9.0)).abs() < 1e-9);
        assert!((limits.upper - (5.5 + 2.66 * 9.0)).abs() < 1e-9);
        // A value of 0 is at the limit, not beyond it.
        assert_eq!(chart.state, ValueState::InControl);
        let kept = value_chart(&[11.0]).limits.unwrap();
        assert!(!kept.lower_held_at_zero);
        assert_eq!(kept.lower_computed, kept.lower);
    }

    #[test]
    fn a_log_chart_leaves_out_and_counts_0_and_reports_its_limits_back() {
        let e = std::f64::consts::E;
        // Logarithms 0, 1, 0, 1, ...: mean 0.5, mean moving range 1; the
        // reference of 9 holds one 0, left out.
        let mut values = vec![1.0, e, 1.0, e, 0.0, 1.0, e, 1.0, e];
        values.extend([0.0, 2.0]);
        let chart = ValueChart::of(
            &cost_series(&values),
            &ReferencePeriod::First(9),
            Scale::Log,
        );
        assert_eq!(chart.scale, Scale::Log);
        assert_eq!(chart.left_out_at_zero, 2);
        assert_eq!((chart.reference_points, chart.looked_at), (9, 2));
        let limits = chart.limits.unwrap();
        assert!((limits.centre - 0.5_f64.exp()).abs() < 1e-9);
        assert!((limits.upper - (0.5 + 2.66_f64).exp()).abs() < 1e-9);
        assert!((limits.lower - (0.5 - 2.66_f64).exp()).abs() < 1e-9);
        assert!((limits.range_upper - 3.267_f64.exp()).abs() < 1e-9);
        assert!(!limits.lower_held_at_zero);
        assert_eq!(chart.state, ValueState::InControl);
        // A value far above, on the log scale, is beyond the limits and keeps
        // its number among the points looked at.
        values.push(1000.0);
        let chart = ValueChart::of(
            &cost_series(&values),
            &ReferencePeriod::First(9),
            Scale::Log,
        );
        let ValueState::LookAt { point, rule } = chart.state else {
            panic!("a point to look at, not {:?}", chart.state);
        };
        assert_eq!((point.number, rule), (3, ValueRule::BeyondLimits));
    }

    #[test]
    fn a_log_chart_whose_reference_is_mostly_0_is_too_short() {
        let mut values = vec![0.0; 4];
        values.extend([1.0; 6]);
        let chart = ValueChart::of(
            &cost_series(&values),
            &ReferencePeriod::First(8),
            Scale::Log,
        );
        assert_eq!(
            chart.state,
            ValueState::ReferenceTooShort { have: 4, need: 8 }
        );
        assert_eq!(chart.left_out_at_zero, 4);
    }

    #[test]
    fn a_rate_chart_goes_on_after_a_signal_from_0() {
        // A signal comes within 20 failures from 0 (the test above), so forty
        // failures in a row give at least two once the statistic starts again.
        let mut verdicts = vec![true; 20];
        verdicts.extend(vec![false; 40]);
        verdicts.extend(vec![true; 40]);
        let chart = RateChart::of(
            &rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap();
        let RateState::Signal { point: first, .. } = &chart.state else {
            panic!("a signal, not {:?}", chart.state);
        };
        let signals = chart.signals.clone().unwrap();
        assert!(signals.count >= 2, "{signals:?}");
        let latest = signals.latest.unwrap();
        assert!(latest.point.number > first.number && latest.point.number <= 60);
        assert_eq!(signals.at_end, AtEnd::InControl);
        // The forty successes at the end bring the statistic back to 0.
        assert_eq!(chart.end_statistic, Some(0.0));
        // The first signal is the one a chart that stopped would report.
        let mut stopped = vec![true; 20];
        stopped.extend(vec![false; 20]);
        let alone = RateChart::of(
            &rate_series(&stopped),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap();
        assert_eq!(alone.state, chart.state);
        assert_eq!(alone.statistic, chart.statistic);
    }

    #[test]
    fn a_rate_chart_in_control_counts_no_signal() {
        let verdicts: Vec<bool> = (0..60).map(|i| i % 5 != 0).collect();
        let chart = RateChart::of(
            &rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap();
        let signals = chart.signals.unwrap();
        assert_eq!((signals.count, signals.latest), (0, None));
        assert_eq!(signals.at_end, AtEnd::InControl);
        // Each failure moves the statistic up 2 steps and the four successes
        // after it bring it back to 0, where the series ends.
        assert_eq!(chart.end_statistic, Some(0.0));
    }

    #[test]
    fn a_value_chart_counts_each_spike_once_and_not_its_ranges() {
        // Limits 7.575 to 15.175, limit of the range 3.267 x 10/7 = 4.667.
        // Each 30 is beyond the limits; each move back to 11 is above the
        // limit of the range but comes from that spike: the same event, not
        // counted. The last 11 moves nothing.
        let chart = value_chart(&[30.0, 11.0, 30.0, 11.0, 11.0]);
        let signals = chart.signals.unwrap();
        assert_eq!(signals.count, 2);
        assert_eq!(
            signals
                .latest
                .map(|raised| (raised.point.number, raised.rule)),
            Some((3, ValueRule::BeyondLimits))
        );
        assert_eq!(signals.at_end, AtEnd::InControl);
        let ValueState::LookAt { point, .. } = chart.state else {
            panic!("a point to look at, not {:?}", chart.state);
        };
        assert_eq!(point.number, 1);
        // The range from a spike is not the state at the end either.
        let after_spike = value_chart(&[30.0, 11.0]).signals.unwrap();
        assert_eq!(after_spike.count, 1);
        assert_eq!(after_spike.at_end, AtEnd::InControl);
    }

    #[test]
    fn a_move_above_the_limit_of_the_range_with_no_spike_beside_it_counts() {
        // 8 is within the limits and 4 from the last reference value 12; 14
        // is within them and 6 from 8, above the limit of the range 4.667.
        let signals = value_chart(&[8.0, 14.0]).signals.unwrap();
        assert_eq!(signals.count, 1);
        let AtEnd::InSignal(raised) = signals.at_end else {
            panic!("in a signal at the end");
        };
        assert_eq!(
            (raised.point.number, raised.rule),
            (2, ValueRule::RangeAboveLimit)
        );
    }

    #[test]
    fn a_run_counts_once_while_it_goes_on_and_a_run_going_on_is_the_end_state() {
        let chart = value_chart(&[12.0; 17]);
        let signals = chart.signals.unwrap();
        // At point 8 only; points 9 to 17 go on with the same run.
        assert_eq!(signals.count, 1);
        assert_eq!(
            signals
                .latest
                .map(|raised| (raised.point.number, raised.rule)),
            Some((8, ValueRule::RunOnOneSide))
        );
        let AtEnd::InSignal(raised) = signals.at_end else {
            panic!("in a signal at the end");
        };
        assert_eq!(
            (raised.point.number, raised.rule),
            (17, ValueRule::RunOnOneSide)
        );
        // A point below the centre line breaks the run; a new run of 8 counts
        // again, at point 17.
        let mut broken = vec![12.0; 8];
        broken.push(10.0);
        broken.extend([12.0; 8]);
        let signals = value_chart(&broken).signals.unwrap();
        assert_eq!(signals.count, 2);
        assert_eq!(
            signals
                .latest
                .map(|raised| (raised.point.number, raised.rule)),
            Some((17, ValueRule::RunOnOneSide))
        );
    }

    #[test]
    fn a_chart_keeps_every_signal_and_the_list_is_as_long_as_the_count() {
        let chart = value_chart(&[30.0, 11.0, 30.0, 11.0, 11.0]);
        let signals = chart.signals.unwrap();
        assert_eq!(signals.list.len(), signals.count);
        let numbers: Vec<usize> = signals.list.iter().map(|r| r.point.number).collect();
        assert_eq!(numbers, [1, 3]);
        assert_eq!(signals.list.last(), signals.latest.as_ref());
        let mut verdicts = vec![true; 20];
        verdicts.extend(vec![false; 40]);
        let rate = RateChart::of(
            &rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap()
        .signals
        .unwrap();
        assert!(rate.count >= 2);
        assert_eq!(rate.list.len(), rate.count);
    }

    fn raised_at(number: usize) -> Raised<ValueRule> {
        Raised {
            point: SignalPoint {
                number,
                unit: UnitId::new(format!("u{number}")).unwrap(),
                at: Timestamp::from_millis(number as i64),
            },
            rule: ValueRule::BeyondLimits,
        }
    }

    #[test]
    fn signals_with_fewer_points_than_the_gap_between_them_are_one_episode() {
        // Between 1 and 3 lies one point, between 3 and 10 six, between 10
        // and 12 one. With a gap of 2: [1, 3], [10, 12]. With a gap of 7:
        // one episode. With a gap of 0: each its own.
        let list: Vec<_> = [1, 3, 10, 12].into_iter().map(raised_at).collect();
        let two = episodes(&list, 2);
        let spans: Vec<(usize, usize, usize)> = two
            .iter()
            .map(|e| (e.first.point.number, e.last.point.number, e.count))
            .collect();
        assert_eq!(spans, [(1, 3, 2), (10, 12, 2)]);
        assert_eq!(episodes(&list, 7).len(), 1);
        assert_eq!(episodes(&list, 6).len(), 2);
        assert_eq!(episodes(&list, 0).len(), 4);
        let total: usize = episodes(&list, 2).iter().map(|e| e.count).sum();
        assert_eq!(total, list.len());
        assert!(episodes::<ValueRule>(&[], 20).is_empty());
    }

    #[test]
    fn a_scale_is_read_from_its_name_and_gives_it_back() {
        for scale in [Scale::Linear, Scale::Log] {
            assert_eq!(Scale::from_name(scale.name()), Some(scale));
        }
        assert_eq!(Scale::from_name("square"), None);
    }

    #[test]
    fn a_target_above_the_largest_is_refused() {
        let p1 = Rate::new(0.4).unwrap();
        assert!(CusumSpec::new(ReferenceRate::FromReference, p1, MAX_ARL0).is_ok());
        assert!(matches!(
            CusumSpec::new(ReferenceRate::FromReference, p1, MAX_ARL0 + 1.0),
            Err(ChartError::Target { .. })
        ));
        assert!(matches!(
            CusumDesign::new(0.2, 0.4, MAX_ARL0 * 2.0),
            Err(ChartError::Target { .. })
        ));
    }
}
