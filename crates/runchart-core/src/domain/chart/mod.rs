//! Control charts: whether a series is in control, or shows a signal.
//!
//! ```text
//! series ──(reference period)──► reference points │ points looked at
//!                                      │                   │
//!                         limits, fixed from here          ▼
//!                                      └──────────► in control / a signal
//! ```
//!
//! The module is split by method: the Bernoulli CUSUM of a rate
//! (`cusum`), the p chart of a rate over periods (`p_chart`), XmR of a value
//! (`xmr`), and the signals and episodes every chart counts (`signals`).
//! What they share (the reference period, the sides, the errors, the state
//! of a rate chart) is defined here, and every type is used through this
//! module (`crate::domain::chart::RateChart`).
//!
//! Invariants:
//!
//! - the limits come from the declared [`ReferencePeriod`] and do not move
//!   with new points; taking a new reference is a change of the definition.
//!   A baseline left to the default ([`ReferencePeriod::Default`]) is the
//!   exception, and says so: see [The default baseline](#the-default-baseline);
//! - the baseline of a moment ([`ReferencePeriod::Until`]) is the units
//!   strictly before it, as `--until` reads a moment and as
//!   [`Slice::split_at`](crate::domain::slice::Slice::split_at) splits one: a
//!   unit at the moment is looked at, not part of the baseline. For a p
//!   chart it is the periods that end at or before the moment; the period
//!   that holds the moment is looked at. One convention for every chart and
//!   every source of a moment (the definitions file, `--baseline-until`);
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
//!   ([`DEFAULT_EPISODE_GAP`] when none is declared);
//! - every chart reports the window its baseline covers (the number of
//!   reference points and the [`TimeRange`](crate::domain::period::TimeRange)
//!   of their moments) beside the centre it gave: `p0` for a CUSUM, the
//!   centre line for XmR, the pooled rate for a p chart;
//! - the parts of a drawn chart that depend on each other are built
//!   together, by the chart's own constructor, and read through accessors:
//!   the signals and the false signals of a [`RateChart`] are those of its
//!   sides, the reading of [`FalseSignals`] is that of its count against its
//!   quantile, and the lower limit of [`PeriodLimits`] is never above its
//!   upper limit.
//!
//! # The default baseline
//!
//! A chart named on the command line without a declared window takes the
//! baseline [`ReferencePeriod::Default`] with the count of its method
//! ([`DefaultCount`]): a tenth of the series (rounded down) held between two
//! bounds, or a fixed count. The first `count` points (of a p chart:
//! periods) are the baseline, or half the series, rounded down, when the
//! series holds fewer than twice as many, so that a new series is charted
//! before it has `2 × count` points. Never fewer than the method needs (the
//! floor: [`MIN_REFERENCE_RATE`] points for a CUSUM that takes `p0` from the
//! baseline and none when `p0` is declared, [`MIN_REFERENCE_VALUE`] for XmR,
//! one period for a p chart): when half the series is below the floor, the
//! chart is too short, and needs twice the floor. A default baseline moves
//! as records are added (a tenth of a longer series is a longer baseline,
//! up to its bound, and a shortened one grows until the series holds
//! `2 × count` points); the chart says how its count was chosen
//! ([`Chosen`]) and when it was shortened ([`DefaultBaseline`]), and a
//! declared baseline does not move and is never changed by these rules.
//! The analysis `xmr` given no `reference` takes the same default as a
//! chart of a value ([`DEFAULT_BASELINE_VALUE`]), and its finding says in a
//! note how the count was chosen
//! ([`DefaultBaseline::chosen_words`]).
//!
//! ```text
//! Default(rule), n points, floor f:
//!   count = rule of n: a tenth of n held within [least, most], or fixed
//!   used  = min(count, n / 2)
//!   used < f      ──► too short: needs 2 f points
//!   used < count  ──► shortened: the limits move until n >= 2 count
//!   otherwise     ──► the first count points, as First(count)
//! ```
//!
//! The centre of a default baseline of a CUSUM is read against the rest of
//! the series: when the rate over the points after the baseline lies
//! outside the 99% Wilson interval of the baseline's rate ([`wilson_at`]
//! with [`Z_99`]), the baseline is far from the rest of the series
//! ([`FarCentre`]), and the chart says so and names how to give a baseline.
//! Known limit: XmR gets no such reading. Whether the mean of the rest lies
//! outside what the baseline's limits allow for a mean of that many points
//! is a question of its own, not designed here. Known limit: a p chart gets
//! none either. The pooled Wilson interval of all its reference units is
//! narrow with thousands of units a period, the very case Laney's limits
//! are for, so the note would be given almost always; a reading of the
//! periods themselves is not designed here.
//!
//! # Where a chart came from
//!
//! A chart is built from the definitions file or from the command line
//! ([`ChartOrigin`]), and a refusal names what the reader changes where the
//! chart came from: the options (`--baseline-first`, `--baseline-until`,
//! `--param period=`, …) for a chart of the command line, the keys
//! (`reference`, `period`, …) for one of the file. The words of each
//! [`Setting`] are written in [`ChartOrigin::name`] and nowhere else; the
//! names of the command-line options there repeat those of the command's
//! definition, so a renamed option is changed in both together. Each
//! refusal names the settings that change it: [`ChartError::settings`],
//! [`REFERENCE_SETTINGS`] and [`PERIOD_REFERENCE_SETTINGS`].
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
//! ([`SideChart::end_statistic`]).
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
//! # A rate: the Bernoulli CUSUM, on one side or both
//!
//! For binary results that arrive one at a time (after Reynolds and Stoumbos
//! 1999, Journal of Quality Technology 31(1)). A failure counts as 1. The
//! upper side watches for a rise of the rate of failure from `p0` to `p1`,
//! the lower side for a fall from `p0` to `p1_lower`; a chart watches one of
//! them or both ([`Watch`]), and each side has its own design, statistic,
//! signals and restart:
//!
//! ```text
//! upper:  C_t = max(0, C_{t-1} + x_t - k),   k from (p0, p1),        p0 < p1
//! lower:  D_t = max(0, D_{t-1} + k - x_t),   k from (p0, p1_lower),  p1_lower < p0
//! k     = ln((1-p0)/(1-p1)) / ln(p1(1-p0) / (p0(1-p1)))   (the same formula)
//! signal on a side when its statistic is above its own limit h
//! ```
//!
//! A rate to detect that a definition leaves out is the default shift: the
//! odds of failure doubled for the upper side (`p1 = 2 p0 / (1 + p0)`) and
//! halved for the lower side (`p1_lower = p0 / (2 - p0)`) ([`Shift`]).
//!
//! The statistic moves on a grid: `k` is replaced by a reference value
//! `k_used = a/m` for whole `a` and `m`, `0 < a < m`, and the statistic is
//! counted in steps of `1/m`:
//!
//! ```text
//! upper side:  a failure moves it up m - a steps, a success down a
//! lower side:  a success moves it up a steps,     a failure down m - a
//! ```
//!
//! A side detects its shift only when `k_used` lies strictly between its
//! two rates (the drift of the statistic is then negative at `p0` and
//! positive at the rate to detect), so `k_used` is chosen in that interval:
//!
//! 1. `1/m` with `m = round(1/k)`, at least 2, when it lies strictly between
//!    the two rates: the reference value of Reynolds and Stoumbos for a small
//!    `p0`, and the one every design took before the rule below was added;
//! 2. otherwise `a/m` for the smallest `m` from 2 up to [`MAX_GRID`] for
//!    which a whole `a` puts `a/m` strictly between the two rates, `a` the
//!    nearest such to `m k`. This is the case of a `k` above 1/2 (a `p0`
//!    above about 0.6 on the lower side), and of two rates close together on
//!    one side of 1/2, where `1/m` would fall outside them and the side
//!    could never detect its shift;
//! 3. no such `a/m` up to [`MAX_GRID`]: the side is refused
//!    ([`ChartError::NoReferenceValue`]); the rates are too close together
//!    or too close to 0 for a grid this fine.
//!
//! The signal of the lower side is a rise of its own statistic, and it says
//! the rate of failure fell.
//!
//! The average number of observations to a false signal (the in-control
//! average run length, ARL) of a side is computed from the Markov chain of
//! its statistic (Brook and Evans 1972, Biometrika 59(3): 539-549): the
//! states are the steps of the grid from 0 to the limit, each moving up or
//! down by the whole steps above, the chain is run from 0 at `p0`, and the
//! ARL is the sum over `t` of the probability that no signal came in the
//! first `t` observations. Because the statistic moves on the grid, the
//! chain holds every state it can take and the ARL is exact for `k_used`,
//! not an approximation; the sum is stopped once the chance of no signal is
//! below `10^-12`. `h` is the smallest limit whose ARL reaches the target.
//! Because the grid is discrete the target is rarely met exactly; the value
//! reached is part of the [`CusumDesign`].
//!
//! # The false signals to expect
//!
//! After a signal a side starts again at 0, so in control its signals are a
//! renewal process whose mean gap is the ARL reached. Over `n` points looked
//! at, a side is expected to give `n / ARL` false signals (the elementary
//! renewal theorem: exact as `n` grows, and an overstatement of at most one
//! signal for a short series, since no signal can come before the
//! statistic has climbed to the limit). A chart that watches both sides
//! expects the sum of the two. The count is read against the 99% quantile of
//! a Poisson distribution with that mean ([`FalseSignals`],
//! [`poisson_quantile`]): a count at or below it is within what chance
//! gives at this run length; one above it is more than chance gives. False
//! signals are rare and nearly independent at an ARL of hundreds, which is
//! what the Poisson reading rests on; at a small ARL it is rougher.
//!
//! # A rate over periods: the p chart
//!
//! For a rate grouped by a derived period
//! ([`DerivedKey`](crate::domain::period::DerivedKey): `@day`, `@week`,
//! `@month`). A unit's period is that of its latest trial, as for `--where
//! @day=...` and `report --by @day`, read at the slice's offset. The rate of
//! a period is the share of its units judged good:
//!
//! ```text
//! centre  p = good / units over the reference periods (pooled), 0 < p < 1
//! limits  of a period with n units: p ± 3 sqrt(p (1 - p) / n), clipped to [0, 1]
//! signal  the rate of a period looked at above its upper limit or below its lower
//! ```
//!
//! These are the three-sigma limits of the p chart with a variable sample
//! size (NIST/SEMATECH e-Handbook of Statistical Methods, 6.3.3.2): the
//! normal approximation of the binomial with the centre rate and the
//! period's own count, so a small period has wide limits and a large one
//! narrow limits. The reference is a number of whole periods
//! ([`ReferencePeriod::First`]) or the periods that end at or before a
//! moment ([`ReferencePeriod::Until`]); it needs at least
//! [`MIN_REFERENCE_RATE`] units. A reference whose units were all judged
//! good (a centre of 1) or all bad (a centre of 0) has no variation: its
//! limits would be the centre itself, and one unit off it in any later
//! period would signal. Such a chart is refused
//! ([`ChartError::NoVariation`]), as the CUSUM refuses a `p0` of 0
//! ([`ChartError::RateOrder`]): take a longer baseline, one that holds both
//! verdicts. A period looked at with fewer units than the declared minimum
//! ([`DEFAULT_MIN_UNITS`] unless declared) is shown with its limits and is
//! not judged: it raises no signal and does not change the state at the
//! end. The signals and episodes are those of the other charts, with
//! periods for points.
//!
//! ## Laney's p′ limits
//!
//! The binomial limits hold only the variation within a period. With
//! thousands of units a period they are a fraction of a point wide, and
//! the variation from one period to the next (which the binomial does not
//! hold) makes most periods signal. Laney's p′ chart (Laney 2002, Quality
//! Engineering 14(4)) widens them by the variation between the periods of
//! the reference:
//!
//! ```text
//! z_i   = (p_i - p) / sqrt(p (1 - p) / n_i)       each judged reference period i
//! s     = mean |z_i - z_(i-1)| / 1.128            consecutive judged periods
//! limits of a period of n units: p ± 3 s sqrt(p (1 - p) / n), clipped to [0, 1]
//! ```
//!
//! A judged reference period is one with at least `min_units` units; a
//! period under it takes no part in the scale `s`. The key `limits`
//! ([`LimitsChoice`]) chooses: `"binomial"`, `"laney"`, or `"auto"` (the
//! default), which takes Laney's limits when the reference holds at least
//! [`LANEY_AUTO_PERIODS`] judged periods and the binomial ones otherwise,
//! and the chart says which it took and why ([`LimitsUsed`]). `"laney"`
//! asked of a reference with fewer than [`MIN_LANEY_PERIODS`] judged periods
//! is refused ([`ChartError::TooFewForLaney`]), and a scale of 0 (every `z`
//! the same, decided on the counts, not in floating point) is refused as a
//! baseline with no variation is ([`ChartError::NoScale`]).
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
//! A value cannot be negative ([`Amount`](crate::domain::fact::Amount)), so
//! the lower limit of a value is never below 0: a lower limit computed below
//! 0 is held at 0, and the limits record that it was
//! ([`XmrLimits::lower_held_at_zero`]) and the limit as computed
//! ([`XmrLimits::lower_computed`]).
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
//!
//! A chart on the linear scale does not move to the log scale by itself. It
//! reads its count of points to look at against what chance gives
//! ([`XMR_CHANCE_RATE`] a point, at the 99% quantile of the count, as a
//! rate chart reads its signals), and when the count is above that it draws
//! the same series and baseline on the log scale and reads that count the
//! same way. More than chance gives on the linear scale and no more than
//! chance gives on the log scale is how a long tail reads
//! ([`LogScaleReading`]): the chart then carries the two readings, and a
//! view names the log scale. A count above chance on both scales is a
//! baseline of few points or a level that moved, and carries nothing. The
//! log scale leaves the values of 0 out, so the linear chart also has to
//! be above chance among the values above 0: a value that fell to 0 is
//! what the linear chart found, and carries nothing either. The reading is
//! a pointer: it misses a long tail on a short series, and values that
//! vary evenly get it now and then by chance.
//!
//! ```text
//! linear chart ──► count > chance? ──no──► nothing
//!                        │ yes
//!                        ▼
//!                  the series on the log scale ──► count > chance? ──yes──► nothing
//!                                                        │ no
//!                                                        ▼
//!                                                  LogScaleReading (a note; no limit changes)
//! ```
//!
//! # Reading the keys of a chart
//!
//! The keys of each method are read by the method's own inputs, the one
//! place each is read: [`CusumSpec::from_params`] (`side`, `p1`,
//! `p1_lower`, `p0`, `arl0`), [`PeriodSpec::from_params`] (`period`,
//! `min_units`, `limits`) and [`Scale::from_params`] (`scale`). Which method a set of
//! keys makes is decided by
//! [`ChartDefinition::from_keys`](crate::domain::definitions::ChartDefinition::from_keys).

