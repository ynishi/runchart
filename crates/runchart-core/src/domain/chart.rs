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
//!   them as equally strong.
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
    /// The statistic after the last point looked at, or at the signal.
    pub statistic: f64,
    /// The state.
    pub state: RateState,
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
        let mut state = RateState::InControl;
        for (index, point) in after.iter().enumerate() {
            steps = match point.value {
                Verdict::Bad => steps + design.grid - 1,
                Verdict::Good => steps.saturating_sub(1),
            };
            if steps > design.limit_steps {
                state = RateState::Signal {
                    point: SignalPoint::of(index, point),
                    rule: RateRule::AboveLimit,
                };
                break;
            }
        }
        Ok(Self {
            design: Some(design),
            reference_points: before.len(),
            looked_at: after.len(),
            statistic: steps as f64 / design.grid as f64,
            state,
        })
    }
}

/// The limits of an XmR chart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct XmrLimits {
    /// The centre line: the mean of the reference values.
    pub centre: f64,
    /// The mean moving range of the reference values.
    pub mean_range: f64,
    /// The lower limit of a value. It may be below 0, where no cost or time
    /// can go; it is shown as computed.
    pub lower: f64,
    /// The upper limit of a value.
    pub upper: f64,
    /// The upper limit of a moving range.
    pub range_upper: f64,
}

impl XmrLimits {
    fn of(reference: &[Point<Amount>]) -> Self {
        let values: Vec<f64> = reference.iter().map(|p| p.value.get()).collect();
        let centre = values.iter().sum::<f64>() / values.len().max(1) as f64;
        let ranges: Vec<f64> = values.windows(2).map(range_of).collect();
        let mean_range = ranges.iter().sum::<f64>() / ranges.len().max(1) as f64;
        Self {
            centre,
            mean_range,
            lower: centre - XMR_LIMIT * mean_range,
            upper: centre + XMR_LIMIT * mean_range,
            range_upper: XMR_RANGE_LIMIT * mean_range,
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
    /// Points looked at after it.
    pub looked_at: usize,
    /// The state.
    pub state: ValueState,
}

impl ValueChart {
    /// Draws the XmR chart of a series of a value.
    #[must_use]
    pub fn of(series: &Series<Amount>, reference: &ReferencePeriod) -> Self {
        let have = series.points().len();
        let too_short = |reference_points: usize, need: usize| Self {
            limits: None,
            reference_points,
            looked_at: 0,
            state: ValueState::TooShort { have, need },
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
        let limits = XmrLimits::of(before);
        if after.is_empty() {
            let mut chart = too_short(before.len(), before.len() + 1);
            chart.limits = Some(limits);
            return chart;
        }
        Self {
            limits: Some(limits),
            reference_points: before.len(),
            looked_at: after.len(),
            state: value_state(&limits, before, after),
        }
    }
}

fn value_state(
    limits: &XmrLimits,
    before: &[Point<Amount>],
    after: &[Point<Amount>],
) -> ValueState {
    let mut previous = before.last().map(|point| point.value.get());
    // Positive while the run is above the centre line, negative below.
    let mut run = 0_isize;
    for (index, point) in after.iter().enumerate() {
        let value = point.value.get();
        let moved = previous.map_or(0.0, |earlier| (value - earlier).abs());
        previous = Some(value);
        run = if value > limits.centre {
            run.max(0) + 1
        } else if value < limits.centre {
            run.min(0) - 1
        } else {
            0
        };
        let rule = if value > limits.upper || value < limits.lower {
            Some(ValueRule::BeyondLimits)
        } else if moved > limits.range_upper {
            Some(ValueRule::RangeAboveLimit)
        } else if run.unsigned_abs() >= RUN_LENGTH {
            Some(ValueRule::RunOnOneSide)
        } else {
            None
        };
        if let Some(rule) = rule {
            return ValueState::LookAt {
                point: SignalPoint::of(index, point),
                rule,
            };
        }
    }
    ValueState::InControl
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
        let chart = ValueChart::of(&cost_series(&values), &ReferencePeriod::First(8));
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
        let chart = ValueChart::of(&cost_series(&values), &ReferencePeriod::First(8));
        let ValueState::LookAt { point, rule } = chart.state else {
            panic!("a point to look at, not {:?}", chart.state);
        };
        assert_eq!((point.number, rule), (2, ValueRule::BeyondLimits));
    }

    #[test]
    fn eight_values_on_one_side_are_a_point_to_look_at() {
        let mut values = vec![10.0, 12.0, 11.0, 13.0, 12.0, 11.0, 10.0, 12.0];
        values.extend([12.0; 8]);
        let chart = ValueChart::of(&cost_series(&values), &ReferencePeriod::First(8));
        let ValueState::LookAt { point, rule } = chart.state else {
            panic!("a point to look at, not {:?}", chart.state);
        };
        assert_eq!((point.number, rule), (8, ValueRule::RunOnOneSide));
    }

    #[test]
    fn a_value_series_shorter_than_its_reference_is_too_short() {
        let chart = ValueChart::of(&cost_series(&[1.0, 2.0]), &ReferencePeriod::First(8));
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
        );
        assert_eq!(
            chart.state,
            ValueState::ReferenceTooShort { have: 5, need: 8 }
        );
        assert!(chart.limits.is_none());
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
