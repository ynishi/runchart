//! The p chart of a rate grouped by a derived period: its inputs and the
//! reading of their keys, the limits of a period (binomial or Laney's p′),
//! and the chart. The method, Laney's limits, the reference of a moment and
//! the refusal of a baseline with no variation are in the doc of
//! [`crate::domain::chart`].

use std::collections::BTreeMap;

use crate::domain::analysis::{ParamError, Params};
use crate::domain::fact::{Timestamp, Trial, UnitId, Verdict};
use crate::domain::metric::Series;
use crate::domain::period::{DerivedKey, TimeRange, UtcOffset};

use super::signals::{AtEnd, Raised, RateRule, SignalPoint, Signals, Tally};
use super::{
    ChartError, Cut, DEFAULT_MIN_UNITS, DefaultBaseline, LANEY_AUTO_PERIODS, MIN_LANEY_PERIODS,
    MIN_REFERENCE_PERIODS, MIN_REFERENCE_RATE, RateState, ReferencePeriod,
};

const P_CHART_SIGMAS: f64 = 3.0;
/// The constant `d2` of a moving range of two: the mean moving range over
/// it estimates the sigma.
const D2: f64 = 1.128;

/// The limits a p chart is asked to take: the key `limits`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LimitsChoice {
    /// Laney's p′ limits when the reference holds at least
    /// [`LANEY_AUTO_PERIODS`] judged periods, the binomial ones otherwise.
    #[default]
    Auto,
    /// The binomial limits: the variation within a period only.
    Binomial,
    /// Laney's p′ limits: the binomial ones widened by the variation
    /// between the reference periods.
    Laney,
}

impl LimitsChoice {
    /// The choice of a name: `"auto"`, `"binomial"` or `"laney"`; `None`
    /// for any other. The one place a choice is read from its name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "auto" => Some(Self::Auto),
            "binomial" => Some(Self::Binomial),
            "laney" => Some(Self::Laney),
            _ => None,
        }
    }

    /// The name of the choice, as [`LimitsChoice::from_name`] reads it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Binomial => "binomial",
            Self::Laney => "laney",
        }
    }
}

/// The spread of the limits of a p chart around its centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spread {
    /// The binomial: `sqrt(p (1 - p) / n)`.
    Binomial,
    /// Laney's p′: the binomial times the scale `σz` found over the
    /// judged reference periods, above 0.
    Laney {
        /// The scale `σz`.
        scale: f64,
    },
}

impl Spread {
    /// What the binomial spread is multiplied by.
    fn factor(self) -> f64 {
        match self {
            Self::Binomial => 1.0,
            Self::Laney { scale } => scale,
        }
    }
}

/// The limits a p chart took, and why: the spread, the judged reference
/// periods the choice and the scale rest on, and what was asked. Made only
/// by [`PChart::of`], for a chart with a centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LimitsUsed {
    spread: Spread,
    judged: usize,
    asked: LimitsChoice,
}

impl LimitsUsed {
    /// The spread taken.
    #[must_use]
    pub fn spread(&self) -> Spread {
        self.spread
    }

    /// The judged reference periods: those of at least `min_units` units.
    #[must_use]
    pub fn judged(&self) -> usize {
        self.judged
    }

    /// What the definition asked for.
    #[must_use]
    pub fn asked(&self) -> LimitsChoice {
        self.asked
    }
}

/// The inputs of a p chart: the period its units are grouped by, the units
/// a period needs to be judged, and the limits asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodSpec {
    period: DerivedKey,
    min_units: u64,
    limits: LimitsChoice,
}

impl PeriodSpec {
    /// The inputs, with the limits left to [`LimitsChoice::Auto`].
    ///
    /// # Errors
    ///
    /// `min_units` is 0, or `period` is a derived key that is no period
    /// (`@hour`, `@weekday`).
    pub fn new(period: DerivedKey, min_units: u64) -> Result<Self, ChartError> {
        if !period.is_period() {
            return Err(ChartError::NotAPeriod { key: period.name() });
        }
        if min_units == 0 {
            return Err(ChartError::MinUnits);
        }
        Ok(Self {
            period,
            min_units,
            limits: LimitsChoice::default(),
        })
    }

    /// The inputs with these limits asked for.
    #[must_use]
    pub fn with_limits(self, limits: LimitsChoice) -> Self {
        Self { limits, ..self }
    }

    /// The inputs as a definition gives them: `min_units` left out is
    /// [`DEFAULT_MIN_UNITS`].
    ///
    /// # Errors
    ///
    /// As [`PeriodSpec::new`].
    pub fn from_definition(period: DerivedKey, min_units: Option<u64>) -> Result<Self, ChartError> {
        Self::new(period, min_units.unwrap_or(DEFAULT_MIN_UNITS))
    }

