//! The Bernoulli CUSUM of a rate: its inputs and the reading of their keys,
//! the design of a side on its grid, the average run length of a side, the
//! false signals to expect, and the chart. The method, the choice of the
//! reference value `a/m` and its cap are in the doc of
//! [`crate::domain::chart`].

use crate::domain::analysis::{ParamError, Params};
use crate::domain::fact::{Rate, Verdict};
use crate::domain::metric::{Point, Series};
use crate::domain::period::TimeRange;

use super::signals::{AtEnd, Raised, RateRule, SignalPoint, Signals, Tally};
use super::{
    CHANCE_LEVEL, ChartError, DEFAULT_ARL0, DefaultBaseline, MAX_ARL0, MAX_GRID,
    MIN_REFERENCE_RATE, RateState, ReferencePeriod, ReferenceRate, Shift, Side, Sides, Watch,
};

const MAX_LIMIT_STEPS: usize = 5000;
const MAX_ITERATIONS: usize = 2_000_000;

/// What a CUSUM of a rate whose keys name no `side` and give no `p1` is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoSideNamed {
    /// Refused: `p1` is needed, as it was before `side` was a key (the
    /// `cusum` analysis).
    NeedsP1,
    /// The upper side with the default shift: the default chart of a rate
    /// (`chart --metric` without `--param p1`), written in a file as
    /// `side = "upper"` without `p1`.
    DefaultShift,
}

/// The inputs of a Bernoulli CUSUM.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CusumSpec {
    p0: ReferenceRate,
    shifts: Watch<Shift>,
    arl0: f64,
}

impl CusumSpec {
    /// The inputs of the upper side only: the reference rate of failure, the
    /// rate of failure to detect, and the average number of observations to
    /// a false signal.
    ///
    /// # Errors
    ///
    /// The target is not above 1, or a declared `p0` does not satisfy
    /// `0 < p0 < p1 < 1`.
    pub fn new(p0: ReferenceRate, p1: Rate, arl0: f64) -> Result<Self, ChartError> {
        Self::watching(p0, Watch::Upper(Shift::Declared(p1)), arl0)
    }

    /// The inputs of the sides watched, each with the rate it detects.
    ///
    /// # Errors
    ///
    /// The target is not above 1, or a declared `p0` does not fit the rate
    /// of a side (`p0 < p1` on the upper side, `p1_lower < p0` on the lower).
    pub fn watching(
        p0: ReferenceRate,
        shifts: Watch<Shift>,
        arl0: f64,
    ) -> Result<Self, ChartError> {
        check_target(arl0)?;
        if let ReferenceRate::Declared(declared) = p0 {
            let p0 = declared.get();
            shifts.try_map(|side, shift| check_side(side, p0, shift.rate(side, p0)))?;
        }
        Ok(Self { p0, shifts, arl0 })
    }

    /// The inputs of the upper side as a definition gives them: `p0` left
    /// out is taken from the reference period, `arl0` left out is
    /// [`DEFAULT_ARL0`].
    ///
    /// # Errors
    ///
    /// As [`CusumSpec::new`].
    pub fn from_definition(
        p0: Option<Rate>,
        p1: Rate,
        arl0: Option<f64>,
    ) -> Result<Self, ChartError> {
        Self::from_keys(p0, Sides::Upper, Some(p1), None, arl0)
    }

    /// The inputs as the keys of a definition give them, whatever the
    /// source (the definitions file, `chart --param`, the `cusum` analysis):
    /// `p0` left out is taken from the reference period, `arl0` left out is
    /// [`DEFAULT_ARL0`], and a rate to detect left out on a side watched is
    /// the default shift ([`Shift::Default`]). The one place the values of
    /// the keys become a design's inputs.
    ///
    /// # Errors
    ///
    /// A rate is given for a side not watched
    /// ([`ChartError::ShiftOfAnotherSide`]), or as [`CusumSpec::watching`].
    pub fn from_keys(
        p0: Option<Rate>,
        sides: Sides,
        p1: Option<Rate>,
        p1_lower: Option<Rate>,
        arl0: Option<f64>,
    ) -> Result<Self, ChartError> {
        let shift = |given: Option<Rate>| given.map_or(Shift::Default, Shift::Declared);
        let shifts = match sides {
            Sides::Upper => {
                if p1_lower.is_some() {
                    return Err(ChartError::ShiftOfAnotherSide { key: "p1_lower" });
                }
                Watch::Upper(shift(p1))
            }
            Sides::Lower => {
                if p1.is_some() {
                    return Err(ChartError::ShiftOfAnotherSide { key: "p1" });
                }
                Watch::Lower(shift(p1_lower))
            }
            Sides::Both => Watch::Both {
                upper: shift(p1),
                lower: shift(p1_lower),
            },
        };
        let p0 = p0.map_or(ReferenceRate::FromReference, ReferenceRate::Declared);
        Self::watching(p0, shifts, arl0.unwrap_or(DEFAULT_ARL0))
    }