use std::fmt;

use super::estimate::{Interval, Z_99, wilson_at};
use super::fact::{Rate, Timestamp};
use super::metric::Point;

mod cusum;
mod p_chart;
mod signals;
mod xmr;

pub use cusum::{
    ChanceReading, CusumDesign, CusumSpec, FalseSignals, NoSideNamed, RateChart, SideChart,
    poisson_quantile,
};
pub use p_chart::{
    LimitsChoice, LimitsUsed, PChart, PeriodLimits, PeriodRow, PeriodSpec, PeriodStanding, Spread,
};
pub use signals::{
    AtEnd, DEFAULT_EPISODE_GAP, Episode, Raised, RateRule, SignalPoint, Signals, ValueRule,
    episodes,
};
pub use xmr::{LogScaleReading, Scale, ValueChart, ValueState, XMR_CHANCE_RATE, XmrLimits};

/// The baseline of a chart named on the command line without a declared
/// window, for a CUSUM of a rate: its first points, a tenth of the series
/// held between 100 and 1000, or half a series shorter than twice as many
/// ([`ReferencePeriod::Default`]). On a long series a tenth is its first
/// stretch of some length, not of a few minutes; a baseline that must not
/// move is given with `--baseline-first` or `--baseline-until`.
pub const DEFAULT_BASELINE_RATE: DefaultCount = DefaultCount::Tenth(Bounds::new(100, 1000));
/// The baseline of a chart named on the command line without a declared
/// window, for XmR: a tenth of the series held between 20 and 100, as
/// [`DEFAULT_BASELINE_RATE`] is for a CUSUM. The analysis `xmr` takes the
/// same one when its `reference` is left out, from `analyse` and from the
/// definitions file alike.
pub const DEFAULT_BASELINE_VALUE: DefaultCount = DefaultCount::Tenth(Bounds::new(20, 100));
/// The baseline of a chart named on the command line without a declared
/// window, for a p chart: its first 12 periods, or half fewer than 24.
pub const DEFAULT_BASELINE_PERIODS: DefaultCount = DefaultCount::Fixed(12);