    /// Takes the keys of a p chart, `period` (`"@day"`, `"@week"` or
    /// `"@month"`, read by [`DerivedKey::period_from_name`]), `min_units` (at
    /// least 1, [`DEFAULT_MIN_UNITS`] when left out) and `limits`
    /// (`"auto"`, the default, `"binomial"` or `"laney"`, read by
    /// [`LimitsChoice::from_name`]): the one place they are read, for a
    /// chart of the definitions file and of `chart --metric`.
    ///
    /// # Errors
    ///
    /// `period` is missing or names no period, `min_units` is not a whole
    /// number of at least 1, or `limits` names no limits; the error names
    /// the key.
    pub fn from_params(params: &mut Params) -> Result<Self, ParamError> {
        let name = params
            .text("period")?
            .ok_or_else(|| params.missing("period"))?;
        // A key that recurs (`@hour`, `@weekday`) is no period to chart over.
        let period = DerivedKey::period_from_name(&name)
            .ok_or_else(|| params.invalid("period", "\"@day\", \"@week\" or \"@month\""))?;
        let min_units = params.whole("min_units", 1)?;
        let limits = match params.text("limits")? {
            None => LimitsChoice::default(),
            Some(name) => LimitsChoice::from_name(&name)
                .ok_or_else(|| params.invalid("limits", "\"auto\", \"binomial\" or \"laney\""))?,
        };
        Self::from_definition(period, min_units)
            .map(|spec| spec.with_limits(limits))
            .map_err(|error| params.invalid("min_units", error.to_string()))
    }

    /// The period the units are grouped by.
    #[must_use]
    pub fn period(self) -> DerivedKey {
        self.period
    }

    /// The units a period needs to be judged.
    #[must_use]
    pub fn min_units(self) -> u64 {
        self.min_units
    }

    /// The limits asked for.
    #[must_use]
    pub fn limits(self) -> LimitsChoice {
        self.limits
    }
}

/// The limits of one period of a p chart: the lower limit never below 0,
/// the upper never above 1, and the lower never above the upper. Made only
/// by [`PeriodLimits::spread`] (and [`PeriodLimits::of`], the binomial).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodLimits {
    lower: f64,
    upper: f64,
}

impl PeriodLimits {
    /// The binomial three-sigma limits of a period of `units` units around
    /// the centre `p`: `p ± 3 sqrt(p (1 - p) / units)`, clipped to `[0, 1]`;
    /// [`PeriodLimits::spread`] with [`Spread::Binomial`].
    #[must_use]
    pub fn of(centre: f64, units: u64) -> Self {
        Self::spread(centre, units, Spread::Binomial)
    }

    /// The three-sigma limits of a period of `units` units around the
    /// centre `p` with a spread: `p ± 3 f sqrt(p (1 - p) / units)`, clipped
    /// to `[0, 1]`, where `f` is 1 for the binomial and the scale `σz` for
    /// Laney's p′. The one place they are computed. A centre outside
    /// `[0, 1]` is taken at the nearer end, and a negative factor at 0, so
    /// the lower limit is never above the upper.
    #[must_use]
    pub fn spread(centre: f64, units: u64, spread: Spread) -> Self {
        let centre = centre.clamp(0.0, 1.0);
        let sigma =
            spread.factor().max(0.0) * (centre * (1.0 - centre) / units.max(1) as f64).sqrt();
        Self {
            lower: (centre - P_CHART_SIGMAS * sigma).max(0.0),
            upper: (centre + P_CHART_SIGMAS * sigma).min(1.0),
        }
    }

    /// The lower limit, never below 0.
    #[must_use]
    pub fn lower(&self) -> f64 {
        self.lower
    }

    /// The upper limit, never above 1.
    #[must_use]
    pub fn upper(&self) -> f64 {
        self.upper
    }
}

/// Where a period of a p chart stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodStanding {
    /// A period of the reference: it sets the centre and is not judged.
    Reference,
    /// A period looked at with fewer units than the chart needs: shown, not
    /// judged.
    NotJudged,
    /// Within its limits.
    Within,
    /// Above its upper limit: a signal.
    Above,
    /// Below its lower limit: a signal.
    Below,
}

/// One period of a p chart.
#[derive(Debug, Clone, PartialEq)]
pub struct PeriodRow {
    /// The key of the period, as [`DerivedKey::value`] writes it.
    pub key: String,
    /// The units in the period.
    pub units: u64,
    /// Of them, the units judged good.
    pub good: u64,
    /// The last unit of the period.
    pub last_unit: UnitId,
    /// The moment of the last unit of the period.
    pub last_at: Timestamp,
    /// The limits of the period; `None` while the chart has no centre.
    pub limits: Option<PeriodLimits>,
    /// Where the period stands.
    pub standing: PeriodStanding,
}

impl PeriodRow {
    /// The share of the period's units judged good.
    #[must_use]
    pub fn rate(&self) -> f64 {
        self.good as f64 / self.units.max(1) as f64
    }
}

/// A p chart: the periods of a rate with each one's limits, and the state.
#[derive(Debug, Clone, PartialEq)]
pub struct PChart {
    /// The inputs.
    pub spec: PeriodSpec,
    /// The offset from UTC the periods were read at.
    pub offset: UtcOffset,
    /// The pooled share judged good over the reference periods, strictly
    /// between 0 and 1; `None` when the reference holds too few units.
    pub centre: Option<f64>,
    /// The periods of the reference.
    pub reference_periods: usize,
    /// The units of the reference periods.
    pub reference_units: u64,
    /// The span of the moments of the reference units; `None` for none.
    pub reference_range: Option<TimeRange>,
    /// The periods looked at after the reference.
    pub looked_at: usize,
    /// Every period, in order of time.
    pub rows: Vec<PeriodRow>,
    /// The state: in control, or the first signal.
    pub state: RateState,
    /// The signals over the periods looked at that were judged; `None` when
    /// the chart was not drawn.
    pub signals: Option<Signals<RateRule>>,
    /// How a default baseline was fitted to the periods; `None` for a
    /// declared one.
    pub default_baseline: Option<DefaultBaseline>,
    /// The limits taken and why; `None` while the chart has no centre.
    pub limits_used: Option<LimitsUsed>,
}

