//! A rate with its interval, a summary of a value, and where a rate stands
//! against a baseline.
//!
//! A rate read as a point goes up and down with every unit of work. Whether it
//! is above or below a line is a question about an interval, so the standing
//! is decided from the interval and from nothing else:
//!
//! ```text
//! lower end >= baseline   at or above
//! upper end <  baseline   below
//! otherwise               cannot tell
//! ```
//!
//! The interval is the Wilson score interval at 95%. Brown, Cai and DasGupta
//! (2001, Statistical Science 16(2)) recommend the Wilson or the equal-tailed
//! Jeffreys interval for small counts and say the Wald interval cannot be
//! trusted; the Wilson interval is a closed formula and needs no dependency.
//! It is computed in one place, [`wilson_at`], at the level of a normal
//! point: [`wilson`] is the 95% interval, and a chart reads the centre of a
//! default baseline against the 99% one ([`Z_99`]).
//!
//! Invariants:
//!
//! - a rate with nothing in its denominator has no value and no interval, and
//!   its standing is "cannot tell";
//! - the summary of a value ([`ValueSummary`]: count, median, largest, sum,
//!   mean, 90th percentile, and from [`MIN_FOR_TENTH`] units the share of
//!   the sum carried by the largest tenth) has no figure when nothing was
//!   counted, never 0; the sum of the parts of a split is the sum of the
//!   whole, because each unit is in one part;
//! - a percentile is [`quantile`], linear interpolation at `(n - 1) p`, and
//!   is computed nowhere else;
//! - the standing is a closed set of three.

use super::fact::{Amount, Rate, Verdict};
use super::metric::Series;

/// The 97.5% point of the standard normal distribution: a 95% interval.
const Z_95: f64 = 1.959_963_984_540_054;

/// An interval of a proportion; both ends are between 0 and 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval {
    /// The lower end.
    pub lower: f64,
    /// The upper end.
    pub upper: f64,
}

/// The 99.5% point of the standard normal distribution: a 99% interval.
pub const Z_99: f64 = 2.575_829_303_548_901;

/// The Wilson score interval at 95% for `good` out of `total`. `None` when
/// `total` is 0.
#[must_use]
pub fn wilson(good: u64, total: u64) -> Option<Interval> {
    wilson_at(good, total, Z_95)
}

/// The Wilson score interval for `good` out of `total` at the level of the
/// normal point `z` ([`Z_99`] for 99%): the one place the interval is
/// computed. `None` when `total` is 0.
#[must_use]
pub fn wilson_at(good: u64, total: u64, z: f64) -> Option<Interval> {
    if total == 0 || good > total {
        return None;
    }
    let n = total as f64;
    let p = good as f64 / n;
    let z2 = z * z;
    let denominator = 1.0 + z2 / n;
    let centre = (p + z2 / (2.0 * n)) / denominator;
    let half = z * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denominator;
    Some(Interval {
        lower: (centre - half).clamp(0.0, 1.0),
        upper: (centre + half).clamp(0.0, 1.0),
    })
}

/// The line a rate is read against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Baseline(f64);

impl Baseline {
    /// A baseline at the given rate.
    #[must_use]
    pub fn new(rate: Rate) -> Self {
        Self(rate.get())
    }

    /// The rate, between 0 and 1.
    #[must_use]
    pub fn get(self) -> f64 {
        self.0
    }
}

impl Default for Baseline {
    /// 0.8, unless a definition says otherwise.
    fn default() -> Self {
        Self(0.8)
    }
}

/// Where a rate stands against a baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The lower end of the interval is at or above the baseline.
    AtOrAbove,
    /// The upper end of the interval is below the baseline.
    Below,
    /// The interval holds the baseline, or there is no interval.
    CannotTell,
}

/// A rate with the count it rests on and its interval.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RateEstimate {
    /// Units judged good.
    pub good: u64,
    /// Units counted.
    pub total: u64,
    /// `good / total`; `None` when nothing was counted.
    pub rate: Option<f64>,
    /// The Wilson interval at 95%; `None` when nothing was counted.
    pub interval: Option<Interval>,
}

impl RateEstimate {
    /// The estimate from `good` out of `total`.
    #[must_use]
    pub fn new(good: u64, total: u64) -> Self {
        let interval = wilson(good, total);
        Self {
            good,
            total,
            rate: interval.map(|_| good as f64 / total as f64),
            interval,
        }
    }