/// The reference points a rate chart needs when it takes `p0` from them;
/// the reference units a p chart needs for its centre.
pub const MIN_REFERENCE_RATE: usize = 20;
/// The reference points an XmR chart needs.
pub const MIN_REFERENCE_VALUE: usize = 8;
/// The reference periods a p chart needs: its centre comes from at least one
/// whole period.
pub const MIN_REFERENCE_PERIODS: usize = 1;
/// Points in a row on one side of the centre line that make a signal.
pub const RUN_LENGTH: usize = 8;
/// The judged reference periods from which `limits = "auto"` takes Laney's
/// p′ limits for a p chart; below it, the binomial ones.
pub const LANEY_AUTO_PERIODS: usize = 6;
/// The judged reference periods Laney's p′ limits need: one moving range of
/// `z` takes two.
pub const MIN_LANEY_PERIODS: usize = 2;

/// The largest target average number of observations to a false signal. The
/// average a limit gives is summed until the chance of no signal is
/// negligible, which takes a number of steps in proportion to it; above this
/// the sum would be cut short and the value reached would be understated.
pub const MAX_ARL0: f64 = 10_000.0;

/// The average number of observations to a false signal of a Bernoulli
/// CUSUM whose definition does not give `arl0`.
pub const DEFAULT_ARL0: f64 = 370.0;

/// The level of the Poisson quantile the count of signals is read against.
pub const CHANCE_LEVEL: f64 = 0.99;

/// The units a period of a p chart needs to be judged, when the definition
/// declares no other count.
pub const DEFAULT_MIN_UNITS: u64 = 20;

/// The largest grid of a Bernoulli CUSUM: the steps of its statistic to a
/// unit, the `m` of its reference value `a/m`. A side whose two rates hold
/// no `a/m` with `m` up to this is refused
/// ([`ChartError::NoReferenceValue`]).
pub const MAX_GRID: usize = 1000;

/// The part of a series the limits are computed from: the baseline.
///
/// A moment ([`ReferencePeriod::Until`]) is read as `--until` reads it: the
/// baseline is the units strictly before it, and a unit at the moment is
/// the first one looked at. For a p chart, the baseline is the periods that
/// end at or before the moment: the period that holds the moment is looked
/// at, whatever part of it lies before the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReferencePeriod {
    /// The first points of the series, this many (for a p chart: the first
    /// periods).
    First(usize),
    /// Every point strictly before this moment (for a p chart: the periods
    /// that end at or before it).
    Until(Timestamp),
    /// The baseline of a chart that declares none: the first points of the
    /// series, as many as the rule gives for the series, or half the series
    /// (rounded down) when it holds fewer than twice as many, never fewer
    /// than the method needs; see [The default
    /// baseline](crate::domain::chart#the-default-baseline).
    Default(DefaultCount),
}