/// The units of one period as they are counted.
struct PeriodTally {
    units: u64,
    good: u64,
    first_at: Timestamp,
    last_at: Timestamp,
    last_unit: UnitId,
}

impl PChart {
    /// Draws the p chart of a series of a rate: each unit in the period of
    /// its latest trial (`latest`; the point's own moment for a unit not
    /// in it), read at `offset`. The reference of a moment is the periods
    /// that end at or before it: those whose key sorts before the key of the
    /// period that holds it.
    ///
    /// # Errors
    ///
    /// The reference has no variation ([`ChartError::NoVariation`]): every
    /// unit of it was judged good, or every unit bad. Laney's limits were
    /// asked of a reference with too few judged periods
    /// ([`ChartError::TooFewForLaney`]), or their scale is 0
    /// ([`ChartError::NoScale`]).
    pub fn of(
        series: &Series<Verdict>,
        latest: &BTreeMap<&UnitId, &Trial>,
        offset: UtcOffset,
        reference: &ReferencePeriod,
        spec: PeriodSpec,
    ) -> Result<Self, ChartError> {
        // A period's key sorts as its period does: the map is in order of
        // time.
        let mut by_key: BTreeMap<String, PeriodTally> = BTreeMap::new();
        for point in series.points() {
            let at = latest.get(&point.unit).map_or(point.at, |trial| trial.at);
            let key = spec.period.value(at, offset);
            let tally = by_key.entry(key).or_insert_with(|| PeriodTally {
                units: 0,
                good: 0,
                first_at: at,
                last_at: at,
                last_unit: point.unit.clone(),
            });
            tally.units += 1;
            if point.value == Verdict::Good {
                tally.good += 1;
            }
            tally.first_at = tally.first_at.min(at);
            if at >= tally.last_at {
                tally.last_at = at;
                tally.last_unit = point.unit.clone();
            }
        }
        let periods: Vec<(String, PeriodTally)> = by_key.into_iter().collect();
        let (cut, fitted) = reference.cut(periods.len(), MIN_REFERENCE_PERIODS, |moment| {
            // The period that holds the moment ends after it: it is looked
            // at, and every period before it ends at or before the moment.
            let holding = spec.period.value(moment, offset);
            periods.partition_point(|(key, _)| key.as_str() < holding.as_str())
        });
        let mut chart = Self {
            spec,
            offset,
            centre: None,
            reference_periods: 0,
            reference_units: 0,
            reference_range: None,
            looked_at: 0,
            rows: Vec::new(),
            state: RateState::TooShort {
                have: periods.len(),
                need: periods.len() + 1,
            },
            signals: None,
            default_baseline: fitted,
            limits_used: None,
        };
        let cut = match cut {
            Cut::At(cut) => cut,
            Cut::Short(need) => {
                chart.rows = rows_without_limits(&periods);
                chart.state = RateState::TooShort {
                    have: periods.len(),
                    need,
                };
                return Ok(chart);
            }
        };
        let (before, after) = periods.split_at(cut.min(periods.len()));
        chart.reference_periods = before.len();
        chart.reference_units = before.iter().map(|(_, tally)| tally.units).sum();
        chart.reference_range = TimeRange::of(
            before
                .iter()
                .flat_map(|(_, tally)| [tally.first_at, tally.last_at]),
        );
        chart.looked_at = after.len();
        if chart.reference_units < MIN_REFERENCE_RATE as u64 {
            chart.rows = rows_without_limits(&periods);
            chart.state = RateState::ReferenceTooShort {
                have: chart.reference_units as usize,
                need: MIN_REFERENCE_RATE,
            };
            return Ok(chart);
        }
        let good: u64 = before.iter().map(|(_, tally)| tally.good).sum();
        let centre = good as f64 / chart.reference_units as f64;
        // Counted, not compared in floating point: a centre of exactly 0 or 1.
        if good == 0 || good == chart.reference_units {
            return Err(ChartError::NoVariation { centre });
        }
        chart.centre = Some(centre);
        // A reference period under the minimum takes no part in the scale.
        let judged: Vec<(u64, u64)> = before
            .iter()
            .filter(|(_, tally)| tally.units >= spec.min_units)
            .map(|(_, tally)| (tally.good, tally.units))
            .collect();
        let laney = match spec.limits {
            LimitsChoice::Binomial => false,
            LimitsChoice::Auto => judged.len() >= LANEY_AUTO_PERIODS,
            LimitsChoice::Laney if judged.len() < MIN_LANEY_PERIODS => {
                return Err(ChartError::TooFewForLaney {
                    judged: judged.len(),
                    need: MIN_LANEY_PERIODS,
                });
            }
            LimitsChoice::Laney => true,
        };
        let spread = if laney {
            Spread::Laney {
                scale: laney_scale((good, chart.reference_units), &judged)
                    .ok_or(ChartError::NoScale)?,
            }
        } else {
            Spread::Binomial
        };
        chart.limits_used = Some(LimitsUsed {
            spread,
            judged: judged.len(),
            asked: spec.limits,
        });
        // A default baseline is not read against the units after it: with
        // thousands of units a period the pooled interval is so narrow that
        // the note would almost always be given (see the module doc).
        let row = |key: &str, tally: &PeriodTally, standing: PeriodStanding| PeriodRow {
            key: key.to_owned(),
            units: tally.units,
            good: tally.good,
            last_unit: tally.last_unit.clone(),
            last_at: tally.last_at,
            limits: Some(PeriodLimits::spread(centre, tally.units, spread)),
            standing,
        };
        for (key, tally) in before {
            chart.rows.push(row(key, tally, PeriodStanding::Reference));
        }
        if after.is_empty() {
            chart.state = RateState::TooShort {
                have: periods.len(),
                need: periods.len() + 1,
            };
            return Ok(chart);
        }
        let mut signals = Tally::new();
        for (index, (key, tally)) in after.iter().enumerate() {
            let limits = PeriodLimits::spread(centre, tally.units, spread);
            let rate = tally.good as f64 / tally.units as f64;
            let standing = if tally.units < spec.min_units {
                PeriodStanding::NotJudged
            } else if rate > limits.upper {
                PeriodStanding::Above
            } else if rate < limits.lower {
                PeriodStanding::Below
            } else {
                PeriodStanding::Within
            };
            let point = SignalPoint {
                number: index + 1,
                unit: tally.last_unit.clone(),
                at: tally.last_at,
            };
            match standing {
                PeriodStanding::Above | PeriodStanding::Below => {
                    let rule = if standing == PeriodStanding::Above {
                        RateRule::PeriodAbove
                    } else {
                        RateRule::PeriodBelow
                    };
                    let raised = Raised { point, rule };
                    signals.point(Some(raised.clone()), AtEnd::InSignal(raised));
                }
                PeriodStanding::Within => signals.point(None, AtEnd::InControl),
                // A period not judged leaves the state at the end as it was.
                PeriodStanding::NotJudged | PeriodStanding::Reference => {}
            }
            chart.rows.push(row(key, tally, standing));
        }
        let (first, signals) = signals.signals();
        chart.state = match first {
            Some(Raised { point, rule }) => RateState::Signal { point, rule },
            None => RateState::InControl,
        };
        chart.signals = Some(signals);
        Ok(chart)
    }
}

