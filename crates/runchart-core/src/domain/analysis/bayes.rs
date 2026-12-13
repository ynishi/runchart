//! A Bayesian estimate of a rate: the posterior Beta distribution, the
//! probability that the rate is at or above the baseline, and the 95%
//! credible interval.
//!
//! ```text
//! good / total, prior Beta(a, b)
//!        │
//!        ▼
//! posterior Beta(a + good, b + total - good)
//!        ├─► probability at or above baseline = 1 - I_baseline(a', b')
//!        └─► credible interval = the 2.5% and 97.5% quantiles
//! ```
//!
//! The uniform prior Beta(1, 1) is always given. A declared prior is a mean
//! `m` and a strength `s` (the number of units the assumption is worth), and
//! is Beta(m s, (1 - m) s); its figures are given beside the uniform ones and
//! a note says it is an assumption, not a measurement.
//!
//! Method `bayes`, for a rate metric. Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `prior` | none | a table `{ mean, strength }`: `mean` strictly between 0 and 1, `strength` above 0 |
//!
//! Figures, by label:
//!
//! - `good`: the units judged good out of the units counted;
//! - `baseline`: the baseline of the metric.
//!
//! Parts: `uniform prior`, and `declared prior` when one is declared. Each
//! holds `posterior a`, `posterior b`, `posterior mean`, `probability at or
//! above baseline` and `credible interval`; the declared one first holds
//! `prior mean` and `prior strength`.
//!
//! Invariants:
//!
//! - the finding never carries a conclusion: the probability is a degree of
//!   belief, not a verdict;
//! - with no unit counted the finding is unavailable, with the reason
//!   `none yet`.

use std::sync::Arc;

use super::special::{beta_cdf, beta_quantile};
use super::{
    Analysis, Evidence, Finding, Labelled, Method, ParamError, Params, Part, Quantity,
    RateAnalysis, RateInput, Shape, Unit, labelled,
};
use crate::domain::fact::Verdict;

/// The name of the method.
const NAME: &str = "bayes";

/// A Bayesian estimate of a rate against its baseline.
pub const BAYES: Method = Method::new(
    NAME,
    "the probability a rate is at or above its baseline, with a 95% credible interval",
    Shape::Rate,
    build,
);

/// A declared prior: its mean and the number of units it is worth.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Prior {
    mean: f64,
    strength: f64,
}

/// The analysis, with its parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bayes {
    prior: Option<Prior>,
}

fn build(params: &mut Params) -> Result<Analysis, ParamError> {
    let prior = match params.table("prior")? {
        None => None,
        Some(mut table) => {
            let mean = table.number("mean")?.ok_or_else(|| table.missing("mean"))?;
            if mean <= 0.0 || mean >= 1.0 {
                return Err(table.invalid("mean", "a number strictly between 0 and 1"));
            }
            let strength = table
                .number("strength")?
                .ok_or_else(|| table.missing("strength"))?;
            if strength <= 0.0 {
                return Err(table.invalid("strength", "a number above 0"));
            }
            table.finish()?;
            Some(Prior { mean, strength })
        }
    };
    Ok(Analysis::Rate(Arc::new(Bayes { prior })))
}

/// The figures of the posterior Beta(a, b) against the baseline, after the
/// figures given first.
fn posterior(heading: &str, mut figures: Vec<Labelled>, a: f64, b: f64, baseline: f64) -> Part {
    let failed = || Quantity::Missing("could not be computed".to_owned());
    let above = beta_cdf(baseline, a, b).map(|below| 1.0 - below);
    let interval = beta_quantile(0.025, a, b).zip(beta_quantile(0.975, a, b));
    figures.push(labelled("posterior a", Quantity::scalar(a, Unit::Number)));
    figures.push(labelled("posterior b", Quantity::scalar(b, Unit::Number)));
    figures.push(labelled(
        "posterior mean",
        Quantity::scalar(a / (a + b), Unit::Proportion),
    ));
    figures.push(labelled(
        "probability at or above baseline",
        above.map_or_else(failed, |p| Quantity::scalar(p, Unit::Probability)),
    ));
    figures.push(labelled(
        "credible interval",
        interval.map_or_else(failed, |(lower, upper)| {
            Quantity::interval95(lower, upper, Unit::Proportion)
        }),
    ));
    Part {
        heading: heading.to_owned(),
        figures,
    }
}