/// Two bounds of a count, the least never above the most. Made only by
/// [`Bounds::new`], which orders them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    least: usize,
    most: usize,
}

impl Bounds {
    /// The bounds of two counts, in either order.
    #[must_use]
    pub const fn new(one: usize, other: usize) -> Self {
        if one <= other {
            Self {
                least: one,
                most: other,
            }
        } else {
            Self {
                least: other,
                most: one,
            }
        }
    }

    /// The least count.
    #[must_use]
    pub fn least(self) -> usize {
        self.least
    }

    /// The most count.
    #[must_use]
    pub fn most(self) -> usize {
        self.most
    }
}

/// The count a default baseline asks for, by the length of the series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultCount {
    /// A tenth of the series, rounded down, held within the bounds.
    Tenth(Bounds),
    /// This many, whatever the length of the series.
    Fixed(usize),
}

/// How the count of a default baseline was chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chosen {
    /// A tenth of the series.
    Tenth,
    /// A tenth of the series was below the least count: the least.
    Least,
    /// A tenth of the series was above the most count: the most.
    Most,
    /// The fixed count of the method.
    Fixed,
}

impl DefaultCount {
    /// The count the rule asks for of a series of `series` points (of a p
    /// chart: periods), and how it was chosen. The one place the rule is
    /// applied.
    #[must_use]
    pub fn of(self, series: usize) -> (usize, Chosen) {
        match self {
            Self::Fixed(count) => (count, Chosen::Fixed),
            Self::Tenth(bounds) => {
                let tenth = series / 10;
                if tenth < bounds.least {
                    (bounds.least, Chosen::Least)
                } else if tenth > bounds.most {
                    (bounds.most, Chosen::Most)
                } else {
                    (tenth, Chosen::Tenth)
                }
            }
        }
    }

    /// The smallest count the rule can ask for, whatever the series.
    #[must_use]
    pub fn least(self) -> usize {
        match self {
            Self::Fixed(count) => count,
            Self::Tenth(bounds) => bounds.least,
        }
    }
}

/// The reference points, and the points looked at after them.
type Parts<'a, T> = (&'a [Point<T>], &'a [Point<T>]);

/// Where the reference ends in a series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// The reference is the first this many points (or periods).
    At(usize),
    /// The series does not hold the reference yet: it needs this many
    /// points (or periods).
    Short(usize),
}

impl ReferencePeriod {
    /// Where the reference ends among `units` points (or periods), for a
    /// method that needs `floor` of them in its reference; `until` counts
    /// the units that belong to the reference of a moment. With the
    /// default, how it was fitted to the series.
    fn cut(
        &self,
        units: usize,
        floor: usize,
        until: impl FnOnce(Timestamp) -> usize,
    ) -> (Cut, Option<DefaultBaseline>) {
        match self {
            Self::First(count) if *count <= units => (Cut::At(*count), None),
            Self::First(count) => (Cut::Short((*count).max(floor) + 1), None),
            Self::Until(moment) => (Cut::At(until(*moment).min(units)), None),
            Self::Default(rule) => {
                let fitted = DefaultBaseline::fit(*rule, units, floor);
                if fitted.refused() {
                    (Cut::Short(fitted.need()), Some(fitted))
                } else {
                    (Cut::At(fitted.used()), Some(fitted))
                }
            }
        }
    }

    /// Splits the points into the reference and the points looked at, for
    /// a method that needs `floor` reference points: the points strictly
    /// before the moment of [`ReferencePeriod::Until`]. `Err` with the
    /// points the series needs when it does not yet hold the whole
    /// reference; with the default, how it was fitted.
    fn split<'a, T>(
        &self,
        points: &'a [Point<T>],
        floor: usize,
    ) -> (Result<Parts<'a, T>, usize>, Option<DefaultBaseline>) {
        let (cut, fitted) = self.cut(points.len(), floor, |moment| {
            points.partition_point(|point| point.at < moment)
        });
        let parts = match cut {
            Cut::At(at) => points.split_at_checked(at).ok_or(at + 1),
            Cut::Short(need) => Err(need),
        };
        (parts, fitted)
    }

    /// Whether the period can hold `need` points: a count declared below
    /// `need` never can, whatever the series grows to, and a default whose
    /// least count is below it neither.
    #[must_use]
    pub fn can_hold(&self, need: usize) -> bool {
        match self {
            Self::First(count) => *count >= need,
            Self::Default(rule) => rule.least() >= need,
            Self::Until(_) => true,
        }
    }
}

/// The centre of a default baseline of a CUSUM read against the rest of the
/// series: the 99% Wilson interval of the baseline's rate and the rate over
/// the points after it, which lies outside the interval. Made only by
/// [`FarCentre::of`], so one that exists is far.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FarCentre {
    interval: Interval,
    rest: f64,
}

impl FarCentre {
    /// The reading of `counted` of `total` in the baseline against
    /// `rest_counted` of `rest_total` after it (the same thing counted:
    /// failures for a CUSUM, units judged good for a p chart). `Some` when
    /// the rate after lies outside the 99% Wilson interval of the
    /// baseline's; `None` when it lies inside, or either part holds nothing.
    #[must_use]
    pub fn of(
        (counted, total): (u64, u64),
        (rest_counted, rest_total): (u64, u64),
    ) -> Option<Self> {
        if rest_total == 0 || rest_counted > rest_total {
            return None;
        }
        let interval = wilson_at(counted, total, Z_99)?;
        let rest = rest_counted as f64 / rest_total as f64;
        (rest < interval.lower || rest > interval.upper).then_some(Self { interval, rest })
    }

    /// The 99% Wilson interval of the baseline's rate.
    #[must_use]
    pub fn interval(&self) -> Interval {
        self.interval
    }

    /// The rate over the points after the baseline.
    #[must_use]
    pub fn rest(&self) -> f64 {
        self.rest
    }
}

/// How a default baseline ([`ReferencePeriod::Default`]) was fitted to a
/// series: the count it asked for and how that was chosen, the count it
/// took, the points (of a p chart: periods) of the series, the floor of the
/// method, and, for a CUSUM, whether its centre is far from the rest of the
/// series. Made only when a chart is drawn; see [The default
/// baseline](crate::domain::chart#the-default-baseline).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DefaultBaseline {
    count: usize,
    chosen: Chosen,
    used: usize,
    series: usize,
    floor: usize,
    far: Option<FarCentre>,
}

