//! XmR, the chart of individual values and moving ranges: its scale and the
//! reading of its key, its limits, and the chart. The method is in the doc
//! of [`crate::domain::chart`].
//!
//! Known limit: the centre of a default baseline of XmR is not read against
//! the rest of the series, as that of a CUSUM is
//! ([`FarCentre`](crate::domain::chart::FarCentre)): no note says when the
//! mean after the baseline is far from its centre.

use crate::domain::analysis::{ParamError, Params};
use crate::domain::fact::Amount;
use crate::domain::metric::{Point, Series};
use crate::domain::period::TimeRange;

use super::cusum::{ChanceReading, FalseSignals};
use super::signals::{AtEnd, Raised, SignalPoint, Signals, Tally, ValueRule};
use super::{DefaultBaseline, MIN_REFERENCE_VALUE, RUN_LENGTH, ReferencePeriod};

const XMR_LIMIT: f64 = 2.66;
const XMR_RANGE_LIMIT: f64 = 3.267;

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
    /// name. The one place a scale is read from its name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "linear" => Some(Self::Linear),
            "log" => Some(Self::Log),
            _ => None,
        }
    }

    /// Takes the key `scale`: `"linear"` (the default) or `"log"`, read by
    /// [`Scale::from_name`]. The one place the key is read, for a chart of
    /// the definitions file or of `chart --metric` and for the `xmr`
    /// analysis.
    ///
    /// # Errors
    ///
    /// The key holds something else than one of the two names.
    pub fn from_params(params: &mut Params) -> Result<Self, ParamError> {
        match params.text("scale")? {
            None => Ok(Self::default()),
            Some(name) => Self::from_name(&name)
                .ok_or_else(|| params.invalid("scale", "\"linear\" or \"log\"")),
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
    /// The span of the moments of the reference points; `None` for none.
    pub reference_range: Option<TimeRange>,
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
    /// How a default baseline was fitted to the series; `None` for a
    /// declared one.
    pub default_baseline: Option<DefaultBaseline>,
    /// What the same series shows on the log scale, when this chart is on
    /// the linear scale and has more points to look at than chance gives
    /// while the log scale has not ([`LogScaleReading`]); `None` otherwise.
    pub log_scale: Option<LogScaleReading>,
}

/// The points to look at that the three rules of XmR raise by chance, a
/// point looked at, on independent values of a normal distribution with the
/// limits known: a point beyond the limits (three standard deviations
/// either way, 0.0027), a range above its limit (3.267 mean ranges, 0.0092)
/// and a run that reaches [`RUN_LENGTH`] on one side (`2^-8`, 0.0039); their
/// sum is 0.0158. Limits worked out from a short baseline raise more than
/// this, which is why the count of a chart is never read against it alone
/// ([`LogScaleReading`]).
pub const XMR_CHANCE_RATE: f64 = 0.016;

/// A chart on the linear scale with more points to look at than chance
/// gives, whose series has no more than chance gives on the log scale: the
/// mark of a value with a long tail, which the limits of the linear scale
/// do not fit. Made only by a chart on the linear scale, so it is always
/// that pair of readings.
///
/// Both counts are read as a rate chart reads its signals
/// ([`FalseSignals`]): against the 99% quantile of the count
/// [`XMR_CHANCE_RATE`] gives over the points looked at. The count of the
/// linear scale above it says little on its own: a baseline of few points,
/// or a level that moved, gives the same. Those show on the log scale too,
/// and a long tail does not; so the reading is made only when the log
/// scale is within what chance gives. It is a pointer to the other scale
/// and changes no limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogScaleReading {
    /// The count of this chart, on the linear scale: above what chance
    /// gives.
    pub linear: FalseSignals,
    /// The count of the same series and baseline on the log scale, over the
    /// points looked at there: within what chance gives.
    pub log: FalseSignals,
    /// Values of 0 the log scale leaves out, of the reference period and
    /// of the points looked at.
    pub left_out_at_zero: usize,
}

impl LogScaleReading {
    /// The reading in words: the two counts, each against what chance
    /// gives, and what they say together. The one place they are written;
    /// a view adds how to ask for the log scale.
    #[must_use]
    pub fn words(&self) -> String {
        let zeros = if self.left_out_at_zero == 0 {
            String::new()
        } else {
            format!(" ({} values of 0 left out there)", self.left_out_at_zero)
        };
        format!(
            "{} of the {} points looked at are points to look at, more than chance gives on values of a normal distribution (about {:.1}, at most {} at 99%); on the log scale the same series has {} of {}, within what chance gives{zeros}: as a value with a long tail reads, which the limits of the linear scale do not fit",
            self.linear.count(),
            self.linear.points(),
            self.linear.expected(),
            self.linear.at_most(),
            self.log.count(),
            self.log.points(),
        )
    }