    /// Takes the keys of a CUSUM of a rate (`side`, `p1`, `p1_lower`, `p0`,
    /// `arl0`) and gives its inputs, by [`CusumSpec::from_keys`]: the one
    /// place the keys are read, for a chart of the definitions file or of
    /// `chart --metric` and for the `cusum` analysis. Without `side` the
    /// chart watches the upper side; with `side`, a rate left out on a side
    /// watched is the default shift. `p1` left out without `side` is as
    /// `unnamed` says.
    ///
    /// # Errors
    ///
    /// A key holds something else than the chart takes there, `p1` is
    /// missing where `unnamed` needs it, or the inputs do not fit
    /// ([`CusumSpec::from_keys`]); the error names the key.
    pub fn from_params(params: &mut Params, unnamed: NoSideNamed) -> Result<Self, ParamError> {
        let named = params.text("side")?;
        let sides = match named.as_deref() {
            None => Sides::Upper,
            Some(name) => Sides::from_name(name)
                .ok_or_else(|| params.invalid("side", "\"upper\", \"lower\" or \"both\""))?,
        };
        let p1 = rate_param(params, "p1")?;
        let p1_lower = rate_param(params, "p1_lower")?;
        if named.is_none() && p1.is_none() && unnamed == NoSideNamed::NeedsP1 {
            return Err(params.missing("p1"));
        }
        let p0 = rate_param(params, "p0")?;
        let arl0 = params.number("arl0")?;
        Self::from_keys(p0, sides, p1, p1_lower, arl0).map_err(|error| match error {
            ChartError::Target { .. } => params.invalid("arl0", error.to_string()),
            ChartError::ShiftOfAnotherSide { key } => params.invalid(key, error.to_string()),
            ChartError::LowerRateOrder { .. } => params.invalid("p1_lower", error.to_string()),
            ChartError::RateOrder { .. }
            | ChartError::LimitNotFound
            | ChartError::NoReferenceValue { .. }
            | ChartError::NoVariation { .. }
            | ChartError::TooFewForLaney { .. }
            | ChartError::NoScale
            | ChartError::MinUnits
            | ChartError::NotAPeriod { .. }
            | ChartError::WrongKind => params.invalid("p0", error.to_string()),
        })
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

    /// The sides watched, each with the rate it detects.
    #[must_use]
    pub fn shifts(&self) -> &Watch<Shift> {
        &self.shifts
    }
}

/// Takes a rate between 0 and 1.
fn rate_param(params: &mut Params, key: &str) -> Result<Option<Rate>, ParamError> {
    match params.number(key)? {
        None => Ok(None),
        Some(value) => Rate::new(value)
            .map(Some)
            .map_err(|_| params.invalid(key, "a rate between 0 and 1")),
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

/// Checks the rates of a side: `0 < p0 < p1 < 1` above, `0 < p1 < p0 < 1`
/// below.
fn check_side(side: Side, p0: f64, p1: f64) -> Result<(), ChartError> {
    match side {
        Side::Upper => check_rates(p0, p1),
        Side::Lower if p1 > 0.0 && p1 < p0 && p0 < 1.0 => Ok(()),
        Side::Lower => Err(ChartError::LowerRateOrder { p0, p1 }),
    }
}

/// The grid of a side: the reference value used is `reference / steps`
/// (`a/m`), with `0 < a < m <= MAX_GRID`, and the statistic moves in whole
/// steps of `1/m`. Made only by [`Grid::choose`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Grid {
    /// `m`: the steps to a unit.
    steps: usize,
    /// `a`: the reference value in steps.
    reference: usize,
}

impl Grid {
    /// The reference value used for the ideal `k` of a side whose two rates
    /// are `low < high`, by the rule of the module doc: `1/round(1/k)` when
    /// it lies strictly between them; otherwise `a/m` for the smallest `m`
    /// up to [`MAX_GRID`] with a whole `a` strictly between `m low` and
    /// `m high`, `a` the nearest such to `m k`. `None` when there is none.
    fn choose(k: f64, low: f64, high: f64) -> Option<Self> {
        let between = |grid: Self| {
            let value = grid.value();
            value > low && value < high
        };
        let inverse = (1.0 / k).round().max(2.0);
        if inverse.is_finite() && inverse <= MAX_GRID as f64 {
            let first = Self {
                steps: inverse as usize,
                reference: 1,
            };
            if between(first) {
                return Some(first);
            }
        }
        (2..=MAX_GRID).find_map(|steps| {
            let size = steps as f64;
            // The whole numbers strictly between m low and m high.
            let least = (size * low).floor() + 1.0;
            let most = (size * high).ceil() - 1.0;
            if least > most {
                return None;
            }
            let nearest = (size * k).round().clamp(least, most);
            let grid = Self {
                steps,
                reference: nearest as usize,
            };
            (grid.reference >= 1 && grid.reference < steps && between(grid)).then_some(grid)
        })
    }

    /// The reference value `a/m`.
    fn value(self) -> f64 {
        self.reference as f64 / self.steps as f64
    }

    /// `m - a`: the steps a failure moves the upper statistic up, and the
    /// lower one down. `a < m` by construction.
    fn rest(self) -> usize {
        self.steps.saturating_sub(self.reference)
    }
}

/// One side of a Bernoulli CUSUM, designed: its reference value and its
/// limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CusumDesign {
    /// The side.
    pub side: Side,
    /// The reference rate of failure.
    pub p0: f64,
    /// The rate of failure to detect: above `p0` on the upper side, below it
    /// on the lower side.
    pub p1: f64,
    /// The reference value by the formula.
    pub k: f64,
    /// The reference value used, `a/m`, strictly between `p0` and `p1`.
    pub k_used: f64,
    /// The limit: a signal when the statistic is above it.
    pub h: f64,
    /// The target average number of observations to a false signal.
    pub arl0_target: f64,
    /// The average this limit gives, by the Markov chain of the statistic;
    /// at or above the target.
    pub arl0_reached: f64,
    grid: Grid,
    limit_steps: usize,
}

impl CusumDesign {
    /// Designs the upper side: see [`CusumDesign::for_side`].
    ///
    /// # Errors
    ///
    /// As [`CusumDesign::for_side`].
    pub fn new(p0: f64, p1: f64, arl0: f64) -> Result<Self, ChartError> {
        Self::for_side(Side::Upper, p0, p1, arl0)
    }