impl DefaultBaseline {
    /// The default of `rule` fitted to a series of `series` points for a
    /// method that needs `floor`: `min(count, series / 2)`.
    fn fit(rule: DefaultCount, series: usize, floor: usize) -> Self {
        let (count, chosen) = rule.of(series);
        Self {
            count,
            chosen,
            used: count.min(series / 2),
            series,
            floor,
            far: None,
        }
    }

    /// The baseline with its centre read against the rest of the series
    /// ([`FarCentre::of`]): `baseline` and `rest` are each the count of the
    /// thing counted and the total.
    fn read_against(self, baseline: (u64, u64), rest: (u64, u64)) -> Self {
        Self {
            far: FarCentre::of(baseline, rest),
            ..self
        }
    }

    /// How the count asked for was chosen.
    #[must_use]
    pub fn chosen(&self) -> Chosen {
        self.chosen
    }

    /// How the count asked for was chosen, in words: `a tenth of the
    /// series`, with `at least <n>` or `at most <n>` when a bound of the
    /// rule held it, or `the default` for a fixed count. The one place they
    /// are written, for the line of a chart and the note of a finding.
    #[must_use]
    pub fn chosen_words(&self) -> String {
        match self.chosen {
            Chosen::Tenth => "a tenth of the series".to_owned(),
            Chosen::Least => format!("a tenth of the series, at least {}", self.count),
            Chosen::Most => format!("a tenth of the series, at most {}", self.count),
            Chosen::Fixed => "the default".to_owned(),
        }
    }

    /// The centre far from the rest of the series; `None` when it is not
    /// far, or was not read (XmR, a p chart, or a chart not drawn).
    #[must_use]
    pub fn far(&self) -> Option<FarCentre> {
        self.far
    }

    /// The count the default asks for.
    #[must_use]
    pub fn count(&self) -> usize {
        self.count
    }

    /// The count it took: the count asked for, or half the series.
    #[must_use]
    pub fn used(&self) -> usize {
        self.used
    }

    /// The points (of a p chart: periods) of the series.
    #[must_use]
    pub fn series(&self) -> usize {
        self.series
    }

    /// The points the method needs in its reference.
    #[must_use]
    pub fn floor(&self) -> usize {
        self.floor
    }

    /// Whether the baseline took fewer than the count asked for: its limits
    /// move as records are added, until the series holds twice the count.
    #[must_use]
    pub fn shortened(&self) -> bool {
        self.used < self.count
    }

    /// Whether half the series is below the floor: the chart is too short.
    #[must_use]
    pub fn refused(&self) -> bool {
        self.used < self.floor
    }

    /// The points the series needs before half of it reaches the floor.
    #[must_use]
    pub fn need(&self) -> usize {
        self.floor.saturating_mul(2)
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

/// One side of a CUSUM of a rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// Watches for a rise of the rate of failure.
    Upper,
    /// Watches for a fall of the rate of failure.
    Lower,
}

impl Side {
    /// The side as written: `upper` or `lower`.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Upper => "upper",
            Self::Lower => "lower",
        }
    }
}

/// The sides a definition asks a CUSUM to watch: the choice, before each
/// side has what it needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sides {
    /// The upper side only: a rise of the rate of failure.
    #[default]
    Upper,
    /// The lower side only: a fall of the rate of failure.
    Lower,
    /// Both sides, each with its own statistic.
    Both,
}

impl Sides {
    /// The choice of a name: `"upper"`, `"lower"` or `"both"`; `None` for
    /// any other. The one place a choice is read from its name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "upper" => Some(Self::Upper),
            "lower" => Some(Self::Lower),
            "both" => Some(Self::Both),
            _ => None,
        }
    }

    /// The name of the choice, as [`Sides::from_name`] reads it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Upper => "upper",
            Self::Lower => "lower",
            Self::Both => "both",
        }
    }
}

/// What each side a chart watches holds: a chart that watches no side cannot
/// be built.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Watch<T> {
    /// The upper side only.
    Upper(T),
    /// The lower side only.
    Lower(T),
    /// Both sides.
    Both {
        /// The upper side.
        upper: T,
        /// The lower side.
        lower: T,
    },
}

impl<T> Watch<T> {
    /// The sides watched with what each holds, the upper side first.
    #[must_use]
    pub fn sides(&self) -> Vec<(Side, &T)> {
        match self {
            Self::Upper(one) => vec![(Side::Upper, one)],
            Self::Lower(one) => vec![(Side::Lower, one)],
            Self::Both { upper, lower } => vec![(Side::Upper, upper), (Side::Lower, lower)],
        }
    }

    /// What a side holds; `None` for a side not watched.
    #[must_use]
    pub fn get(&self, side: Side) -> Option<&T> {
        match (self, side) {
            (Self::Upper(one), Side::Upper) | (Self::Lower(one), Side::Lower) => Some(one),
            (Self::Both { upper, .. }, Side::Upper) => Some(upper),
            (Self::Both { lower, .. }, Side::Lower) => Some(lower),
            (Self::Upper(_), Side::Lower) | (Self::Lower(_), Side::Upper) => None,
        }
    }

    /// What the first side watched holds: the upper side when it is watched.
    #[must_use]
    pub fn first(&self) -> &T {
        match self {
            Self::Upper(one) | Self::Lower(one) => one,
            Self::Both { upper, .. } => upper,
        }
    }

    /// The choice of sides this is.
    #[must_use]
    pub fn choice(&self) -> Sides {
        match self {
            Self::Upper(_) => Sides::Upper,
            Self::Lower(_) => Sides::Lower,
            Self::Both { .. } => Sides::Both,
        }
    }

    /// Each side's value made from what it holds.
    pub fn map<U>(&self, mut make: impl FnMut(Side, &T) -> U) -> Watch<U> {
        match self {
            Self::Upper(one) => Watch::Upper(make(Side::Upper, one)),
            Self::Lower(one) => Watch::Lower(make(Side::Lower, one)),
            Self::Both { upper, lower } => Watch::Both {
                upper: make(Side::Upper, upper),
                lower: make(Side::Lower, lower),
            },
        }
    }

    /// Each side's value made from what it holds, or the first error.
    ///
    /// # Errors
    ///
    /// The first error `make` gives, the upper side first.
    pub fn try_map<U, E>(
        &self,
        mut make: impl FnMut(Side, &T) -> Result<U, E>,
    ) -> Result<Watch<U>, E> {
        Ok(match self {
            Self::Upper(one) => Watch::Upper(make(Side::Upper, one)?),
            Self::Lower(one) => Watch::Lower(make(Side::Lower, one)?),
            Self::Both { upper, lower } => Watch::Both {
                upper: make(Side::Upper, upper)?,
                lower: make(Side::Lower, lower)?,
            },
        })
    }
}