    /// The reading of a chart on the linear scale with `count` points to
    /// look at (`signals`) among the points `after` the reference; `None`
    /// when the count is within what chance gives, when the series cannot
    /// be charted on the log scale, or when the log scale has more than
    /// chance gives as well.
    ///
    /// The log scale leaves the values of 0 out, so the two scales are also
    /// compared on the points both look at: the points to look at of the
    /// linear chart among the values above 0 have to be more than chance
    /// gives too. Otherwise values of 0 are what the linear chart found (a
    /// value that fell to 0), and the log scale would only hide them.
    fn of(
        series: &Series<Amount>,
        reference: &ReferencePeriod,
        after: &[Point<Amount>],
        signals: &Signals<ValueRule>,
    ) -> Option<Self> {
        let arl = 1.0 / XMR_CHANCE_RATE;
        let linear = FalseSignals::of(after.len(), arl, signals.count);
        if linear.reading() != ChanceReading::Above {
            return None;
        }
        // The points the log scale looks at: a value of 0 has no logarithm.
        let on_both = |number: usize| {
            number
                .checked_sub(1)
                .and_then(|index| after.get(index))
                .is_some_and(|point| Scale::Log.of(point.value.get()).is_some())
        };
        let looked = (1..=after.len()).filter(|number| on_both(*number)).count();
        let among_them = signals
            .list
            .iter()
            .filter(|raised| on_both(raised.point.number))
            .count();
        if FalseSignals::of(looked, arl, among_them).reading() != ChanceReading::Above {
            return None;
        }
        let on_log = ValueChart::of(series, reference, Scale::Log);
        let log = FalseSignals::of(looked, arl, on_log.signals.as_ref()?.count);
        (log.reading() == ChanceReading::Within).then_some(Self {
            linear,
            log,
            left_out_at_zero: on_log.left_out_at_zero,
        })
    }
}