    /// Designs a side: the reference value on its grid and the smallest
    /// limit whose average number of observations to a false signal reaches
    /// the target.
    ///
    /// # Errors
    ///
    /// The rates do not fit the side (`0 < p0 < p1 < 1` above, `0 < p1 < p0
    /// < 1` below), no reference value `a/m` lies strictly between them
    /// ([`ChartError::NoReferenceValue`]), or no limit reaches the target
    /// within the range searched.
    pub fn for_side(side: Side, p0: f64, p1: f64, arl0: f64) -> Result<Self, ChartError> {
        check_side(side, p0, p1)?;
        check_target(arl0)?;
        let k = ((1.0 - p0) / (1.0 - p1)).ln() / ((p1 * (1.0 - p0)) / (p0 * (1.0 - p1))).ln();
        let (low, high) = if p0 < p1 { (p0, p1) } else { (p1, p0) };
        let grid = Grid::choose(k, low, high).ok_or(ChartError::NoReferenceValue { p0, p1 })?;
        let walk = Walk::of(side, p0, grid);
        for limit_steps in 1..=MAX_LIMIT_STEPS {
            if run_length(walk, limit_steps, Some(arl0)) >= arl0 {
                return Ok(Self {
                    side,
                    p0,
                    p1,
                    k,
                    k_used: grid.value(),
                    h: limit_steps as f64 / grid.steps as f64,
                    arl0_target: arl0,
                    arl0_reached: run_length(walk, limit_steps, None),
                    grid,
                    limit_steps,
                });
            }
        }
        Err(ChartError::LimitNotFound)
    }

    /// The statistic, in steps of the grid, after one more verdict.
    fn step(&self, steps: usize, verdict: Verdict) -> usize {
        match (self.side, verdict) {
            (Side::Upper, Verdict::Bad) => steps + self.grid.rest(),
            (Side::Upper, Verdict::Good) => steps.saturating_sub(self.grid.reference),
            (Side::Lower, Verdict::Good) => steps + self.grid.reference,
            (Side::Lower, Verdict::Bad) => steps.saturating_sub(self.grid.rest()),
        }
    }
}

/// How the statistic of a side moves on its grid: up `up` steps with the
/// chance `p_up`, down `down` steps (not below 0) otherwise. The same moves
/// as [`CusumDesign::step`], so the chain and the chart agree.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Walk {
    up: usize,
    down: usize,
    p_up: f64,
}

impl Walk {
    /// The walk of a side on its grid when failures come at rate `p`: the
    /// upper side up `m - a` at a failure and down `a` at a success, the
    /// lower side up `a` at a success and down `m - a` at a failure.
    fn of(side: Side, p: f64, grid: Grid) -> Self {
        match side {
            Side::Upper => Self {
                up: grid.rest(),
                down: grid.reference,
                p_up: p,
            },
            Side::Lower => Self {
                up: grid.reference,
                down: grid.rest(),
                p_up: 1.0 - p,
            },
        }
    }
}

/// The average number of observations until the statistic passes the limit,
/// starting from 0: the Markov chain of Brook and Evans on the states 0 to
/// `limit_steps`, summed over `t` as the probability that no signal came in
/// the first `t` observations. With `stop_at`, the sum stops as soon as it
/// reaches that value.
fn run_length(walk: Walk, limit_steps: usize, stop_at: Option<f64>) -> f64 {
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
            if let Some(down) = next.get_mut(state.saturating_sub(walk.down)) {
                *down += mass * (1.0 - walk.p_up);
            }
            // Above the limit is the signal: that mass leaves the chart.
            if let Some(up) = next.get_mut(state + walk.up) {
                *up += mass * walk.p_up;
            }
        }
        std::mem::swap(&mut now, &mut next);
    }
    total
}

/// The smallest count `c` with `P(N <= c) >= level` for `N` of a Poisson
/// distribution with the mean given; 0 for a mean of 0 or less. The terms
/// are computed on the log scale, so a large mean does not underflow.
#[must_use]
pub fn poisson_quantile(mean: f64, level: f64) -> u64 {
    if mean.is_nan() || mean <= 0.0 {
        return 0;
    }
    // Far past the mean the sum has long reached any level below 1.
    let most = (mean * 10.0 + 100.0) as u64;
    let mut log_term = -mean;
    let mut cumulative = 0.0;
    let mut count: u64 = 0;
    loop {
        cumulative += log_term.exp();
        if cumulative >= level || count >= most {
            return count;
        }
        count += 1;
        log_term += mean.ln() - (count as f64).ln();
    }
}

/// How a count of signals reads against what chance gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChanceReading {
    /// At or below the 99% quantile of the count expected by chance.
    Within,
    /// Above it: more signals than chance gives at this run length.
    Above,
}

/// The count of signals of a chart read against the count of false signals
/// expected at its in-control average run length. Made only by
/// [`FalseSignals::of`] (and, for a chart of both sides, from those of its
/// sides), so the reading is always that of the count against the quantile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FalseSignals {
    points: usize,
    expected: f64,
    at_most: u64,
    count: usize,
    reading: ChanceReading,
}

impl FalseSignals {
    /// The reading of a side: `points` looked at, its ARL, and its count.
    #[must_use]
    pub fn of(points: usize, arl0: f64, count: usize) -> Self {
        Self::from_expected(points, points as f64 / arl0, count)
    }

    fn from_expected(points: usize, expected: f64, count: usize) -> Self {
        let at_most = poisson_quantile(expected, CHANCE_LEVEL);
        Self {
            points,
            expected,
            at_most,
            count,
            reading: if count as u64 <= at_most {
                ChanceReading::Within
            } else {
                ChanceReading::Above
            },
        }
    }

    /// The reading of a chart from those of its sides: the expected counts
    /// and the counts added. `None` for no side.
    fn sum(parts: &[Self]) -> Option<Self> {
        let first = parts.first()?;
        let expected = parts.iter().map(|part| part.expected).sum();
        let count = parts.iter().map(|part| part.count).sum();
        Some(Self::from_expected(first.points, expected, count))
    }

    /// The points looked at.
    #[must_use]
    pub fn points(&self) -> usize {
        self.points
    }