/// The rate of failure a side of a CUSUM is designed to detect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shift {
    /// Declared in the definition (`p1`, `p1_lower`).
    Declared(Rate),
    /// Left out: the odds of failure doubled (upper side) or halved (lower
    /// side) from `p0`.
    Default,
}

impl Shift {
    /// The rate of failure to detect on a side, from the reference rate
    /// `p0`: the rate declared, or the default shift.
    #[must_use]
    pub fn rate(self, side: Side, p0: f64) -> f64 {
        match (self, side) {
            (Self::Declared(rate), _) => rate.get(),
            (Self::Default, Side::Upper) => 2.0 * p0 / (1.0 + p0),
            (Self::Default, Side::Lower) => p0 / (2.0 - p0),
        }
    }
}

/// Where a chart definition came from: what a reader changes to change the
/// chart. See [Where a chart came
/// from](crate::domain::chart#where-a-chart-came-from).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartOrigin {
    /// A `[[chart]]` table of the definitions file: its keys.
    DefinitionsFile,
    /// `chart --metric`: its options and `--param`.
    CommandLine,
}

/// A part of a chart's definition a reader can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// The baseline: `--baseline-first` or `--baseline-until`, the key
    /// `reference`.
    Baseline,
    /// The period of a p chart: `period`.
    Period,
    /// The units a period of a p chart needs to be judged: `min_units`.
    MinUnits,
    /// The limits of a p chart: `limits`.
    Limits,
    /// The log scale of an XmR chart: `scale` with `log`.
    LogScale,
}

/// The settings that lengthen the baseline of a CUSUM or of XmR: the fix of
/// a reference that holds too few points.
pub const REFERENCE_SETTINGS: &[Setting] = &[Setting::Baseline];
/// The settings that give the baseline of a p chart more units: more
/// periods, or longer ones.
pub const PERIOD_REFERENCE_SETTINGS: &[Setting] = &[Setting::Baseline, Setting::Period];

impl ChartOrigin {
    /// A setting in the words of the origin: the option of the command line
    /// or the key of the definitions file. The one place they are written.
    #[must_use]
    pub fn name(self, setting: Setting) -> &'static str {
        match (self, setting) {
            (Self::CommandLine, Setting::Baseline) => "--baseline-first or --baseline-until",
            (Self::CommandLine, Setting::Period) => "--param period=",
            (Self::CommandLine, Setting::MinUnits) => "--param min_units=",
            (Self::CommandLine, Setting::Limits) => "--param limits=",
            (Self::CommandLine, Setting::LogScale) => "--param scale=log",
            (Self::DefinitionsFile, Setting::LogScale) => "scale = \"log\"",
            (Self::DefinitionsFile, Setting::Baseline) => "\"reference\"",
            (Self::DefinitionsFile, Setting::Period) => "\"period\"",
            (Self::DefinitionsFile, Setting::MinUnits) => "\"min_units\"",
            (Self::DefinitionsFile, Setting::Limits) => "\"limits\"",
        }
    }

    /// How to change the chart by these settings, in the words of the
    /// origin: `change it with --baseline-first or --baseline-until, or
    /// --param period=` for the command line, `change "reference", or
    /// "period" of the chart in the definitions file` for the file. Empty
    /// for no setting.
    #[must_use]
    pub fn change(self, settings: &[Setting]) -> String {
        if settings.is_empty() {
            return String::new();
        }
        let names: Vec<&str> = settings.iter().map(|setting| self.name(*setting)).collect();
        let list = names.join(", or ");
        match self {
            Self::CommandLine => format!("change it with {list}"),
            Self::DefinitionsFile => {
                format!("change {list} of the chart in the definitions file")
            }
        }
    }
}

/// Why a chart cannot be drawn. Each is fixed in the chart's definition;
/// [`ChartError::words`] names how, where the chart came from.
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
    /// The rates of the lower side do not satisfy `0 < p1_lower < p0 < 1`.
    /// With `p0` taken from a reference period without failures, the rate of
    /// failure cannot fall: watch the upper side only, or declare `p0`.
    LowerRateOrder {
        /// The reference rate of failure.
        p0: f64,
        /// The rate of failure to detect below it.
        p1: f64,
    },
    /// A rate to detect was given for a side the chart does not watch: `p1`
    /// is of the upper side, `p1_lower` of the lower side.
    ShiftOfAnotherSide {
        /// The key given.
        key: &'static str,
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
    /// No reference value `a/m` with `m` up to [`MAX_GRID`] lies strictly
    /// between the two rates of a side, so no grid lets the side detect its
    /// shift: the rates are too close together or too close to 0. Move the
    /// rate to detect further from `p0`.
    NoReferenceValue {
        /// The reference rate of failure.
        p0: f64,
        /// The rate of failure to detect.
        p1: f64,
    },
    /// The baseline of a p chart has no variation: every unit of it was
    /// judged good (a centre of 1) or every unit bad (a centre of 0), so the
    /// limits of every period would be the centre itself and one unit off it
    /// would signal. Take a longer baseline, one that holds both verdicts.
    NoVariation {
        /// The pooled share judged good over the baseline: 0 or 1.
        centre: f64,
    },
    /// The units a period of a p chart needs to be judged is 0; give at
    /// least 1.
    MinUnits,
    /// The key a p chart was given to group by is derived from the time and
    /// is no period: the hour of the day and the day of the week recur, so
    /// their values do not follow each other in time. Give `@day`, `@week`
    /// or `@month`.
    NotAPeriod {
        /// The key given, as it is written.
        key: &'static str,
    },
    /// Laney's p′ limits were asked of a p chart whose reference holds
    /// fewer judged periods (periods of at least `min_units` units) than
    /// they need: give a longer baseline, a smaller `min_units`, or other
    /// limits.
    TooFewForLaney {
        /// The judged periods of the reference.
        judged: usize,
        /// The judged periods Laney's limits need.
        need: usize,
    },
    /// The scale of Laney's p′ limits is 0: every judged reference period
    /// lies at the same distance from the centre in its own sigmas, so the
    /// limits of every period would be the centre itself. Take a longer
    /// baseline, or the binomial limits.
    NoScale,
    /// The method does not fit the series: a rate chart of a value, or a
    /// value chart of a rate.
    WrongKind,
}