impl RateAnalysis for Bayes {
    fn analyse(&self, input: &RateInput<'_>) -> Finding {
        let points = input.series.points();
        let total = points.len() as u64;
        if total == 0 {
            return Finding::unavailable(NAME, "none yet");
        }
        let good = points
            .iter()
            .filter(|point| point.value == Verdict::Good)
            .count() as u64;
        let bad = total.saturating_sub(good) as f64;
        let good_f = good as f64;
        let baseline = input.baseline.get();
        let mut finding = Finding::new(NAME, Evidence::Enough)
            .figure(
                "good",
                Quantity::Fraction {
                    part: good,
                    whole: total,
                },
            )
            .figure("baseline", Quantity::scalar(baseline, Unit::Proportion))
            .part(posterior(
                "uniform prior",
                Vec::new(),
                1.0 + good_f,
                1.0 + bad,
                baseline,
            ))
            .note("the probability is a degree of belief, not a verdict");
        if let Some(prior) = self.prior {
            let declared = vec![
                labelled("prior mean", Quantity::scalar(prior.mean, Unit::Proportion)),
                labelled(
                    "prior strength",
                    Quantity::scalar(prior.strength, Unit::Number),
                ),
            ];
            finding = finding
                .part(posterior(
                    "declared prior",
                    declared,
                    prior.mean * prior.strength + good_f,
                    (1.0 - prior.mean) * prior.strength + bad,
                    baseline,
                ))
                .note("the declared prior is an assumption, not a measurement");
        }
        finding
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::domain::analysis::{Param, build as build_method};
    use crate::domain::estimate::Baseline;
    use crate::domain::metric::tests::rate_series;

    fn verdicts(good: usize, total: usize) -> Vec<bool> {
        (0..total).map(|index| index < good).collect()
    }

    fn prior(mean: f64, strength: f64) -> BTreeMap<String, Param> {
        BTreeMap::from([(
            "prior".to_owned(),
            Param::Table(BTreeMap::from([
                ("mean".to_owned(), Param::Number(mean)),
                ("strength".to_owned(), Param::Number(strength)),
            ])),
        )])
    }

    fn run(given: BTreeMap<String, Param>, good: usize, total: usize) -> Finding {
        let Analysis::Rate(analysis) = build_method(NAME, given).unwrap() else {
            panic!("a rate analysis");
        };
        let series = rate_series(&verdicts(good, total));
        analysis.analyse(&RateInput {
            series: &series,
            baseline: Baseline::default(),
            rounds: &BTreeMap::new(),
        })
    }

    fn figure<'a>(finding: &'a Finding, heading: &str, label: &str) -> &'a Quantity {
        let part = finding.parts().iter().find(|p| p.heading == heading);
        let figure = part.and_then(|p| p.figures.iter().find(|f| f.label == label));
        &figure.unwrap().quantity
    }

    /// The probability at or above the baseline under a prior.
    fn above(finding: &Finding, heading: &str) -> f64 {
        match figure(finding, heading, "probability at or above baseline") {
            Quantity::Scalar { value, .. } => *value,
            other => panic!("{other:?}"),
        }
    }

    fn interval(finding: &Finding) -> (f64, f64) {
        match figure(finding, "uniform prior", "credible interval") {
            Quantity::Interval { lower, upper, .. } => (*lower, *upper),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_worked_values_of_the_issue() {
        // Against 0.8: 1 - 0.8^6, 1 - I_0.8(4, 2), and 1 - 0.8^9.
        let p = above(&run(BTreeMap::new(), 5, 5), "uniform prior");
        assert!((p - 0.737856).abs() < 1e-9, "{p}");
        let p = above(&run(BTreeMap::new(), 3, 4), "uniform prior");
        assert!((p - 0.26272).abs() < 1e-9, "{p}");
        let declared = run(prior(0.8, 5.0), 5, 5);
        let p = above(&declared, "declared prior");
        assert!((p - 0.865782272).abs() < 1e-9, "{p}");
        assert!(
            declared
                .notes()
                .iter()
                .any(|note| note.contains("assumption, not a measurement"))
        );
        assert_eq!(declared.parts().len(), 2);
    }

    #[test]
    fn the_credible_interval_matches_a_reference_table() {
        // The quantiles of Beta(1 + good, 1 + total - good), found by
        // bisection on the binomial sum I_x(a, b) = P(Bin(a + b - 1, x) >= a).
        for (good, total, lower, upper) in [
            (3, 4, 0.2835820639, 0.9472550495),
            (5, 5, 0.5407418736, 0.9957892555),
            (0, 10, 0.0022989722, 0.2849141529),
            (10, 10, 0.7150858471, 0.9977010278),
            (81, 263, 0.2553018479, 0.3662905935),
            (15, 148, 0.0626368536, 0.1606024457),
            (800, 1000, 0.7740628389, 0.8236076225),
            (0, 1000, 0.0000252922, 0.0036784123),
            (1000, 1000, 0.9963215877, 0.9999747078),
        ] {
            let (low, high) = interval(&run(BTreeMap::new(), good, total));
            assert!((low - lower).abs() < 1e-8, "{good}/{total} lower {low}");
            assert!((high - upper).abs() < 1e-8, "{good}/{total} upper {high}");
        }
    }

    #[test]
    fn the_probability_is_0_and_1_at_the_edges_of_a_large_count() {
        let p = above(&run(BTreeMap::new(), 0, 1000), "uniform prior");
        assert!(p < 1e-12, "{p}");
        let p = above(&run(BTreeMap::new(), 1000, 1000), "uniform prior");
        assert!(p > 1.0 - 1e-12, "{p}");
        // 800/1000 against 0.8: P(Bin(1001, 0.8) <= 800), summed term by term.
        let p = above(&run(BTreeMap::new(), 800, 1000), "uniform prior");
        assert!((p - 0.4873936367).abs() < 1e-8, "{p}");
    }

    #[test]
    fn no_unit_counted_is_none_yet_and_nothing_is_ever_a_verdict() {
        let empty = run(BTreeMap::new(), 0, 0);
        assert_eq!(
            empty.evidence(),
            &Evidence::Unavailable("none yet".to_owned())
        );
        assert!(empty.figures().is_empty());
        for (good, total) in [(0, 0), (3, 4), (5, 5), (1000, 1000)] {
            assert_eq!(run(prior(0.8, 5.0), good, total).conclusion(), None);
        }
    }

    #[test]
    fn a_prior_outside_its_domain_is_refused() {
        for (mean, strength) in [(0.0, 5.0), (1.0, 5.0), (0.5, 0.0), (0.5, -1.0)] {
            assert!(matches!(
                build_method(NAME, prior(mean, strength)),
                Err(ParamError::Invalid { .. })
            ));
        }
        let mut given = prior(0.8, 5.0);
        if let Some(Param::Table(table)) = given.get_mut("prior") {
            table.insert("weight".to_owned(), Param::Number(1.0));
        }
        assert!(matches!(
            build_method(NAME, given),
            Err(ParamError::UnknownKey { ref key, .. }) if key == "weight"
        ));
        let only_mean = BTreeMap::from([(
            "prior".to_owned(),
            Param::Table(BTreeMap::from([("mean".to_owned(), Param::Number(0.8))])),
        )]);
        assert!(matches!(
            build_method(NAME, only_mean),
            Err(ParamError::Missing { ref key, .. }) if key == "strength"
        ));
    }
}