    /// The false signals expected over them: `points / ARL`, summed over
    /// the sides.
    #[must_use]
    pub fn expected(&self) -> f64 {
        self.expected
    }

    /// The 99% quantile of a Poisson count with that mean.
    #[must_use]
    pub fn at_most(&self) -> u64 {
        self.at_most
    }

    /// The signals counted.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count
    }

    /// How the count reads.
    #[must_use]
    pub fn reading(&self) -> ChanceReading {
        self.reading
    }
}

/// One side of a rate chart: its design and what it saw.
#[derive(Debug, Clone, PartialEq)]
pub struct SideChart {
    /// The design of the side.
    pub design: CusumDesign,
    /// The statistic of the side after the last point looked at, or at its
    /// first signal.
    pub statistic: f64,
    /// The signals of the side over every point looked at, its statistic
    /// set back to 0 after each; `None` when no point was looked at.
    pub signals: Option<Signals<RateRule>>,
    /// The statistic of the side at the last point looked at, the restarts
    /// after each signal included: above `h` when the last point raised a
    /// signal (as it stood before going back to 0), at or below `h` when the
    /// side is in control at the end. `None` when no point was looked at.
    pub end_statistic: Option<f64>,
    /// The signals of the side read against the false signals expected at
    /// its ARL; `None` when no point was looked at.
    pub false_signals: Option<FalseSignals>,
}

/// A rate chart: the sides it watches, what was looked at, and the state.
/// Made only by [`RateChart::of`], so its signals and false signals are
/// those of its sides.
#[derive(Debug, Clone, PartialEq)]
pub struct RateChart {
    reference_points: usize,
    reference_range: Option<TimeRange>,
    looked_at: usize,
    state: RateState,
    sides: Option<Watch<Box<SideChart>>>,
    signals: Option<Signals<RateRule>>,
    false_signals: Option<FalseSignals>,
    default_baseline: Option<DefaultBaseline>,
}

impl RateChart {
    /// Points of the reference period.
    #[must_use]
    pub fn reference_points(&self) -> usize {
        self.reference_points
    }

    /// The span of the moments of the reference points; `None` for none.
    #[must_use]
    pub fn reference_range(&self) -> Option<TimeRange> {
        self.reference_range
    }

    /// Points looked at after it.
    #[must_use]
    pub fn looked_at(&self) -> usize {
        self.looked_at
    }

    /// The state: in control, or the first signal of either side.
    #[must_use]
    pub fn state(&self) -> &RateState {
        &self.state
    }

    /// The sides with their designs, each boxed so that a chart of any kind
    /// stays of a like size; `None` when the series is too short to design
    /// from.
    #[must_use]
    pub fn sides(&self) -> Option<&Watch<Box<SideChart>>> {
        self.sides.as_ref()
    }

    /// The signals of every side, in the order of their points (the upper
    /// side first at the same point), with the state at the end: in a
    /// signal when the last point raised one on a side. `None` when the
    /// chart was not drawn (too short).
    #[must_use]
    pub fn signals(&self) -> Option<&Signals<RateRule>> {
        self.signals.as_ref()
    }

    /// The signals of every side read against the false signals expected
    /// over the sides; `None` when the chart was not drawn.
    #[must_use]
    pub fn false_signals(&self) -> Option<&FalseSignals> {
        self.false_signals.as_ref()
    }

    /// How a default baseline was fitted to the series; `None` for a
    /// declared one.
    #[must_use]
    pub fn default_baseline(&self) -> Option<DefaultBaseline> {
        self.default_baseline
    }

    /// The design of the first side watched (the upper side when it is
    /// watched); `None` when the chart was not designed.
    #[must_use]
    pub fn design(&self) -> Option<&CusumDesign> {
        self.sides.as_ref().map(|sides| &sides.first().design)
    }

    /// One side of the chart; `None` for a side not watched, or a chart not
    /// designed.
    #[must_use]
    pub fn side(&self, side: Side) -> Option<&SideChart> {
        self.sides.as_ref()?.get(side).map(|boxed| &**boxed)
    }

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
        let (parts, fitted) = reference.split(series.points(), need_reference);
        let too_short = |reference_points: usize, need: usize, range: Option<TimeRange>| Self {
            reference_points,
            reference_range: range,
            looked_at: 0,
            state: RateState::TooShort { have, need },
            sides: None,
            signals: None,
            false_signals: None,
            default_baseline: fitted,
        };
        let (before, after) = match parts {
            Ok(parts) => parts,
            Err(need) => return Ok(too_short(have, need, None)),
        };
        let range = TimeRange::of(before.iter().map(|point| point.at));
        if before.len() < need_reference {
            let mut chart = too_short(before.len(), need_reference, range);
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
        let designs = spec.shifts.try_map(|side, shift| {
            CusumDesign::for_side(side, p0, shift.rate(side, p0), spec.arl0)
        })?;
        if after.is_empty() {
            let mut chart = too_short(before.len(), before.len() + 1, range);
            chart.sides = Some(designs.map(|_, design| {
                Box::new(SideChart {
                    design: *design,
                    statistic: 0.0,
                    signals: None,
                    end_statistic: None,
                    false_signals: None,
                })
            }));
            return Ok(chart);
        }
        let sides = designs.map(|_, design| Box::new(watch_side(design, after)));
        let mut list: Vec<Raised<RateRule>> = Vec::new();
        let mut at_end = AtEnd::InControl;
        let mut parts: Vec<FalseSignals> = Vec::new();
        for (_, side) in sides.sides() {
            if let Some(signals) = &side.signals {
                list.extend(signals.list.iter().cloned());
                if matches!(at_end, AtEnd::InControl)
                    && let AtEnd::InSignal(raised) = &signals.at_end
                {
                    at_end = AtEnd::InSignal(raised.clone());
                }
            }
            if let Some(false_signals) = side.false_signals {
                parts.push(false_signals);
            }
        }
        // Stable: at the same point the upper side's signal comes first.
        list.sort_by_key(|raised| raised.point.number);
        let state = match list.first() {
            Some(raised) => RateState::Signal {
                point: raised.point.clone(),
                rule: raised.rule,
            },
            None => RateState::InControl,
        };
        let signals = Signals {
            count: list.len(),
            latest: list.last().cloned(),
            at_end,
            list,
        };
        Ok(Self {
            reference_points: before.len(),
            reference_range: range,
            looked_at: after.len(),
            state,
            sides: Some(sides),
            signals: Some(signals),
            false_signals: FalseSignals::sum(&parts),
            // The centre of a default baseline read against the rest of the
            // series, both as the rate of failure p0 is.
            default_baseline: fitted
                .map(|fitted| fitted.read_against(failures_of(before), failures_of(after))),
        })
    }
}