impl ChartError {
    /// The settings that change the refusal; none for a refusal that names
    /// its own keys.
    #[must_use]
    pub fn settings(&self) -> &'static [Setting] {
        match self {
            Self::NoVariation { .. } => REFERENCE_SETTINGS,
            Self::TooFewForLaney { .. } => &[Setting::Baseline, Setting::MinUnits, Setting::Limits],
            Self::NoScale => &[Setting::Baseline, Setting::Limits],
            Self::RateOrder { .. }
            | Self::LowerRateOrder { .. }
            | Self::ShiftOfAnotherSide { .. }
            | Self::Target { .. }
            | Self::LimitNotFound
            | Self::NoReferenceValue { .. }
            | Self::MinUnits
            | Self::NotAPeriod { .. }
            | Self::WrongKind => &[],
        }
    }

    /// The refusal in words, with how to change it where the chart came
    /// from ([`ChartOrigin::change`] of [`ChartError::settings`]).
    #[must_use]
    pub fn words(&self, origin: ChartOrigin) -> String {
        match origin.change(self.settings()) {
            change if change.is_empty() => self.to_string(),
            change => format!("{self}; {change}"),
        }
    }
}

impl fmt::Display for ChartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RateOrder { p0, p1 } => write!(
                f,
                "the rates of failure must satisfy 0 < p0 < p1 < 1, but p0 is {p0} and p1 is {p1}"
            ),
            Self::LowerRateOrder { p0, p1 } => write!(
                f,
                "the rates of failure of the lower side must satisfy 0 < p1_lower < p0 < 1, but p0 is {p0} and p1_lower is {p1}"
            ),
            Self::ShiftOfAnotherSide { key } => write!(
                f,
                "{key:?} is the rate to detect on a side the chart does not watch: \"p1\" is of the upper side, \"p1_lower\" of the lower side"
            ),
            Self::Target { arl0 } => write!(
                f,
                "the average number of observations to a false signal must be above 1 and at most {MAX_ARL0}, not {arl0}"
            ),
            Self::LimitNotFound => {
                f.write_str("no limit reaches the target within the range searched")
            }
            Self::NoReferenceValue { p0, p1 } => write!(
                f,
                "no reference value a/m with m up to {MAX_GRID} lies strictly between the rates {p0} and {p1}, so the side could not detect its shift: move the rate to detect further from p0"
            ),
            Self::NoVariation { centre } => write!(
                f,
                "the baseline has no variation: every unit of it was judged {} (a share judged good of {centre}), so the limits would leave no room for a single unit; a longer baseline, one that holds both verdicts, is needed",
                if *centre > 0.5 { "good" } else { "bad" }
            ),
            Self::MinUnits => {
                f.write_str("the units a period needs to be judged must be at least 1")
            }
            Self::NotAPeriod { key } => write!(
                f,
                "{key} is no period to chart over: its values recur and do not follow each other in time; a p chart takes @day, @week or @month"
            ),
            Self::TooFewForLaney { judged, need } => write!(
                f,
                "Laney's limits need at least {need} reference periods of at least min_units units each, and the baseline holds {judged}"
            ),
            Self::NoScale => f.write_str(
                "the scale of Laney's limits is 0: every judged reference period lies at the same distance from the centre, so the limits would leave no room for a single unit; a longer baseline, or the binomial limits, is needed",
            ),
            Self::WrongKind => f.write_str(
                "the method does not fit the metric: a rate takes the Bernoulli CUSUM (with p1, p1_lower or side) or a p chart (with period), a value takes XmR (without p0, p1 or arl0)",
            ),
        }
    }
}

impl std::error::Error for ChartError {}

/// The state of a rate chart: a CUSUM or a p chart.
#[derive(Debug, Clone, PartialEq)]
pub enum RateState {
    /// No signal: nothing calls for action.
    InControl,
    /// The rate of failure moved. The first signal is reported, of either
    /// side.
    Signal {
        /// Where it rose.
        point: SignalPoint,
        /// By which rule.
        rule: RateRule,
    },
    /// Too few points (for a p chart: periods) to chart.
    TooShort {
        /// The points the series has.
        have: usize,
        /// The points it needs.
        need: usize,
    },
    /// The reference period holds too few points (for a p chart: units), and
    /// more points in the series will not change that: the period of the
    /// definition has to.
    ReferenceTooShort {
        /// The points the reference period holds.
        have: usize,
        /// The points it needs.
        need: usize,
    },
}

/// A chart of any kind.
#[derive(Debug, Clone, PartialEq)]
pub enum Chart {
    /// The CUSUM chart of a rate.
    Rate(RateChart),
    /// The p chart of a rate over periods.
    Period(PChart),
    /// The chart of a value.
    Value(ValueChart),
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::metric::tests::rate_series;

    #[test]
    fn a_unit_exactly_at_the_moment_is_outside_the_baseline() {
        // The points are at 1, 1001, 2001, ...: the moment 2001 is the
        // third point's own, and only the two before it are the baseline.
        let series = rate_series(&[true; 5]);
        let (parts, fitted) =
            ReferencePeriod::Until(Timestamp::from_millis(2001)).split(series.points(), 0);
        let (before, after) = parts.unwrap();
        assert_eq!((before.len(), after.len()), (2, 3));
        assert_eq!(after[0].at, Timestamp::from_millis(2001));
        assert_eq!(fitted, None);
        // One millisecond later, the third point is in the baseline.
        let (parts, _) =
            ReferencePeriod::Until(Timestamp::from_millis(2002)).split(series.points(), 0);
        assert_eq!(parts.unwrap().0.len(), 3);
    }

    const FIXED_100: ReferencePeriod = ReferencePeriod::Default(DefaultCount::Fixed(100));

    #[test]
    fn a_default_baseline_is_half_a_short_series_and_never_under_the_floor() {
        let series = rate_series(&[true; 74]);
        let (parts, fitted) = FIXED_100.split(series.points(), 20);
        let (before, after) = parts.unwrap();
        assert_eq!((before.len(), after.len()), (37, 37));
        let fitted = fitted.unwrap();
        assert!(fitted.shortened() && !fitted.refused());
        assert_eq!(
            (fitted.count(), fitted.used(), fitted.series()),
            (100, 37, 74)
        );
        assert_eq!(fitted.chosen(), Chosen::Fixed);
        // From twice the count on, the default is the count, as declared.
        let long = rate_series(&[true; 230]);
        let (parts, fitted) = FIXED_100.split(long.points(), 20);
        assert_eq!(parts.unwrap().0.len(), 100);
        assert!(!fitted.unwrap().shortened());
        // Half of 30 is under the floor of 20: too short, needs 40.
        let short = rate_series(&[true; 30]);
        let (parts, fitted) = FIXED_100.split(short.points(), 20);
        assert_eq!(parts.err(), Some(40));
        assert!(fitted.unwrap().refused());
        // A declared count never moves.
        let (parts, fitted) = ReferencePeriod::First(30).split(series.points(), 20);
        assert_eq!(parts.unwrap().0.len(), 30);
        assert_eq!(fitted, None);
        assert!(FIXED_100.can_hold(20));
        assert!(!ReferencePeriod::Default(DefaultCount::Fixed(5)).can_hold(20));
        // A tenth held within bounds can hold what its least count holds.
        let tenth = ReferencePeriod::Default(DefaultCount::Tenth(Bounds::new(100, 1000)));
        assert!(tenth.can_hold(100) && !tenth.can_hold(101));
    }