impl ValueChart {
    /// Draws the XmR chart of a series of a value on a scale.
    #[must_use]
    pub fn of(series: &Series<Amount>, reference: &ReferencePeriod, scale: Scale) -> Self {
        let have = series.points().len();
        let (parts, fitted) = reference.split(series.points(), MIN_REFERENCE_VALUE);
        let too_short = |reference_points: usize, need: usize| Self {
            limits: None,
            reference_points,
            reference_range: None,
            looked_at: 0,
            state: ValueState::TooShort { have, need },
            scale,
            left_out_at_zero: 0,
            signals: None,
            default_baseline: fitted,
            log_scale: None,
        };
        let (before, after) = match parts {
            Ok(parts) => parts,
            Err(need) => return too_short(have, need),
        };
        let range = TimeRange::of(before.iter().map(|point| point.at));
        if before.len() < MIN_REFERENCE_VALUE {
            let mut chart = too_short(before.len(), MIN_REFERENCE_VALUE);
            chart.state = ValueState::ReferenceTooShort {
                have: before.len(),
                need: MIN_REFERENCE_VALUE,
            };
            chart.reference_range = range;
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
            chart.reference_range = range;
            return chart;
        }
        let lines = Lines::of(&reference_values, scale);
        let limits = lines.reported(scale);
        if after.is_empty() {
            let mut chart = too_short(before.len(), before.len() + 1);
            chart.limits = Some(limits);
            chart.left_out_at_zero = left_out;
            chart.reference_range = range;
            return chart;
        }
        let (first, signals) = value_signals(&lines, reference_values.last().copied(), &looked);
        let state = match first {
            Some(Raised { point, rule }) => ValueState::LookAt { point, rule },
            None => ValueState::InControl,
        };
        let log_scale = (scale == Scale::Linear)
            .then(|| LogScaleReading::of(series, reference, after, &signals))
            .flatten();
        Self {
            limits: Some(limits),
            reference_points: before.len(),
            reference_range: range,
            looked_at: after.len(),
            state,
            scale,
            left_out_at_zero: left_out,
            signals: Some(signals),
            default_baseline: fitted,
            log_scale,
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::fact::Timestamp;
    use crate::domain::metric::tests::cost_series;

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
    fn a_value_reference_period_that_holds_too_few_points_says_so() {
        // The points are at 0, 1000, 2000, ...: four of them are before
        // 4000, the moment of the fifth, which is looked at.
        let chart = ValueChart::of(
            &cost_series(&[1.0; 20]),
            &ReferencePeriod::Until(Timestamp::from_millis(4000)),
            Scale::Linear,
        );
        assert_eq!(
            chart.state,
            ValueState::ReferenceTooShort { have: 4, need: 8 }
        );
        assert!(chart.limits.is_none());
    }

    #[test]
    fn a_default_baseline_of_a_value_is_half_a_short_series() {
        use crate::domain::chart::{Bounds, Chosen, DefaultCount};
        let default = ReferencePeriod::Default(DefaultCount::Tenth(Bounds::new(20, 100)));
        // 30 points: a tenth is 3, held at the least of 20; half is 15,
        // under 20 and above the floor of 8.
        let chart = ValueChart::of(&cost_series(&[1.0; 30]), &default, Scale::Linear);
        assert_eq!((chart.reference_points, chart.looked_at), (15, 15));
        let fitted = chart.default_baseline.unwrap();
        assert!(fitted.shortened());
        assert_eq!(fitted.chosen(), Chosen::Least);
        // XmR reads no centre against the rest of the series.
        assert_eq!(fitted.far(), None);
        // 15 points: half is 7, under the floor: too short, needs 16.
        let short = ValueChart::of(&cost_series(&[1.0; 15]), &default, Scale::Linear);
        assert_eq!(short.state, ValueState::TooShort { have: 15, need: 16 });
        // 500 points: a tenth, 50; 2000 points: a tenth is 200, held at
        // the most of 100.
        let tenth = ValueChart::of(&cost_series(&[1.0; 500]), &default, Scale::Linear);
        assert_eq!(tenth.reference_points, 50);
        assert_eq!(tenth.default_baseline.unwrap().chosen(), Chosen::Tenth);
        let most = ValueChart::of(&cost_series(&[1.0; 2000]), &default, Scale::Linear);
        assert_eq!(most.reference_points, 100);
        assert_eq!(most.default_baseline.unwrap().chosen(), Chosen::Most);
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
        // The baseline: the eight points at 0 s to 7 s.
        let range = chart.reference_range.unwrap();
        assert_eq!(range.last(), Timestamp::from_millis(7000));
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
    fn a_value_chart_keeps_every_signal_and_the_list_is_as_long_as_the_count() {
        let chart = value_chart(&[30.0, 11.0, 30.0, 11.0, 11.0]);
        let signals = chart.signals.unwrap();
        assert_eq!(signals.list.len(), signals.count);
        let numbers: Vec<usize> = signals.list.iter().map(|r| r.point.number).collect();
        assert_eq!(numbers, [1, 3]);
        assert_eq!(signals.list.last(), signals.latest.as_ref());
    }

    #[test]
    fn a_scale_is_read_from_its_name_and_gives_it_back() {
        use crate::domain::analysis::Param;
        use std::collections::BTreeMap;
        for scale in [Scale::Linear, Scale::Log] {
            assert_eq!(Scale::from_name(scale.name()), Some(scale));
        }
        assert_eq!(Scale::from_name("square"), None);
        let read =
            |given: BTreeMap<String, Param>| Scale::from_params(&mut Params::new("chart", given));
        assert_eq!(read(BTreeMap::new()), Ok(Scale::Linear));
        let square = BTreeMap::from([("scale".to_owned(), Param::Text("square".to_owned()))]);
        assert!(matches!(
            read(square),
            Err(ParamError::Invalid { ref key, .. }) if key == "scale"
        ));
    }

    /// `count` values, each made from one standard normal draw of a seeded
    /// generator: the same series every run.
    fn drawn(seed: u64, count: usize, value: impl Fn(usize, f64) -> f64) -> Vec<f64> {
        let mut generator = crate::domain::analysis::random::Generator::new(seed);
        (0..count)
            .map(|index| value(index, generator.normal()))
            .collect()
    }

    fn count_of(chart: &ValueChart) -> usize {
        chart.signals.as_ref().map_or(0, |signals| signals.count)
    }

    #[test]
    fn a_long_tailed_value_on_the_linear_scale_is_read_against_the_log_scale() {
        // A baseline of 100 points and 500 looked at: chance gives about
        // 500 x 0.016 = 8 points to look at, and at most 15 at 99%.
        let reference = ReferencePeriod::First(100);
        let at_most = 15;

        // Values of a log-normal distribution (the exponential of a
        // standard normal draw): a long right tail.
        let long_tailed = cost_series(&drawn(7, 600, |_, z| z.exp()));
        let linear = ValueChart::of(&long_tailed, &reference, Scale::Linear);
        let log = ValueChart::of(&long_tailed, &reference, Scale::Log);
        let reading = linear.log_scale.expect("the linear chart has the reading");
        assert_eq!(reading.linear.points(), 500);
        assert!((reading.linear.expected() - 8.0).abs() < 1e-9);
        assert_eq!(reading.linear.at_most(), at_most);
        assert_eq!(reading.linear.count(), count_of(&linear));
        assert_eq!(reading.linear.reading(), ChanceReading::Above);
        assert!(count_of(&linear) as u64 > at_most);
        // The count on the log scale is that of the chart drawn there.
        assert_eq!(reading.log.points(), 500);
        assert_eq!(reading.log.count(), count_of(&log));
        assert_eq!(reading.log.reading(), ChanceReading::Within);
        assert!(count_of(&log) as u64 <= at_most);
        assert_eq!(reading.left_out_at_zero, 0);
        let words = reading.words();
        assert!(
            words.starts_with(&format!(
                "{} of the 500 points looked at are points to look at, more than chance gives",
                count_of(&linear)
            )),
            "{words}"
        );
        assert!(
            words.contains(&format!(
                "(about 8.0, at most 15 at 99%); on the log scale the same series has {} of 500, within what chance gives:",
                count_of(&log)
            )),
            "{words}"
        );
        // The limits of the linear chart are as they were worked out.
        assert!(linear.limits.is_some());
        // The chart on the log scale carries no reading: it is that scale.
        assert_eq!(log.log_scale, None);

        // The same draws as values of a normal distribution far from 0:
        // within what chance gives, and no reading.
        let even = cost_series(&drawn(7, 600, |_, z| 100.0 + 10.0 * z));
        let chart = ValueChart::of(&even, &reference, Scale::Linear);
        assert!(count_of(&chart) as u64 <= at_most, "{}", count_of(&chart));
        assert_eq!(chart.log_scale, None);

        // A level that moved up half way: more points to look at than
        // chance gives on the linear scale and on the log scale too, so
        // the log scale is not what is the matter, and there is no reading.
        let moved = drawn(7, 600, |index, z| {
            100.0 + 10.0 * z + if index >= 350 { 30.0 } else { 0.0 }
        });
        let moved = cost_series(&moved);
        let on_linear = ValueChart::of(&moved, &reference, Scale::Linear);
        let on_log = ValueChart::of(&moved, &reference, Scale::Log);
        assert!(count_of(&on_linear) as u64 > at_most);
        assert!(count_of(&on_log) as u64 > at_most);
        assert_eq!(on_linear.log_scale, None);

        // Values of 0 among the points looked at: the log scale leaves
        // them out, and its count is read over the points it looks at.
        let with_zeros = drawn(7, 600, |index, z| {
            if index >= 125 && (index - 125) % 50 == 0 {
                0.0
            } else {
                z.exp()
            }
        });
        let chart = ValueChart::of(&cost_series(&with_zeros), &reference, Scale::Linear);
        let reading = chart.log_scale.expect("a reading with values of 0");
        assert_eq!(reading.left_out_at_zero, 10);
        assert_eq!(reading.log.points(), 490);
        assert!(
            reading.words().contains("(10 values of 0 left out there)"),
            "{}",
            reading.words()
        );

        // A value that fell to 0: the linear chart looks at the values of
        // 0, which the log scale leaves out. Among the values above 0 the
        // linear chart has no more than chance gives, so there is no
        // reading: the log scale would only hide what was found.
        let fell = drawn(7, 600, |index, z| {
            if (100..400).contains(&index) {
                0.0
            } else {
                10.0 + z
            }
        });
        let chart = ValueChart::of(&cost_series(&fell), &reference, Scale::Linear);
        assert!(count_of(&chart) as u64 > at_most, "{}", count_of(&chart));
        assert_eq!(chart.log_scale, None);
        // Every point looked at 0: nothing is left to compare.
        let all_zero = drawn(7, 600, |index, z| if index < 100 { 10.0 + z } else { 0.0 });
        let chart = ValueChart::of(&cost_series(&all_zero), &reference, Scale::Linear);
        assert!(count_of(&chart) as u64 > at_most);
        assert_eq!(chart.log_scale, None);

        // A series too short to chart has no reading.
        let short = ValueChart::of(&cost_series(&[1.0; 5]), &reference, Scale::Linear);
        assert_eq!(short.log_scale, None);
    }
}