    /// The estimate of a series of a rate.
    #[must_use]
    pub fn of(series: &Series<Verdict>) -> Self {
        let good = series
            .points()
            .iter()
            .filter(|point| point.value == Verdict::Good)
            .count();
        Self::new(good as u64, series.points().len() as u64)
    }

    /// Where the rate stands against the baseline.
    #[must_use]
    pub fn standing(&self, baseline: Baseline) -> Standing {
        match self.interval {
            Some(interval) if interval.lower >= baseline.get() => Standing::AtOrAbove,
            Some(interval) if interval.upper < baseline.get() => Standing::Below,
            _ => Standing::CannotTell,
        }
    }
}

/// A summary of a series of a value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ValueSummary {
    /// Units counted.
    pub count: u64,
    /// The median; `None` when nothing was counted.
    pub median: Option<f64>,
    /// The largest value; `None` when nothing was counted.
    pub max: Option<f64>,
    /// The sum of the values; `None` when nothing was counted (never 0 for
    /// nothing).
    pub sum: Option<f64>,
    /// The mean; `None` when nothing was counted.
    pub mean: Option<f64>,
    /// The 90th percentile ([`quantile`] at 0.9); `None` when nothing was
    /// counted.
    pub p90: Option<f64>,
    /// The share of the sum carried by the largest tenth of the units (the
    /// `count / 10` largest, rounded down), between 0 and 1; `None` below
    /// [`MIN_FOR_TENTH`] units or when the sum is 0.
    pub largest_tenth_share: Option<f64>,
}

/// The fewest units the share of the largest tenth is given for.
pub const MIN_FOR_TENTH: u64 = 10;

/// The `p` quantile of sorted values, by linear interpolation between the two
/// values around position `(n - 1) p`: the one rule of a percentile, for the
/// summary of a value and for the summary of draws. `None` when there is no
/// value or `p` is outside `[0, 1]`.
#[must_use]
pub fn quantile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() || !(0.0..=1.0).contains(&p) {
        return None;
    }
    let position = (sorted.len() - 1) as f64 * p;
    let below = position.floor();
    let index = below as usize;
    let low = *sorted.get(index)?;
    let high = sorted.get(index + 1).copied().unwrap_or(low);
    Some(low + (position - below) * (high - low))
}

/// The median of values: the one in the middle, or the mean of the two in the
/// middle of an even count. `None` when there is no value.
#[must_use]
pub fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    match sorted.len() {
        0 => None,
        len if len % 2 == 1 => sorted.get(len / 2).copied(),
        len => match (sorted.get(len / 2 - 1), sorted.get(len / 2)) {
            (Some(low), Some(high)) => Some((low + high) / 2.0),
            _ => None,
        },
    }
}

impl ValueSummary {
    /// The summary of a series of a value.
    #[must_use]
    pub fn of(series: &Series<Amount>) -> Self {
        let values: Vec<f64> = series.points().iter().map(|p| p.value.get()).collect();
        Self::of_values(&values)
    }