    #[test]
    fn a_tenth_of_the_series_is_held_between_its_bounds() {
        // The bounds are ordered whichever comes first.
        let rule = DefaultCount::Tenth(Bounds::new(1000, 100));
        assert_eq!(rule.least(), 100);
        for (series, count, chosen) in [
            (74, 100, Chosen::Least),
            (999, 100, Chosen::Least),
            (1000, 100, Chosen::Tenth),
            (5009, 500, Chosen::Tenth),
            (10_000, 1000, Chosen::Tenth),
            (100_000, 1000, Chosen::Most),
        ] {
            assert_eq!(rule.of(series), (count, chosen), "{series}");
        }
        assert_eq!(DefaultCount::Fixed(12).of(3), (12, Chosen::Fixed));
        // Fitted: a long series takes its tenth as it is; a short one half
        // of itself, as before.
        let fitted = DefaultBaseline::fit(rule, 100_000, 20);
        assert_eq!((fitted.used(), fitted.chosen()), (1000, Chosen::Most));
        assert!(!fitted.shortened());
        let fitted = DefaultBaseline::fit(rule, 150, 20);
        assert_eq!((fitted.count(), fitted.used()), (100, 75));
        assert!(fitted.shortened());
    }

    #[test]
    fn the_default_counts_of_a_cusum_and_of_xmr_meet_their_boundaries() {
        use crate::domain::definitions::{DEFAULT_BASELINE_RATE, DEFAULT_BASELINE_VALUE};
        // (series, count, chosen, used): used below count is shortened.
        let cusum = [
            (199, 100, Chosen::Least, 99),
            (200, 100, Chosen::Least, 100),
            (999, 100, Chosen::Least, 100),
            (1000, 100, Chosen::Tenth, 100),
            (10_000, 1000, Chosen::Tenth, 1000),
            (10_001, 1000, Chosen::Tenth, 1000),
            (10_010, 1000, Chosen::Most, 1000),
        ];
        let xmr = [
            (39, 20, Chosen::Least, 19),
            (40, 20, Chosen::Least, 20),
            (200, 20, Chosen::Tenth, 20),
            (1000, 100, Chosen::Tenth, 100),
            (1001, 100, Chosen::Tenth, 100),
        ];
        for (rule, floor, cases) in [
            (DEFAULT_BASELINE_RATE, MIN_REFERENCE_RATE, &cusum[..]),
            (DEFAULT_BASELINE_VALUE, MIN_REFERENCE_VALUE, &xmr[..]),
        ] {
            for &(series, count, chosen, used) in cases {
                assert_eq!(rule.of(series), (count, chosen), "{series}");
                let fitted = DefaultBaseline::fit(rule, series, floor);
                assert_eq!(fitted.used(), used, "{series}");
                assert_eq!(fitted.shortened(), used < count, "{series}");
                assert!(!fitted.refused(), "{series}");
            }
        }
    }

    #[test]
    fn a_centre_is_far_when_the_rest_lies_outside_its_99_percent_interval() {
        // 80 of 100 in the baseline: the 99% Wilson interval is about
        // [0.680, 0.883]. 90 of 100 after it lies above; 85 of 100 inside.
        let far = FarCentre::of((80, 100), (90, 100)).unwrap();
        assert!((far.rest() - 0.9).abs() < 1e-12);
        assert!(far.interval().upper < 0.9 && far.interval().lower < 0.8);
        assert_eq!(FarCentre::of((80, 100), (85, 100)), None);
        // Below as well as above.
        assert!(FarCentre::of((80, 100), (60, 100)).is_some());
        // Nothing after the baseline, or nothing in it: no reading.
        assert_eq!(FarCentre::of((80, 100), (0, 0)), None);
        assert_eq!(FarCentre::of((0, 0), (5, 10)), None);
        // The interval is the one of the estimate code, at 99%.
        assert_eq!(
            Some(far.interval()),
            crate::domain::estimate::wilson_at(80, 100, Z_99)
        );
    }

    #[test]
    fn a_refusal_names_what_to_change_where_the_chart_came_from() {
        let error = ChartError::NoVariation { centre: 1.0 };
        let command_line = error.words(ChartOrigin::CommandLine);
        assert!(
            command_line.ends_with("; change it with --baseline-first or --baseline-until"),
            "{command_line}"
        );
        let file = error.words(ChartOrigin::DefinitionsFile);
        assert!(
            file.ends_with("; change \"reference\" of the chart in the definitions file"),
            "{file}"
        );
        assert_eq!(
            ChartOrigin::CommandLine.change(PERIOD_REFERENCE_SETTINGS),
            "change it with --baseline-first or --baseline-until, or --param period="
        );
        assert_eq!(
            ChartOrigin::DefinitionsFile.change(PERIOD_REFERENCE_SETTINGS),
            "change \"reference\", or \"period\" of the chart in the definitions file"
        );
        // A refusal that names its own keys adds nothing.
        assert_eq!(
            ChartError::LimitNotFound.words(ChartOrigin::CommandLine),
            ChartError::LimitNotFound.to_string()
        );
        let laney =
            ChartError::TooFewForLaney { judged: 1, need: 2 }.words(ChartOrigin::CommandLine);
        assert!(
            laney.ends_with(
                "--baseline-first or --baseline-until, or --param min_units=, or --param limits="
            ),
            "{laney}"
        );
    }

    #[test]
    fn a_choice_of_sides_is_read_from_its_name_and_gives_it_back() {
        for sides in [Sides::Upper, Sides::Lower, Sides::Both] {
            assert_eq!(Sides::from_name(sides.name()), Some(sides));
        }
        assert_eq!(Sides::from_name("left"), None);
    }

    #[test]
    fn a_rate_left_out_is_the_odds_doubled_above_and_halved_below() {
        // Odds 0.25 doubled: 0.5, p = 1/3; halved: 0.125, p = 1/9.
        assert!((Shift::Default.rate(Side::Upper, 0.2) - 1.0 / 3.0).abs() < 1e-12);
        assert!((Shift::Default.rate(Side::Lower, 0.2) - 1.0 / 9.0).abs() < 1e-12);
    }
}