/// The periods as rows without limits, for a chart with no centre: each a
/// reference period or not judged.
fn rows_without_limits(periods: &[(String, PeriodTally)]) -> Vec<PeriodRow> {
    periods
        .iter()
        .map(|(key, tally)| PeriodRow {
            key: key.clone(),
            units: tally.units,
            good: tally.good,
            last_unit: tally.last_unit.clone(),
            last_at: tally.last_at,
            limits: None,
            standing: PeriodStanding::NotJudged,
        })
        .collect()
}

/// The scale `σz` of Laney's p′ limits: with the centre `p = good / units`
/// of the reference, `z_i = (p_i - p) / sqrt(p (1 - p) / n_i)` for each
/// judged reference period `(good_i, n_i)` in order of time, and `σz` the
/// mean moving range of consecutive `z_i` over [`D2`]. `None` when it is 0:
/// every `z_i` the same, decided on the counts.
fn laney_scale((good, units): (u64, u64), judged: &[(u64, u64)]) -> Option<f64> {
    if judged.len() < MIN_LANEY_PERIODS || same_z(good, units, judged) {
        return None;
    }
    let centre = good as f64 / units as f64;
    let variance = centre * (1.0 - centre);
    let z: Vec<f64> = judged
        .iter()
        .map(|(good, units)| {
            let rate = *good as f64 / *units as f64;
            (rate - centre) / (variance / *units as f64).sqrt()
        })
        .collect();
    let ranges: Vec<f64> = z.windows(2).map(|pair| (pair[1] - pair[0]).abs()).collect();
    let scale = ranges.iter().sum::<f64>() / ranges.len() as f64 / D2;
    (scale > 0.0).then_some(scale)
}