/// The failures among points, and the points: the counts of a rate of
/// failure.
fn failures_of(points: &[Point<Verdict>]) -> (u64, u64) {
    let failures = points.iter().filter(|p| p.value == Verdict::Bad).count();
    (failures as u64, points.len() as u64)
}

/// One side over the points looked at: its statistic from 0, back to 0
/// after each signal.
fn watch_side(design: &CusumDesign, after: &[Point<Verdict>]) -> SideChart {
    let rule = match design.side {
        Side::Upper => RateRule::AboveLimit,
        Side::Lower => RateRule::LowerAboveLimit,
    };
    let mut steps = 0_usize;
    // The statistic at the first signal: version 1 reports that one.
    let mut at_first: Option<usize> = None;
    // The statistic at the last point, before a restart at 0.
    let mut at_last = 0_usize;
    let mut tally = Tally::new();
    for (index, point) in after.iter().enumerate() {
        steps = design.step(steps, point.value);
        at_last = steps;
        if steps > design.limit_steps {
            let raised = Raised {
                point: SignalPoint::of(index, point),
                rule,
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
    let (_, signals) = tally.signals();
    let grid = design.grid.steps as f64;
    SideChart {
        design: *design,
        statistic: at_first.unwrap_or(steps) as f64 / grid,
        end_statistic: Some(at_last as f64 / grid),
        false_signals: Some(FalseSignals::of(
            after.len(),
            design.arl0_reached,
            signals.count,
        )),
        signals: Some(signals),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::analysis::Param;
    use crate::domain::fact::Timestamp;
    use crate::domain::metric::tests::rate_series;

    fn declared(p0: f64, p1: f64, arl0: f64) -> CusumSpec {
        CusumSpec::new(
            ReferenceRate::Declared(Rate::new(p0).unwrap()),
            Rate::new(p1).unwrap(),
            arl0,
        )
        .unwrap()
    }

    /// The grid of a reference value `1/m`.
    fn unit(steps: usize) -> Grid {
        Grid {
            steps,
            reference: 1,
        }
    }

    /// The side of a chart, which must be watched.
    fn upper(chart: &RateChart) -> &SideChart {
        chart.side(Side::Upper).unwrap()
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
        let walk = Walk::of(Side::Upper, 0.2, unit(3));
        assert!((run_length(walk, 1, None) - 5.0).abs() < 1e-6);
    }

    #[test]
    fn the_run_length_of_the_lower_side_follows_its_chain() {
        // The lower side on a grid of 7: a success moves up 1 step, a
        // failure down 6. With a limit of 1 step a signal needs two
        // successes in a row from 0, and a failure sends the statistic back
        // to 0: the mean wait for two successes in a row, (1 + q) / q^2
        // with q = 0.8, is 1.8 / 0.64 = 2.8125.
        let walk = Walk::of(Side::Lower, 0.2, unit(7));
        assert!((run_length(walk, 1, None) - 2.8125).abs() < 1e-9);
    }

    #[test]
    fn the_run_length_on_a_grid_with_a_reference_of_several_steps_follows_its_chain() {
        // The lower side with k_used = 2/3 (m = 3, a = 2): a success moves
        // the statistic up 2 steps, a failure down 1. At p = 0.5 each comes
        // with chance 1/2. With a limit of 2 steps, from each state the mean
        // number of observations to a signal E is:
        //   E0 = 1 + E2/2 + E0/2   (a success to 2, a failure stays at 0)
        //   E1 = 1 + E0/2          (a success to 3 is the signal)
        //   E2 = 1 + E1/2          (a success to 4 is the signal)
        // so E2 = 3/2 + E0/4, E0 = 7/4 + 5 E0/8, and E0 = 14/3.
        let grid = Grid {
            steps: 3,
            reference: 2,
        };
        let walk = Walk::of(Side::Lower, 0.5, grid);
        assert_eq!((walk.up, walk.down), (2, 1));
        assert!((run_length(walk, 2, None) - 14.0 / 3.0).abs() < 1e-9);
        // The upper side on the same grid moves the other way: up m - a = 1
        // at a failure, down a = 2 at a success.
        let upper_walk = Walk::of(Side::Upper, 0.5, grid);
        assert_eq!((upper_walk.up, upper_walk.down), (1, 2));
    }

    #[test]
    fn the_limit_is_the_smallest_that_reaches_the_target() {
        for design in [
            CusumDesign::new(0.2, 0.4, 200.0).unwrap(),
            CusumDesign::for_side(Side::Lower, 0.2, 0.1, 200.0).unwrap(),
            CusumDesign::for_side(Side::Lower, 0.7, 0.7 / 1.3, 200.0).unwrap(),
        ] {
            let walk = Walk::of(design.side, design.p0, design.grid);
            assert!(run_length(walk, design.limit_steps, None) >= 200.0);
            assert!(run_length(walk, design.limit_steps - 1, None) < 200.0);
        }
    }

    #[test]
    fn the_lower_side_is_designed_from_a_rate_below_p0() {
        // p0 = 0.2, p1 = 0.1: ln(0.8/0.9) / ln(0.08/0.18) = -0.117783 /
        // -0.810930 = 0.145245; 1/k = 6.885, so m = 7, and 1/7 lies between
        // 0.1 and 0.2.
        let design = CusumDesign::for_side(Side::Lower, 0.2, 0.1, 370.0).unwrap();
        assert!((design.k - 0.145_245).abs() < 1e-5, "{}", design.k);
        assert_eq!(design.grid, unit(7));
        assert!(design.arl0_reached >= 370.0);
        assert!(matches!(
            CusumDesign::for_side(Side::Lower, 0.2, 0.3, 370.0),
            Err(ChartError::LowerRateOrder { .. })
        ));
    }

    #[test]
    fn a_reference_value_of_one_step_outside_the_rates_gives_way_to_a_of_m() {
        // The lower side at p0 = 0.7 with the default shift: odds 7/3
        // halved, p1 = 0.7 / 1.3 = 0.538. k = ln(0.3/0.4615) / ln(0.5) =
        // 0.6215: 1/k rounds to 2, and 1/2 is below 0.538, where the side
        // could never detect its shift. m = 2 holds no whole a between 1.08
        // and 1.4; m = 3 holds 2 between 1.62 and 2.1: k_used = 2/3.
        let p1 = Shift::Default.rate(Side::Lower, 0.7);
        let design = CusumDesign::for_side(Side::Lower, 0.7, p1, 370.0).unwrap();
        assert!((design.k - 0.621_5).abs() < 1e-3, "{}", design.k);
        assert_eq!(
            design.grid,
            Grid {
                steps: 3,
                reference: 2
            }
        );
        assert!(design.k_used > design.p1 && design.k_used < design.p0);
        // Two rates close together on one side of 1/2: 1/m for m = round(1/k)
        // = 2 is 1/2, outside 0.36 to 0.45; 2/5 lies between.
        let close = CusumDesign::new(0.36, 0.45, 370.0).unwrap();
        assert_eq!(
            close.grid,
            Grid {
                steps: 5,
                reference: 2
            }
        );
        // Rates too close to 0 for a grid of MAX_GRID: refused, not designed.
        assert!(matches!(
            CusumDesign::new(0.0001, 0.0002, 370.0),
            Err(ChartError::NoReferenceValue { .. })
        ));
    }

    #[test]
    fn a_lower_side_at_a_high_p0_detects_a_real_fall() {
        // p0 = 0.7 (failures at 7 of each 10), the lower side with the
        // default shift (k_used = 2/3: a success +2 steps, a failure -1).
        // The first 200 points fail at 0.7, spread so the statistic never
        // passes 2 steps; then the rate of failure falls to 0.4, where the
        // statistic gains 2 x 0.6 - 0.4 = 0.8 steps a point.
        let mut verdicts: Vec<bool> = (0..200).map(|i| matches!(i % 10, 0 | 3 | 7)).collect();
        verdicts.extend((0..200).map(|i| !matches!(i % 10, 0 | 3 | 7 | 9)));
        let spec = CusumSpec::from_keys(
            Some(Rate::new(0.7).unwrap()),
            Sides::Lower,
            None,
            None,
            None,
        )
        .unwrap();
        let chart =
            RateChart::of(&rate_series(&verdicts), &ReferencePeriod::First(0), &spec).unwrap();
        let RateState::Signal { point, rule } = chart.state() else {
            panic!("a signal, not {:?}", chart.state());
        };
        assert_eq!(*rule, RateRule::LowerAboveLimit);
        assert!(point.number > 200 && point.number <= 300, "{point:?}");
        // With k_used = 1/2, as the reference value of one step gave it, the
        // drift at 0.538 would be 0.462 - 0.538 < 0: no detection at the shift.
        let design = chart.design().unwrap();
        assert!((design.k_used - 2.0 / 3.0).abs() < 1e-12);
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
    fn a_rate_to_detect_of_a_side_not_watched_is_refused() {
        let spec = CusumSpec::from_keys(None, Sides::Both, None, None, None).unwrap();
        assert_eq!(spec.shifts().choice(), Sides::Both);
        assert!(matches!(
            CusumSpec::from_keys(
                None,
                Sides::Lower,
                Some(Rate::new(0.4).unwrap()),
                None,
                None
            ),
            Err(ChartError::ShiftOfAnotherSide { key: "p1" })
        ));
        assert!(matches!(
            CusumSpec::from_keys(
                None,
                Sides::Upper,
                None,
                Some(Rate::new(0.1).unwrap()),
                None
            ),
            Err(ChartError::ShiftOfAnotherSide { key: "p1_lower" })
        ));
    }

    #[test]
    fn the_keys_are_read_into_the_inputs_with_the_key_named_in_an_error() {
        let read = |given: &[(&str, Param)], unnamed: NoSideNamed| {
            let given = given
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.clone()))
                .collect();
            let mut params = Params::new("chart", given);
            CusumSpec::from_params(&mut params, unnamed)
        };
        let both = read(
            &[
                ("side", Param::Text("both".to_owned())),
                ("p0", Param::Number(0.2)),
            ],
            NoSideNamed::NeedsP1,
        )
        .unwrap();
        assert_eq!(both.shifts().choice(), Sides::Both);
        assert!(matches!(
            read(&[], NoSideNamed::NeedsP1),
            Err(ParamError::Missing { ref key, .. }) if key == "p1"
        ));
        assert_eq!(
            read(&[], NoSideNamed::DefaultShift).unwrap().shifts(),
            &Watch::Upper(Shift::Default)
        );
        assert!(matches!(
            read(&[("side", Param::Text("left".to_owned()))], NoSideNamed::DefaultShift),
            Err(ParamError::Invalid { ref key, .. }) if key == "side"
        ));
        assert!(matches!(
            read(&[("arl0", Param::Number(1.0))], NoSideNamed::DefaultShift),
            Err(ParamError::Invalid { ref key, .. }) if key == "arl0"
        ));
    }

    #[test]
    fn the_poisson_quantile_is_the_first_count_whose_sum_reaches_the_level() {
        // Mean 2: P(N <= c) for c = 0..6 is 0.1353, 0.4060, 0.6767, 0.8571,
        // 0.9473, 0.9834, 0.9955 (e^-2 2^c / c! summed): 6 is the first at
        // or above 0.99, 5 the first at or above 0.95.
        assert_eq!(poisson_quantile(2.0, 0.99), 6);
        assert_eq!(poisson_quantile(2.0, 0.95), 5);
        assert_eq!(poisson_quantile(0.0, 0.99), 0);
        // A large mean does not underflow: the quantile is near the mean
        // plus 2.33 standard deviations (1000 + 73.6).
        let large = poisson_quantile(1000.0, 0.99);
        assert!((1070..=1078).contains(&large), "{large}");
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
        assert_eq!(chart.state(), &RateState::InControl);
        assert_eq!(chart.looked_at(), 60);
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
        let RateState::Signal { point, rule } = chart.state() else {
            panic!("a signal, not {:?}", chart.state());
        };
        assert_eq!(*rule, RateRule::AboveLimit);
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
        assert!((chart.design().unwrap().p0 - 0.2).abs() < 1e-12);
        assert_eq!((chart.reference_points(), chart.looked_at()), (40, 5));
        assert_eq!(chart.state(), &RateState::InControl);
        // The baseline covers the first forty points: at 0 s to 39 s.
        let range = chart.reference_range().unwrap();
        assert_eq!(
            (range.first(), range.last()),
            (Timestamp::from_millis(1), Timestamp::from_millis(39_001))
        );
    }

    #[test]
    fn a_series_shorter_than_its_reference_is_too_short() {
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        let chart =
            RateChart::of(&rate_series(&[true; 5]), &ReferencePeriod::First(30), &spec).unwrap();
        assert_eq!(chart.state(), &RateState::TooShort { have: 5, need: 31 });
    }

    #[test]
    fn a_default_baseline_of_a_short_series_is_half_of_it_and_says_so() {
        use crate::domain::chart::{Bounds, Chosen, DefaultCount};
        let default = ReferencePeriod::Default(DefaultCount::Tenth(Bounds::new(100, 1000)));
        // 74 points, one failure in five: a tenth is 7, held at the least
        // of 100, and half the series is 37.
        let verdicts: Vec<bool> = (0..74).map(|i| i % 5 != 0).collect();
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        let chart = RateChart::of(&rate_series(&verdicts), &default, &spec).unwrap();
        assert_eq!((chart.reference_points(), chart.looked_at()), (37, 37));
        let fitted = chart.default_baseline().unwrap();
        assert!(fitted.shortened());
        assert_eq!((fitted.count(), fitted.chosen()), (100, Chosen::Least));
        // The rest fails as the baseline does: not far.
        assert_eq!(fitted.far(), None);
        // Half of 30 is under the 20 points p0 needs: too short, needs 40.
        let short = RateChart::of(&rate_series(&[true; 30]), &default, &spec).unwrap();
        assert_eq!(short.state(), &RateState::TooShort { have: 30, need: 40 });
        assert!(short.default_baseline().unwrap().refused());
        // 3000 points: a tenth, 300, as it is.
        let long: Vec<bool> = (0..3000).map(|i| i % 5 != 0).collect();
        let chart = RateChart::of(&rate_series(&long), &default, &spec).unwrap();
        assert_eq!((chart.reference_points(), chart.looked_at()), (300, 2700));
        assert_eq!(chart.default_baseline().unwrap().chosen(), Chosen::Tenth);
    }

    #[test]
    fn a_default_baseline_far_from_the_rest_of_the_series_says_so_and_a_declared_one_does_not() {
        use crate::domain::chart::{Bounds, DefaultCount};
        let default = ReferencePeriod::Default(DefaultCount::Tenth(Bounds::new(100, 1000)));
        // 1000 points: the default baseline is the first 100, one failure
        // in five (20 of 100, whose 99% Wilson interval is about [0.117,
        // 0.320]); the 900 after it fail one in two (0.5): far.
        let verdicts: Vec<bool> = (0..1000)
            .map(|i| if i < 100 { i % 5 != 0 } else { i % 2 != 0 })
            .collect();
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        let chart = RateChart::of(&rate_series(&verdicts), &default, &spec).unwrap();
        let far = chart.default_baseline().unwrap().far().unwrap();
        assert!((far.rest() - 0.5).abs() < 1e-12);
        assert!(far.interval().lower < 0.2 && far.interval().upper < 0.5);
        // The same baseline given by hand is the same chart and is never
        // read against the rest: a declared baseline is left alone.
        let declared =
            RateChart::of(&rate_series(&verdicts), &ReferencePeriod::First(100), &spec).unwrap();
        assert_eq!(declared.default_baseline(), None);
        assert_eq!(declared.state(), chart.state());
        assert_eq!(declared.reference_points(), 100);
    }

    /// Two hundred points at one failure in five, then two hundred without
    /// a failure: the rate of failure falls at point 201.
    fn improving() -> Vec<bool> {
        let mut verdicts: Vec<bool> = (0..200).map(|i| i % 5 != 0).collect();
        verdicts.extend(vec![true; 200]);
        verdicts
    }

    fn both_sides(p1: f64, p1_lower: f64) -> CusumSpec {
        CusumSpec::from_keys(
            Some(Rate::new(0.2).unwrap()),
            Sides::Both,
            Some(Rate::new(p1).unwrap()),
            Some(Rate::new(p1_lower).unwrap()),
            None,
        )
        .unwrap()
    }

    #[test]
    fn a_series_that_improves_signals_on_the_lower_side_near_the_change_and_not_above() {
        let chart = RateChart::of(
            &rate_series(&improving()),
            &ReferencePeriod::First(0),
            &both_sides(0.4, 0.1),
        )
        .unwrap();
        // The upper statistic climbs 2 steps at each failure and falls back
        // to 0 over the four successes after it; it never signals.
        let upper_side = chart.side(Side::Upper).unwrap();
        assert_eq!(upper_side.signals.as_ref().unwrap().count, 0);
        // The lower statistic is at most 4 steps before point 201 (a failure
        // takes 6 away), then climbs one step a point until it passes its
        // limit.
        let lower = chart.side(Side::Lower).unwrap();
        let first = lower
            .signals
            .as_ref()
            .unwrap()
            .list
            .first()
            .cloned()
            .unwrap();
        assert_eq!(first.rule, RateRule::LowerAboveLimit);
        assert!(
            first.point.number > 200 && first.point.number <= 250,
            "{first:?}"
        );
        // The state of the chart names that first signal.
        assert_eq!(
            chart.state(),
            &RateState::Signal {
                point: first.point.clone(),
                rule: RateRule::LowerAboveLimit
            }
        );
        // The chart's list holds the lower side's signals, and nothing else.
        let merged = chart.signals().unwrap();
        assert_eq!(merged.count, lower.signals.as_ref().unwrap().count);
        assert!(
            merged
                .list
                .iter()
                .all(|raised| raised.rule == RateRule::LowerAboveLimit)
        );
        // An upper side alone sees nothing.
        let alone = RateChart::of(
            &rate_series(&improving()),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap();
        assert_eq!(alone.state(), &RateState::InControl);
    }

    #[test]
    fn a_series_in_control_reads_its_count_against_the_count_expected() {
        let verdicts: Vec<bool> = (0..2000).map(|i| i % 5 != 0).collect();
        let chart = RateChart::of(
            &rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &both_sides(0.4, 0.1),
        )
        .unwrap();
        assert_eq!(chart.state(), &RateState::InControl);
        let upper_arl = upper(&chart).design.arl0_reached;
        let lower_arl = chart.side(Side::Lower).unwrap().design.arl0_reached;
        let expected = 2000.0 / upper_arl + 2000.0 / lower_arl;
        let read = chart.false_signals().unwrap();
        assert!((read.expected() - expected).abs() < 1e-9, "{read:?}");
        assert_eq!(read.count(), 0);
        assert_eq!(read.points(), 2000);
        assert_eq!(read.reading(), ChanceReading::Within);
        assert_eq!(read.at_most(), poisson_quantile(expected, CHANCE_LEVEL));
        // Each side reads its own count against its own run length.
        let side = upper(&chart).false_signals.unwrap();
        assert!((side.expected() - 2000.0 / upper_arl).abs() < 1e-9);
    }

    #[test]
    fn a_count_above_the_quantile_reads_as_more_than_chance() {
        // 1000 points at an ARL of 500 expect 2 false signals; at most 6 at
        // 99% (the quantile above); 7 is more than chance gives.
        let within = FalseSignals::of(1000, 500.0, 6);
        assert_eq!(
            (within.at_most(), within.reading()),
            (6, ChanceReading::Within)
        );
        assert_eq!(
            FalseSignals::of(1000, 500.0, 7).reading(),
            ChanceReading::Above
        );
    }

    #[test]
    fn a_rate_reference_period_that_holds_too_few_points_says_so() {
        // The points are at 1, 1001, 2001, ...: four of them are before
        // 4001, the moment of the fifth, which is looked at.
        let spec =
            CusumSpec::new(ReferenceRate::FromReference, Rate::new(0.4).unwrap(), 370.0).unwrap();
        let chart = RateChart::of(
            &rate_series(&[true; 30]),
            &ReferencePeriod::Until(Timestamp::from_millis(4001)),
            &spec,
        )
        .unwrap();
        assert_eq!(
            chart.state(),
            &RateState::ReferenceTooShort { have: 4, need: 20 }
        );
        assert!(chart.design().is_none());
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
        let RateState::Signal { point: first, .. } = chart.state() else {
            panic!("a signal, not {:?}", chart.state());
        };
        let signals = chart.signals().cloned().unwrap();
        assert!(signals.count >= 2, "{signals:?}");
        let latest = signals.latest.unwrap();
        assert!(latest.point.number > first.number && latest.point.number <= 60);
        assert_eq!(signals.at_end, AtEnd::InControl);
        // The forty successes at the end bring the statistic back to 0.
        assert_eq!(upper(&chart).end_statistic, Some(0.0));
        // The first signal is the one a chart that stopped would report.
        let mut stopped = vec![true; 20];
        stopped.extend(vec![false; 20]);
        let alone = RateChart::of(
            &rate_series(&stopped),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap();
        assert_eq!(alone.state(), chart.state());
        assert_eq!(upper(&alone).statistic, upper(&chart).statistic);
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
        let signals = chart.signals().cloned().unwrap();
        assert_eq!((signals.count, signals.latest), (0, None));
        assert_eq!(signals.at_end, AtEnd::InControl);
        // Each failure moves the statistic up 2 steps and the four successes
        // after it bring it back to 0, where the series ends.
        assert_eq!(upper(&chart).end_statistic, Some(0.0));
    }

    #[test]
    fn a_rate_chart_keeps_every_signal_and_the_list_is_as_long_as_the_count() {
        let mut verdicts = vec![true; 20];
        verdicts.extend(vec![false; 40]);
        let chart = RateChart::of(
            &rate_series(&verdicts),
            &ReferencePeriod::First(0),
            &declared(0.2, 0.4, 370.0),
        )
        .unwrap();
        let rate = chart.signals().unwrap();
        assert!(rate.count >= 2);
        assert_eq!(rate.list.len(), rate.count);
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
