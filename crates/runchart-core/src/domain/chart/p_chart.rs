//! The p chart of a rate grouped by a derived period: its inputs and the
//! reading of their keys, the limits of a period, and the chart. The method,
//! the reference of a moment and the refusal of a baseline with no variation
//! are in the doc of [`crate::domain::chart`].

use std::collections::BTreeMap;

use crate::domain::analysis::{ParamError, Params};
use crate::domain::fact::{Timestamp, Trial, UnitId, Verdict};
use crate::domain::metric::Series;
use crate::domain::period::{DerivedKey, TimeRange, UtcOffset};

use super::signals::{AtEnd, Raised, RateRule, SignalPoint, Signals, Tally};
use super::{
    ChartError, Cut, DEFAULT_MIN_UNITS, DefaultBaseline, MIN_REFERENCE_PERIODS, MIN_REFERENCE_RATE,
    RateState, ReferencePeriod,
};

const P_CHART_SIGMAS: f64 = 3.0;

/// The inputs of a p chart: the period its units are grouped by, and the
/// units a period needs to be judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodSpec {
    period: DerivedKey,
    min_units: u64,
}

impl PeriodSpec {
    /// The inputs.
    ///
    /// # Errors
    ///
    /// `min_units` is 0.
    pub fn new(period: DerivedKey, min_units: u64) -> Result<Self, ChartError> {
        if min_units == 0 {
            return Err(ChartError::MinUnits);
        }
        Ok(Self { period, min_units })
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
    /// `"@month"`, read by [`DerivedKey::from_name`]) and `min_units` (at
    /// least 1, [`DEFAULT_MIN_UNITS`] when left out): the one place they are
    /// read, for a chart of the definitions file and of `chart --metric`.
    ///
    /// # Errors
    ///
    /// `period` is missing or names no period, or `min_units` is not a whole
    /// number of at least 1; the error names the key.
    pub fn from_params(params: &mut Params) -> Result<Self, ParamError> {
        let name = params
            .text("period")?
            .ok_or_else(|| params.missing("period"))?;
        let period = DerivedKey::from_name(&name)
            .ok_or_else(|| params.invalid("period", "\"@day\", \"@week\" or \"@month\""))?;
        let min_units = params.whole("min_units", 1)?;
        Self::from_definition(period, min_units)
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
}

/// The limits of one period of a p chart: the lower limit never below 0,
/// the upper never above 1, and the lower never above the upper. Made only
/// by [`PeriodLimits::of`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PeriodLimits {
    lower: f64,
    upper: f64,
}

impl PeriodLimits {
    /// The three-sigma limits of a period of `units` units around the
    /// centre `p`: `p ± 3 sqrt(p (1 - p) / units)`, clipped to `[0, 1]`. The
    /// one place they are computed. A centre outside `[0, 1]` is taken at
    /// the nearer end, so the lower limit is never above the upper.
    #[must_use]
    pub fn of(centre: f64, units: u64) -> Self {
        let centre = centre.clamp(0.0, 1.0);
        let sigma = (centre * (1.0 - centre) / units.max(1) as f64).sqrt();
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
    /// unit of it was judged good, or every unit bad.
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
        let row = |key: &str, tally: &PeriodTally, standing: PeriodStanding| PeriodRow {
            key: key.to_owned(),
            units: tally.units,
            good: tally.good,
            last_unit: tally.last_unit.clone(),
            last_at: tally.last_at,
            limits: Some(PeriodLimits::of(centre, tally.units)),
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
            let limits = PeriodLimits::of(centre, tally.units);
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
        let chart = p_chart(
            &[(80, 100), (80, 100), (90, 100)],
            ReferencePeriod::Default(4),
            1,
        );
        assert_eq!((chart.reference_periods, chart.looked_at), (1, 2));
        assert!(chart.default_baseline.unwrap().shortened());
        // One day: half is none, under the floor: too short, needs 2.
        let one = p_chart(&[(80, 100)], ReferencePeriod::Default(4), 1);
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
    }
}