    /// The summary of values, in any order.
    #[must_use]
    pub fn of_values(values: &[f64]) -> Self {
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        let count = sorted.len() as u64;
        let sum = (!sorted.is_empty()).then(|| sorted.iter().sum::<f64>());
        let largest_tenth_share = match sum {
            Some(sum) if count >= MIN_FOR_TENTH && sum > 0.0 => {
                let tenth = sorted.len() / 10;
                let top: f64 = sorted.iter().rev().take(tenth).sum();
                Some(top / sum)
            }
            _ => None,
        };
        Self {
            count,
            median: median(&sorted),
            max: sorted.last().copied(),
            sum,
            mean: sum.map(|sum| sum / sorted.len() as f64),
            p90: quantile(&sorted, 0.9),
            largest_tenth_share,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::metric::tests::{cost_series, rate_series};

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() < 5e-4
    }

    #[test]
    fn the_wilson_interval_matches_published_values() {
        // Newcombe (1998), Statistics in Medicine 17(8): 857-872, table I,
        // the score method without continuity correction.
        for (good, total, lower, upper) in [
            (81, 263, 0.2553, 0.3662),
            (15, 148, 0.0624, 0.1605),
            (0, 20, 0.0, 0.1611),
            (1, 29, 0.0061, 0.1718),
        ] {
            let interval = wilson(good, total).unwrap();
            assert!(
                close(interval.lower, lower),
                "{good}/{total} lower {}",
                interval.lower
            );
            assert!(
                close(interval.upper, upper),
                "{good}/{total} upper {}",
                interval.upper
            );
        }
    }

    #[test]
    fn nothing_counted_gives_no_interval_and_cannot_tell() {
        let estimate = RateEstimate::new(0, 0);
        assert_eq!(estimate.rate, None);
        assert_eq!(estimate.interval, None);
        assert_eq!(estimate.standing(Baseline::default()), Standing::CannotTell);
    }

    #[test]
    fn the_standing_is_decided_by_the_interval() {
        // 98/100: [0.930, 0.994]; 50/100: [0.404, 0.596]; 8/10: [0.490, 0.943].
        let baseline = Baseline::default();
        assert_eq!(
            RateEstimate::new(98, 100).standing(baseline),
            Standing::AtOrAbove
        );
        assert_eq!(
            RateEstimate::new(50, 100).standing(baseline),
            Standing::Below
        );
        assert_eq!(
            RateEstimate::new(8, 10).standing(baseline),
            Standing::CannotTell
        );
    }

    #[test]
    fn the_estimate_of_a_series_counts_its_good_points() {
        let estimate = RateEstimate::of(&rate_series(&[true, true, false, true]));
        assert_eq!((estimate.good, estimate.total), (3, 4));
        assert!(close(estimate.rate.unwrap(), 0.75));
    }

    #[test]
    fn the_summary_of_a_value_is_count_median_and_largest() {
        let odd = ValueSummary::of(&cost_series(&[3.0, 1.0, 2.0]));
        assert_eq!((odd.count, odd.median, odd.max), (3, Some(2.0), Some(3.0)));
        let even = ValueSummary::of(&cost_series(&[4.0, 1.0, 2.0, 3.0]));
        assert_eq!(even.median, Some(2.5));
        let empty = ValueSummary::of(&cost_series(&[]));
        assert_eq!((empty.count, empty.median, empty.max), (0, None, None));
    }

    #[test]
    fn the_summary_gives_sum_mean_p90_and_the_share_of_the_largest_tenth() {
        // 1 to 10: sum 55, mean 5.5; p90 at position 9 x 0.9 = 8.1, between
        // 9 and 10: 9.1; the largest tenth is the one unit of 10: 10/55.
        let values: Vec<f64> = (1..=10).map(f64::from).collect();
        let summary = ValueSummary::of(&cost_series(&values));
        assert_eq!(summary.sum, Some(55.0));
        assert_eq!(summary.mean, Some(5.5));
        assert!((summary.p90.unwrap() - 9.1).abs() < 1e-12);
        assert!((summary.largest_tenth_share.unwrap() - 10.0 / 55.0).abs() < 1e-12);
        // Nine units: no share of the largest tenth.
        let nine = ValueSummary::of(&cost_series(&values[..9]));
        assert_eq!(nine.largest_tenth_share, None);
        assert_eq!(nine.sum, Some(45.0));
        // Twenty units, two of 100 among 1s: the largest tenth (2 units)
        // carries 200 of 218.
        let mut skewed = vec![1.0; 18];
        skewed.extend([100.0, 100.0]);
        let share = ValueSummary::of_values(&skewed)
            .largest_tenth_share
            .unwrap();
        assert!((share - 200.0 / 218.0).abs() < 1e-12);
        // Nothing counted gives no figure, not 0.
        let empty = ValueSummary::of(&cost_series(&[]));
        assert_eq!(
            (empty.sum, empty.mean, empty.p90, empty.largest_tenth_share),
            (None, None, None, None)
        );
        // A sum of 0 carries no share.
        assert_eq!(
            ValueSummary::of_values(&[0.0; 10]).largest_tenth_share,
            None
        );
    }

    #[test]
    fn a_quantile_interpolates_between_its_neighbours() {
        let sorted = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(quantile(&sorted, 0.5), Some(3.0));
        assert_eq!(quantile(&sorted, 0.0), Some(1.0));
        assert_eq!(quantile(&sorted, 1.0), Some(5.0));
        // Position (5 - 1) x 0.9 = 3.6: 4 + 0.6 x (5 - 4).
        assert!((quantile(&sorted, 0.9).unwrap() - 4.6).abs() < 1e-12);
        assert_eq!(quantile(&[], 0.5), None);
        assert_eq!(quantile(&sorted, 1.5), None);
    }

    #[test]
    fn the_median_of_an_even_count_is_the_mean_of_the_two_in_the_middle() {
        assert_eq!(median(&[4.0, 1.0, 3.0, 2.0]), Some(2.5));
        assert_eq!(median(&[5.0]), Some(5.0));
        assert_eq!(median(&[]), None);
    }
}