/// Whether every judged period lies at the same `z`, on the counts: `z_i`
/// is `a_i / sqrt(n_i)` times one positive factor, with `a_i = g_i N - G
/// n_i`, so two are equal when their `a` have the same sign and `a_i² n_j =
/// a_j² n_i`. Products too large for 128 bits, the products of `a` among
/// them, are compared in floating point instead.
fn same_z(good: u64, units: u64, judged: &[(u64, u64)]) -> bool {
    let a = |(g, n): (u64, u64)| {
        i128::from(g)
            .checked_mul(i128::from(units))
            .zip(i128::from(good).checked_mul(i128::from(n)))
            .and_then(|(left, right)| left.checked_sub(right))
    };
    let z =
        |(g, n): (u64, u64)| (g as f64 * units as f64 - good as f64 * n as f64) / (n as f64).sqrt();
    judged.windows(2).all(|pair| {
        let (i, j) = (pair[0], pair[1]);
        let (Some(a_i), Some(a_j)) = (a(i), a(j)) else {
            return z(i) == z(j);
        };
        if a_i.signum() != a_j.signum() {
            return false;
        }
        let exact = a_i
            .checked_mul(a_i)
            .and_then(|square| square.checked_mul(i128::from(j.1)))
            .zip(
                a_j.checked_mul(a_j)
                    .and_then(|square| square.checked_mul(i128::from(i.1))),
            );
        match exact {
            Some((left, right)) => left == right,
            None => z(i) == z(j),
        }
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const DAY: i64 = 86_400_000;

    /// Records of the lens `review`: for each day `(good, units)`, that many
    /// units, one trial and one judgement each, the good ones first.
    fn daily(days: &[(usize, usize)]) -> crate::domain::fact::Records {
        use crate::domain::fact::tests::{judgement, trial};
        let mut trials = Vec::new();
        let mut judgements = Vec::new();
        for (day, (good, units)) in days.iter().enumerate() {
            for index in 0..*units {
                let unit = format!("d{day}-u{index:05}");
                let at = day as i64 * DAY + index as i64;
                trials.push(trial(&format!("t-{unit}"), &unit, "implement", at));
                judgements.push(judgement("review", &unit, index < *good, at));
            }
        }
        crate::domain::fact::Records::new(trials, judgements).unwrap()
    }

    fn try_p_chart(
        days: &[(usize, usize)],
        reference: ReferencePeriod,
        min_units: u64,
        offset: UtcOffset,
    ) -> Result<PChart, ChartError> {
        use crate::domain::metric::tests::rate_metric;
        use crate::domain::slice::Slice;
        let records = daily(days);
        let metric = rate_metric("pass");
        let series = metric.rate_series(&records, &Slice::whole()).unwrap();
        let latest = metric.latest_trials(&records, &Slice::whole());
        let spec = PeriodSpec::new(DerivedKey::Day, min_units).unwrap();
        PChart::of(&series, &latest, offset, &reference, spec)
    }

    fn p_chart(days: &[(usize, usize)], reference: ReferencePeriod, min_units: u64) -> PChart {
        try_p_chart(days, reference, min_units, UtcOffset::UTC).unwrap()
    }

    #[test]
    fn the_limits_of_a_period_are_three_sigmas_of_the_binomial_clipped_to_0_and_1() {
        // Centre 0.8: sqrt(0.8 x 0.2 / n) is 0.04 for n = 100, 0.2 for
        // n = 4 and 0.008 for n = 2500.
        let hundred = PeriodLimits::of(0.8, 100);
        assert!((hundred.lower() - 0.68).abs() < 1e-12 && (hundred.upper() - 0.92).abs() < 1e-12);
        let four = PeriodLimits::of(0.8, 4);
        assert!((four.lower() - 0.2).abs() < 1e-12);
        // 0.8 + 0.6 = 1.4, clipped to 1.
        assert_eq!(four.upper(), 1.0);
        let large = PeriodLimits::of(0.8, 2500);
        assert!((large.lower() - 0.776).abs() < 1e-12 && (large.upper() - 0.824).abs() < 1e-12);
        // The lower limit is never above the upper, whatever the centre.
        for centre in [-0.5, 0.0, 0.3, 1.0, 1.5] {
            let limits = PeriodLimits::of(centre, 10);
            assert!(limits.lower() <= limits.upper(), "{centre}: {limits:?}");
        }
    }

    #[test]
    fn a_baseline_with_no_variation_is_refused() {
        // Two reference days with every unit good: a centre of 1, whose
        // limits would be [1, 1] for every period, so that the day of 99 in
        // 100 after them would signal for one unit.
        let all_good = try_p_chart(
            &[(100, 100), (100, 100), (99, 100)],
            ReferencePeriod::First(2),
            1,
            UtcOffset::UTC,
        );
        assert_eq!(all_good, Err(ChartError::NoVariation { centre: 1.0 }));
        let all_bad = try_p_chart(
            &[(0, 100), (0, 100), (1, 100)],
            ReferencePeriod::First(2),
            1,
            UtcOffset::UTC,
        );
        assert_eq!(all_bad, Err(ChartError::NoVariation { centre: 0.0 }));
        let words = ChartError::NoVariation { centre: 1.0 }.to_string();
        assert!(words.contains("no variation"), "{words}");
        assert!(words.contains("a longer baseline"), "{words}");
        // One bad unit in the baseline is variation enough.
        assert!(
            try_p_chart(
                &[(100, 100), (99, 100), (99, 100)],
                ReferencePeriod::First(2),
                1,
                UtcOffset::UTC
            )
            .is_ok()
        );
    }

    #[test]
    fn periods_of_very_different_size_signal_only_beyond_their_own_limits() {
        // Two reference days of 80 good in 100: centre 0.8. Then a day of 2
        // in 4 (0.5, within 0.2 to 1), a day of 1925 in 2500 (0.77, below
        // 0.776) and a day of 70 in 100 (0.70, within 0.68 to 0.92).
        let chart = p_chart(
            &[(80, 100), (80, 100), (2, 4), (1925, 2500), (70, 100)],
            ReferencePeriod::First(2),
            1,
        );
        assert_eq!(chart.centre, Some(0.8));
        assert_eq!((chart.reference_periods, chart.reference_units), (2, 200));
        assert_eq!(chart.looked_at, 3);
        let standings: Vec<PeriodStanding> = chart.rows.iter().map(|row| row.standing).collect();
        assert_eq!(
            standings,
            [
                PeriodStanding::Reference,
                PeriodStanding::Reference,
                PeriodStanding::Within,
                PeriodStanding::Below,
                PeriodStanding::Within,
            ]
        );
        assert_eq!(chart.rows[3].key, "1970-01-04");
        let signals = chart.signals.as_ref().unwrap();
        assert_eq!(signals.count, 1);
        let raised = signals.list.first().unwrap();
        assert_eq!(
            (raised.point.number, raised.rule),
            (2, RateRule::PeriodBelow)
        );
        assert_eq!(signals.at_end, AtEnd::InControl);
        assert!(matches!(
            chart.state,
            RateState::Signal {
                rule: RateRule::PeriodBelow,
                ..
            }
        ));
        // The day of 4 at 0.5 would be far below the limits of the day of
        // 2500 units: only its own limits are read.
        assert!(chart.rows[2].rate() < PeriodLimits::of(0.8, 2500).lower());
    }

    #[test]
    fn a_period_under_the_declared_count_is_shown_and_not_judged() {
        // The day of 0 good in 25 is far below its own lower limit (0.8 - 3
        // sqrt(0.16 / 25) = 0.56): judged, it would signal. With a minimum
        // of 30 units it is not judged at all, so the chart stays in control
        // with no signal.
        let days = [(80, 100), (80, 100), (0, 25), (80, 100)];
        let judged = p_chart(&days, ReferencePeriod::First(2), 1);
        assert_eq!(judged.rows[2].standing, PeriodStanding::Below);
        let chart = p_chart(&days, ReferencePeriod::First(2), 30);
        assert_eq!(chart.rows[2].standing, PeriodStanding::NotJudged);
        let limits = chart.rows[2].limits.unwrap();
        assert!(chart.rows[2].rate() < limits.lower());
        assert_eq!(chart.rows[3].standing, PeriodStanding::Within);
        assert_eq!(chart.state, RateState::InControl);
        assert_eq!(chart.signals.as_ref().unwrap().count, 0);
        // A reference with too few units gives no centre and says so.
        let short = p_chart(&[(5, 10), (8, 10)], ReferencePeriod::First(1), 1);
        assert_eq!(
            short.state,
            RateState::ReferenceTooShort { have: 10, need: 20 }
        );
        assert_eq!(short.centre, None);
        // A reference longer than the series is too short.
        let few = p_chart(&[(80, 100)], ReferencePeriod::First(3), 1);
        assert_eq!(few.state, RateState::TooShort { have: 1, need: 4 });
        assert!(PeriodSpec::new(DerivedKey::Week, 0).is_err());
    }

    #[test]
    fn a_reference_until_a_moment_takes_the_periods_that_end_at_or_before_it() {
        // The moment is in the second day: only the first day ends before
        // it, and the second day, which holds it, is looked at.
        let chart = p_chart(
            &[(80, 100), (80, 100), (90, 100)],
            ReferencePeriod::Until(Timestamp::from_millis(DAY + 5)),
            1,
        );
        assert_eq!((chart.reference_periods, chart.looked_at), (1, 2));
        // At the start of the second day, the first day ends at the moment:
        // it is the reference, and the second day is looked at.
        let at_start = p_chart(
            &[(80, 100), (80, 100), (90, 100)],
            ReferencePeriod::Until(Timestamp::from_millis(DAY)),
            1,
        );
        assert_eq!((at_start.reference_periods, at_start.looked_at), (1, 2));
    }

    #[test]
    fn a_moment_inside_a_day_at_an_offset_is_read_at_that_offset() {
        // At +09:00 the local day 1970-01-02 starts at 15:00 UTC on
        // 1970-01-01. The units of the first UTC day, at its first
        // milliseconds, are on the local day 1970-01-01 (09:00 local); those
        // of the second UTC day on the local 1970-01-02, and so on. The
        // moment 1970-01-01T20:00Z is inside the local day 1970-01-02: only
        // the local 1970-01-01 ends before it.
        let tokyo = UtcOffset::from_minutes(9 * 60).unwrap();
        let moment = Timestamp::from_millis(20 * 3_600_000);
        let chart = try_p_chart(
            &[(80, 100), (80, 100), (90, 100)],
            ReferencePeriod::Until(moment),
            1,
            tokyo,
        )
        .unwrap();
        assert_eq!((chart.reference_periods, chart.looked_at), (1, 2));
        assert_eq!(chart.rows[0].key, "1970-01-01");
        // Read in UTC, the same moment is inside the first day: no period
        // ends before it, and the reference holds no unit.
        let utc = try_p_chart(
            &[(80, 100), (80, 100), (90, 100)],
            ReferencePeriod::Until(moment),
            1,
            UtcOffset::UTC,
        )
        .unwrap();
        assert_eq!(utc.reference_periods, 0);
        assert_eq!(
            utc.state,
            RateState::ReferenceTooShort { have: 0, need: 20 }
        );
    }

    #[test]
    fn a_default_baseline_is_half_the_periods() {
        // Three days: half is one period, at the floor of one.
        let default = ReferencePeriod::Default(crate::domain::chart::DefaultCount::Fixed(12));
        let chart = p_chart(&[(80, 100), (80, 100), (90, 100)], default, 1);
        assert_eq!((chart.reference_periods, chart.looked_at), (1, 2));
        assert!(chart.default_baseline.unwrap().shortened());
        // One day: half is none, under the floor: too short, needs 2.
        let one = p_chart(&[(80, 100)], default, 1);
        assert_eq!(one.state, RateState::TooShort { have: 1, need: 2 });
    }

    #[test]
    fn the_keys_of_a_p_chart_are_read_with_the_key_named_in_an_error() {
        use crate::domain::analysis::Param;
        let read = |given: &[(&str, Param)]| {
            let given = given
                .iter()
                .map(|(key, value)| ((*key).to_owned(), value.clone()))
                .collect();
            PeriodSpec::from_params(&mut Params::new("chart", given))
        };
        let weekly = read(&[("period", Param::Text("@week".to_owned()))]).unwrap();
        assert_eq!(
            (weekly.period(), weekly.min_units()),
            (DerivedKey::Week, DEFAULT_MIN_UNITS)
        );
        assert!(matches!(
            read(&[("period", Param::Text("@year".to_owned()))]),
            Err(ParamError::Invalid { ref key, .. }) if key == "period"
        ));
        assert!(matches!(
            read(&[
                ("period", Param::Text("@day".to_owned())),
                ("min_units", Param::Number(0.0))
            ]),
            Err(ParamError::Invalid { ref key, .. }) if key == "min_units"
        ));
        // The limits: auto by default, read by name, refused by any other.
        assert_eq!(weekly.limits(), LimitsChoice::Auto);
        let laney = read(&[
            ("period", Param::Text("@day".to_owned())),
            ("limits", Param::Text("laney".to_owned())),
        ])
        .unwrap();
        assert_eq!(laney.limits(), LimitsChoice::Laney);
        assert!(matches!(
            read(&[
                ("period", Param::Text("@day".to_owned())),
                ("limits", Param::Text("wide".to_owned()))
            ]),
            Err(ParamError::Invalid { ref key, .. }) if key == "limits"
        ));
        for choice in [
            LimitsChoice::Auto,
            LimitsChoice::Binomial,
            LimitsChoice::Laney,
        ] {
            assert_eq!(LimitsChoice::from_name(choice.name()), Some(choice));
        }
    }

    fn try_limits(
        days: &[(usize, usize)],
        first: usize,
        min_units: u64,
        limits: LimitsChoice,
    ) -> Result<PChart, ChartError> {
        use crate::domain::metric::tests::rate_metric;
        use crate::domain::slice::Slice;
        let records = daily(days);
        let metric = rate_metric("pass");
        let series = metric.rate_series(&records, &Slice::whole()).unwrap();
        let latest = metric.latest_trials(&records, &Slice::whole());
        let spec = PeriodSpec::new(DerivedKey::Day, min_units)
            .unwrap()
            .with_limits(limits);
        PChart::of(
            &series,
            &latest,
            UtcOffset::UTC,
            &ReferencePeriod::First(first),
            spec,
        )
    }

    #[test]
    fn laney_limits_widen_the_binomial_by_the_scale_of_the_reference() {
        // Worked by hand. Three reference days of 100 units: 70, 90 and 80
        // good. The centre is 240 / 300 = 0.8, and the binomial sigma of a
        // day of 100 is sqrt(0.8 x 0.2 / 100) = 0.04, so
        //   z = (0.7 - 0.8) / 0.04 = -2.5,  (0.9 - 0.8) / 0.04 = 2.5,  0
        //   moving ranges |2.5 - -2.5| = 5 and |0 - 2.5| = 2.5, mean 3.75
        //   scale = 3.75 / 1.128 = 3.32446...
        // The limits of a day of 100: 0.8 ± 3 x 3.32446 x 0.04 = 0.8 ±
        // 0.39894, so [0.40106, 1] (clipped). The day of 50 in 100 after
        // them (0.5) is within them, and below the binomial [0.68, 0.92].
        let days = [(70, 100), (90, 100), (80, 100), (50, 100)];
        let chart = try_limits(&days, 3, 1, LimitsChoice::Laney).unwrap();
        let used = chart.limits_used.unwrap();
        let Spread::Laney { scale } = used.spread() else {
            panic!("Laney's limits, not {used:?}");
        };
        assert!((scale - 3.75 / 1.128).abs() < 1e-9, "{scale}");
        assert_eq!((used.judged(), used.asked()), (3, LimitsChoice::Laney));
        let limits = chart.rows[3].limits.unwrap();
        assert!((limits.lower() - (0.8 - 3.0 * 3.75 / 1.128 * 0.04)).abs() < 1e-9);
        assert!((limits.lower() - 0.401_06).abs() < 1e-5, "{limits:?}");
        assert_eq!(limits.upper(), 1.0);
        assert_eq!(chart.rows[3].standing, PeriodStanding::Within);
        assert_eq!(chart.state, RateState::InControl);
        // The reference rows take the same limits as the rows looked at.
        assert_eq!(chart.rows[0].limits, Some(limits));
        // Binomial, the same day signals below 0.68.
        let binomial = try_limits(&days, 3, 1, LimitsChoice::Binomial).unwrap();
        assert_eq!(binomial.rows[3].standing, PeriodStanding::Below);
        assert_eq!(binomial.limits_used.unwrap().spread(), Spread::Binomial);
        // Auto with three judged periods, fewer than six: binomial, and it
        // says it chose.
        let auto = try_limits(&days, 3, 1, LimitsChoice::Auto).unwrap();
        let used = auto.limits_used.unwrap();
        assert_eq!(
            (used.spread(), used.judged(), used.asked()),
            (Spread::Binomial, 3, LimitsChoice::Auto)
        );
        assert_eq!(auto.rows[3].standing, PeriodStanding::Below);
    }

    #[test]
    fn auto_takes_laney_from_six_judged_reference_periods() {
        // Six reference days alternating 76 and 84 good in 100: the centre
        // is 0.8, every z is -1 or +1, each moving range 2, so the scale is
        // 2 / 1.128 = 1.77305 and the lower limit of a day of 100 is 0.8 -
        // 3 x 1.77305 x 0.04 = 0.58723. The day of 66 after them is within
        // it, and below the binomial 0.68.
        let days = [
            (76, 100),
            (84, 100),
            (76, 100),
            (84, 100),
            (76, 100),
            (84, 100),
            (66, 100),
        ];
        let chart = try_limits(&days, 6, 1, LimitsChoice::Auto).unwrap();
        let used = chart.limits_used.unwrap();
        assert_eq!((used.judged(), used.asked()), (6, LimitsChoice::Auto));
        let Spread::Laney { scale } = used.spread() else {
            panic!("Laney's limits, not {used:?}");
        };
        assert!((scale - 2.0 / 1.128).abs() < 1e-9, "{scale}");
        assert_eq!(chart.rows[6].standing, PeriodStanding::Within);
        // A reference period under min_units takes no part: with a day of
        // 50 units among them and a minimum of 60, five are judged, and
        // auto takes the binomial limits.
        let mixed = [
            (76, 100),
            (84, 100),
            (76, 100),
            (84, 100),
            (76, 100),
            (40, 50),
            (66, 100),
        ];
        let chart = try_limits(&mixed, 6, 60, LimitsChoice::Auto).unwrap();
        let used = chart.limits_used.unwrap();
        assert_eq!((used.spread(), used.judged()), (Spread::Binomial, 5));
        assert_eq!(chart.rows[6].standing, PeriodStanding::Below);
    }

    #[test]
    fn laney_limits_are_refused_without_two_judged_periods_or_with_a_scale_of_0() {
        // One reference period: no moving range.
        assert_eq!(
            try_limits(&[(80, 100), (70, 100)], 1, 1, LimitsChoice::Laney),
            Err(ChartError::TooFewForLaney { judged: 1, need: 2 })
        );
        // Two reference periods, neither of the 150 units asked.
        assert_eq!(
            try_limits(
                &[(80, 100), (90, 100), (70, 100)],
                2,
                150,
                LimitsChoice::Laney
            ),
            Err(ChartError::TooFewForLaney { judged: 0, need: 2 })
        );
        // Every judged period at the centre: every z is 0, the scale too.
        assert_eq!(
            try_limits(
                &[(80, 100), (80, 100), (80, 100), (70, 100)],
                3,
                1,
                LimitsChoice::Laney
            ),
            Err(ChartError::NoScale)
        );
        // Periods of different size at the same rate lie at the same z of
        // 0: decided on the counts, not in floating point.
        assert_eq!(
            try_limits(
                &[(80, 100), (160, 200), (70, 100)],
                2,
                1,
                LimitsChoice::Laney
            ),
            Err(ChartError::NoScale)
        );
        assert!(same_z(240, 300, &[(80, 100), (160, 200)]));
        assert!(!same_z(240, 300, &[(70, 100), (170, 200)]));
        // The binomial limits of the same reference are drawn.
        assert!(
            try_limits(
                &[(80, 100), (80, 100), (80, 100), (70, 100)],
                3,
                1,
                LimitsChoice::Binomial
            )
            .is_ok()
        );
    }

    #[test]
    fn a_default_baseline_of_a_p_chart_is_never_read_against_the_rest() {
        use crate::domain::chart::{Chosen, DefaultCount};
        // Twelve days alternating 76 and 84 in 100, then twelve of 95 in
        // 100: the default of 12 periods holds the first twelve (960 of
        // 1200, whose 99% interval is about [0.769, 0.828]) and the rest is
        // 0.95, yet a p chart gives no note of a centre far from the rest.
        let mut days = [(76, 100), (84, 100)].repeat(6);
        days.extend(vec![(95, 100); 12]);
        let default = ReferencePeriod::Default(DefaultCount::Fixed(12));
        let chart = p_chart(&days, default, 1);
        let fitted = chart.default_baseline.unwrap();
        assert_eq!((fitted.used(), fitted.chosen()), (12, Chosen::Fixed));
        assert_eq!(fitted.far(), None);
    }

    #[test]
    fn counts_too_large_for_128_bits_are_compared_without_overflow() {
        // In the first case g N and G n overflow i128 and the comparison
        // falls back to floating point; in the second the products fit and
        // the signs differ. Neither panics nor wraps.
        let big = u64::MAX;
        assert!(same_z(big - 1, big, &[(big - 1, big), (big - 1, big)]));
        assert!(!same_z(
            big / 2,
            big,
            &[(big / 8, big / 2), (big / 8 * 3, big / 2)]
        ));
    }
}
