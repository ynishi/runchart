//! A paired comparison: the same cases under two conditions.
//!
//! Two groups compared as independent samples throw away that the same piece
//! of work was done in both. When the trials name their case (`case` in the
//! records), the units of the two groups are paired by it, and the
//! difference of the two rates is read over the pairs:
//!
//! ```text
//! each group: unit ──latest trial──► its case (none: left out, counted)
//!             several units of one case: the latest stands (counted)
//!                      │
//! cases in both groups ──► pairs:      other good   other bad
//!                          ref good    both good    worse in the other
//!                          ref bad     better       both bad
//!                      │
//!   difference other - reference = (better - worse) / pairs, with the
//!   Newcombe interval for paired proportions; the exact sign test on the
//!   discordant pairs (better + worse)
//! ```
//!
//! The case of a unit is the case of its latest trial, as the slice decides
//! it (the trial its group and period are read at). A case with several
//! units in one group is paired by its latest unit: the unit whose latest
//! trial is the latest (a tie: the greater unit id). The finding prints the
//! rule in a note and counts the units it left out.
//!
//! The interval is method 10 of Newcombe (1998), "Improved confidence
//! intervals for the difference between binomial proportions based on
//! paired data", Statistics in Medicine 17(22): 2635-2650: the Wilson
//! interval of each of the two proportions, joined with the correlation of
//! the table (`phi`, taken as 0 when a margin is empty):
//!
//! ```text
//! a both good, b first good only, c second good only, d both bad, n = a+b+c+d
//! p1 = (a+b)/n, p2 = (a+c)/n, [l1, u1] and [l2, u2] their Wilson intervals
//! phi   = (a d - b c) / sqrt((a+b)(c+d)(a+c)(b+d))
//! lower = (p1 - p2) - sqrt((p1-l1)^2 - 2 phi (p1-l1)(u2-p2) + (u2-p2)^2)
//! upper = (p1 - p2) + sqrt((u1-p1)^2 - 2 phi (u1-p1)(p2-l2) + (p2-l2)^2)
//! ```
//!
//! with the other group first, so the difference is the other minus the
//! reference. The test is the exact two-sided sign test on the discordant
//! pairs, McNemar's test in its exact conditional form (see Fagerland,
//! Lydersen and Laake 2013, BMC Medical Research Methodology 13: 91):
//! `p = min(1, 2 P(X <= min(b, c)))` with `X ~ Binomial(b + c, 1/2)`.
//!
//! Method `paired`, for two groups. Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `min_discordant` | 10 | the discordant pairs needed for a conclusion, at least 1 |
//! | `value_metric` | none | the id of a value metric whose per-case ratio is given |
//! | `draws` | 10000 | the number of draws of the bootstrap of the ratio, from 100 to 1000000 |
//! | `seed` | 0 | the seed of the generator, a whole number |
//!
//! Figures: `pairs`, `both good`, `both bad`, `better in the other group`,
//! `worse in the other group`, `discordant pairs`, `cases in the reference
//! group only` and `cases in the other group only` (counted, left out),
//! `reference rate` and `other rate` over the pairs, `other minus
//! reference` and `interval` (points), `sign test p value`, `min
//! discordant`. With `value_metric`: `value`, `pairs with the value` (both
//! units carry it and the reference's is above 0), `median ratio` (the
//! median over the pairs of the other's value over the reference's) and
//! `ratio interval` (the 2.5% and 97.5% quantiles of the medians of the
//! pairs drawn with replacement), `draws`, `seed`. Parts, one for each group
//! (`reference: <name>`, `other: <name>`): `units judged`, `units without a
//! case`, `units left out (several of one case)`, `cases`.
//!
//! Evidence and conclusion:
//!
//! - unavailable, "no case is recorded", when no judged unit of either group
//!   names a case: a records file without `case` reads as before;
//! - too few while the discordant pairs are fewer than `min_discordant`: the
//!   figures and no conclusion;
//! - otherwise, for groups assigned by an experiment, `better` (the interval
//!   is above 0), `worse` (below 0) or `no_difference_shown` (it holds 0);
//!   groups split after the fact get the figures, a note that they say
//!   nothing about cause, and no conclusion.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::classic::conclude;
use super::random::Generator;
use super::resample::{draws_param, heading, scalar_or, seed_param, summarise, summary_figures};
use super::special::ln_gamma;
use super::{
    AFTER_THE_FACT, Analysis, ComparedGroup, Evidence, Finding, GroupAnalysis, GroupInput, Method,
    ParamError, Params, Part, Quantity, Shape, Unit, labelled,
};
use crate::domain::estimate::{median, wilson};
use crate::domain::fact::{CaseId, Timestamp, Trial, UnitId, Verdict};
use crate::domain::metric::MetricId;

/// The name of the method.
const NAME: &str = "paired";

/// The discordant pairs needed when the parameters give no count.
const DEFAULT_MIN_DISCORDANT: u64 = 10;

/// The note that states the rule of the pairing.
pub(super) const RULE: &str = "the units are paired by the case of each unit's latest trial; of several units of one case in a group, the one whose latest trial is the latest stands and the others are left out";

/// The reason of a finding on records that name no case.
const NO_CASE: &str = "no case is recorded: give each trial the case it is an instance of (\"case\" in the records) to pair the groups";

/// The paired comparison of two groups.
pub const PAIRED: Method = Method::new(
    NAME,
    "the same cases under two conditions: the pairs, the difference of the rates with its paired Newcombe interval, and the exact sign test",
    Shape::Groups,
    build,
);

/// The analysis, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Paired {
    min_discordant: u64,
    value: Option<MetricId>,
    draws: usize,
    seed: u64,
}

fn build(params: &mut Params) -> Result<Analysis, ParamError> {
    let min_discordant = params.whole_or("min_discordant", 1, DEFAULT_MIN_DISCORDANT)?;
    let value = match params.text("value_metric")? {
        None => None,
        Some(text) => {
            Some(MetricId::new(text).map_err(|_| params.invalid("value_metric", "a metric id"))?)
        }
    };
    let draws = draws_param(params)?;
    let seed = seed_param(params)?;
    Ok(Analysis::Groups(Arc::new(Paired {
        min_discordant,
        value,
        draws,
        seed,
    })))
}

/// The difference of two paired proportions, the first minus the second,
/// with its 95% interval by method 10 of Newcombe (1998). `both` units are
/// good in both, `first_only` good in the first only, `second_only` good in
/// the second only, `neither` good in neither. `(difference, lower, upper)`;
/// `None` when there is no pair.
pub(super) fn newcombe_paired(
    both: u64,
    first_only: u64,
    second_only: u64,
    neither: u64,
) -> Option<(f64, f64, f64)> {
    let n = both + first_only + second_only + neither;
    let first = wilson(both + first_only, n)?;
    let second = wilson(both + second_only, n)?;
    let total = n as f64;
    let p1 = (both + first_only) as f64 / total;
    let p2 = (both + second_only) as f64 / total;
    let margins = [
        both + first_only,
        second_only + neither,
        both + second_only,
        first_only + neither,
    ];
    let phi = if margins.contains(&0) {
        0.0
    } else {
        let product: f64 = margins.iter().map(|margin| *margin as f64).product();
        let cross = both as f64 * neither as f64 - first_only as f64 * second_only as f64;
        cross / product.sqrt()
    };
    let (below_first, above_second) = (p1 - first.lower, second.upper - p2);
    let (above_first, below_second) = (first.upper - p1, p2 - second.lower);
    let down = (below_first.powi(2) - 2.0 * phi * below_first * above_second
        + above_second.powi(2))
    .max(0.0)
    .sqrt();
    let up = (above_first.powi(2) - 2.0 * phi * above_first * below_second + below_second.powi(2))
        .max(0.0)
        .sqrt();
    let difference = p1 - p2;
    Some((difference, difference - down, difference + up))
}

/// The exact two-sided sign test on discordant pairs: `min(1, 2 P(X <=
/// min(b, c)))` with `X ~ Binomial(b + c, 1/2)`. `None` without a discordant
/// pair.
pub(super) fn sign_test(b: u64, c: u64) -> Option<f64> {
    let n = b + c;
    if n == 0 {
        return None;
    }
    let total = n as f64;
    let ln_whole = ln_gamma(total + 1.0)?;
    let ln_half = total * std::f64::consts::LN_2;
    let mut tail = 0.0;
    for k in 0..=b.min(c) {
        let k = k as f64;
        let ln_choose = ln_whole - ln_gamma(k + 1.0)? - ln_gamma(total - k + 1.0)?;
        tail += (ln_choose - ln_half).exp();
    }
    let p = (2.0 * tail).min(1.0);
    p.is_finite().then_some(p)
}

/// The unit that stands for a case in one group.
#[derive(Debug, Clone, Copy)]
struct CaseUnit<'a> {
    unit: &'a UnitId,
    verdict: Verdict,
    at: Timestamp,
}

/// The judged units of one group by the case of their latest trial.
#[derive(Debug, Clone, Default)]
struct ByCase<'a> {
    cases: BTreeMap<&'a CaseId, CaseUnit<'a>>,
    judged: u64,
    without_case: u64,
    left_out: u64,
}

/// Reads a group by case: each judged unit by the case of its latest trial,
/// the latest unit of a case standing for it.
fn by_case<'a>(group: &ComparedGroup<'a>) -> ByCase<'a> {
    let mut read = ByCase::default();
    let rate = group.rate;
    for point in rate.points() {
        read.judged += 1;
        let latest: Option<&'a Trial> = group.latest.get(&point.unit).copied();
        let Some((case, at)) = latest.and_then(|trial| trial.case.as_ref().map(|c| (c, trial.at)))
        else {
            read.without_case += 1;
            continue;
        };
        let candidate = CaseUnit {
            unit: &point.unit,
            verdict: point.value,
            at,
        };
        match read.cases.get_mut(case) {
            None => {
                read.cases.insert(case, candidate);
            }
            Some(standing) => {
                read.left_out += 1;
                if (candidate.at, candidate.unit) > (standing.at, standing.unit) {
                    *standing = candidate;
                }
            }
        }
    }
    read
}

/// The pairs of two groups: the cases in both, by the verdicts of their two
/// units, and the cases of one group only.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Table {
    both_good: u64,
    both_bad: u64,
    /// The reference bad, the other good.
    better: u64,
    /// The reference good, the other bad.
    worse: u64,
    reference_only: u64,
    other_only: u64,
}

impl Table {
    fn pairs(self) -> u64 {
        self.both_good + self.both_bad + self.better + self.worse
    }

    fn discordant(self) -> u64 {
        self.better + self.worse
    }
}

/// The pairs of the two groups, and the units of each pair in the order of
/// the cases: `(reference unit, other unit)`.
fn pair<'a>(reference: &ByCase<'a>, other: &ByCase<'a>) -> (Table, Vec<(&'a UnitId, &'a UnitId)>) {
    let mut table = Table::default();
    let mut units = Vec::new();
    for (case, first) in &reference.cases {
        let Some(second) = other.cases.get(case) else {
            table.reference_only += 1;
            continue;
        };
        units.push((first.unit, second.unit));
        match (first.verdict, second.verdict) {
            (Verdict::Good, Verdict::Good) => table.both_good += 1,
            (Verdict::Bad, Verdict::Bad) => table.both_bad += 1,
            (Verdict::Bad, Verdict::Good) => table.better += 1,
            (Verdict::Good, Verdict::Bad) => table.worse += 1,
        }
    }
    table.other_only = other
        .cases
        .keys()
        .filter(|case| !reference.cases.contains_key(*case))
        .count() as u64;
    (table, units)
}

/// The part of one group.
fn group_part(role: &str, group: &ComparedGroup<'_>, read: &ByCase<'_>) -> Part {
    Part {
        heading: heading(role, group),
        figures: vec![
            labelled("units judged", Quantity::Count(read.judged)),
            labelled("units without a case", Quantity::Count(read.without_case)),
            labelled(
                "units left out (several of one case)",
                Quantity::Count(read.left_out),
            ),
            labelled("cases", Quantity::Count(read.cases.len() as u64)),
        ],
    }
}

/// The ratios of a value over the pairs, the other's over the reference's,
/// in the order of the cases, for the pairs whose two units carry the value
/// and whose reference value is above 0; or why there are none.
fn ratios(
    input: &GroupInput<'_>,
    metric: &MetricId,
    units: &[(&UnitId, &UnitId)],
) -> Result<Vec<f64>, String> {
    let values_of = |group: &ComparedGroup<'_>| {
        group
            .values
            .get(metric)
            .map(|series| {
                series
                    .points()
                    .iter()
                    .map(|point| (point.unit.clone(), point.value.get()))
                    .collect::<BTreeMap<UnitId, f64>>()
            })
            .ok_or_else(|| {
                format!(
                    "the value {metric} was not given for the group {}",
                    group.name
                )
            })
    };
    let reference = values_of(&input.reference)?;
    let other = values_of(&input.other)?;
    let found: Vec<f64> = units
        .iter()
        .filter_map(|(first, second)| {
            let below = *reference.get(*first)?;
            let above = *other.get(*second)?;
            (below > 0.0).then(|| above / below)
        })
        .collect();
    if found.is_empty() {
        Err(format!(
            "no pair has the value {metric} in both units with the reference's above 0"
        ))
    } else {
        Ok(found)
    }
}

/// The medians of `draws` resamples of the ratios, each drawn with
/// replacement.
fn median_draws(generator: &mut Generator, ratios: &[f64], draws: usize) -> Vec<f64> {
    (0..draws)
        .map(|_| {
            let drawn: Option<Vec<f64>> = (0..ratios.len())
                .map(|_| {
                    generator
                        .index(ratios.len())
                        .and_then(|i| ratios.get(i).copied())
                })
                .collect();
            drawn.and_then(|drawn| median(&drawn)).unwrap_or(f64::NAN)
        })
        .collect()
}

impl Paired {
    /// The figures of the value of `value_metric`, when it was named.
    fn value_figures(
        &self,
        finding: Finding,
        input: &GroupInput<'_>,
        units: &[(&UnitId, &UnitId)],
    ) -> Finding {
        let Some(metric) = &self.value else {
            return finding;
        };
        let read = ratios(input, metric, units);
        let (count, observed, summary, reason) = match &read {
            Ok(found) => {
                let mut generator = Generator::new(self.seed);
                let summary = summarise(&median_draws(&mut generator, found, self.draws));
                let reason = "no draw could be made".to_owned();
                (found.len() as u64, median(found), summary, reason)
            }
            Err(reason) => (0, None, None, reason.clone()),
        };
        let [_, interval] = summary_figures(summary, Unit::Ratio, &reason);
        finding
            .figure("value", Quantity::Text(metric.to_string()))
            .figure("pairs with the value", Quantity::Count(count))
            .figure("median ratio", scalar_or(observed, Unit::Ratio, &reason))
            .figure("ratio interval", interval)
            .figure("draws", Quantity::Count(self.draws as u64))
            .figure("seed", Quantity::Count(self.seed))
    }
}

impl GroupAnalysis for Paired {
    fn values(&self) -> Vec<MetricId> {
        self.value.iter().cloned().collect()
    }

    fn analyse(&self, input: &GroupInput<'_>) -> Finding {
        let reference = by_case(&input.reference);
        let other = by_case(&input.other);
        if reference.cases.is_empty() && other.cases.is_empty() {
            return Finding::unavailable(NAME, NO_CASE);
        }
        let (table, units) = pair(&reference, &other);
        let evidence = if table.discordant() >= self.min_discordant {
            Evidence::Enough
        } else {
            Evidence::TooFew {
                have: table.discordant(),
                need: self.min_discordant,
            }
        };
        let none = || Quantity::Missing("no case is in both groups".to_owned());
        let pairs = table.pairs();
        let rate = |good: u64| {
            if pairs == 0 {
                none()
            } else {
                Quantity::scalar(good as f64 / pairs as f64, Unit::Proportion)
            }
        };
        // The other group first: the difference is the other minus the
        // reference.
        let difference =
            newcombe_paired(table.both_good, table.better, table.worse, table.both_bad);
        let (value, interval) = match difference {
            Some((value, lower, upper)) => (
                Quantity::scalar(value * 100.0, Unit::Points),
                Quantity::interval95(lower * 100.0, upper * 100.0, Unit::Points),
            ),
            None => (none(), none()),
        };
        let mut finding = Finding::new(NAME, evidence)
            .part(group_part("reference", &input.reference, &reference))
            .part(group_part("other", &input.other, &other))
            .figure("pairs", Quantity::Count(pairs))
            .figure("both good", Quantity::Count(table.both_good))
            .figure("both bad", Quantity::Count(table.both_bad))
            .figure("better in the other group", Quantity::Count(table.better))
            .figure("worse in the other group", Quantity::Count(table.worse))
            .figure("discordant pairs", Quantity::Count(table.discordant()))
            .figure(
                "cases in the reference group only",
                Quantity::Count(table.reference_only),
            )
            .figure(
                "cases in the other group only",
                Quantity::Count(table.other_only),
            )
            .figure("reference rate", rate(table.both_good + table.worse))
            .figure("other rate", rate(table.both_good + table.better))
            .figure("other minus reference", value)
            .figure("interval", interval)
            .figure(
                "sign test p value",
                scalar_or(
                    sign_test(table.worse, table.better),
                    Unit::Probability,
                    "no discordant pair",
                ),
            )
            .figure("min discordant", Quantity::Count(self.min_discordant));
        finding = self.value_figures(finding, input, &units).note(RULE);
        if !input.assigned {
            return finding.note(AFTER_THE_FACT);
        }
        match difference {
            Some((_, lower, _)) if lower > 0.0 => conclude(
                finding,
                "better",
                "better: the other group's rate over the paired cases is above the reference's",
            ),
            Some((_, _, upper)) if upper < 0.0 => conclude(
                finding,
                "worse",
                "worse: the other group's rate over the paired cases is below the reference's",
            ),
            Some(_) => conclude(
                finding,
                "no_difference_shown",
                "no difference shown: the interval of the paired difference holds 0",
            ),
            None => finding,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::analysis::{Param, build as build_method};
    use crate::domain::fact::tests::{judgement, trial};
    use crate::domain::fact::{Amount, ConditionKey, Judgement, Measure, Records, Trial};
    use crate::domain::metric::tests::{cost_metric, rate_metric};
    use crate::domain::slice::Slice;

    fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
        (actual - expected).abs() <= tolerance
    }

    #[test]
    fn the_paired_interval_agrees_with_newcombe_s_worked_example() {
        // Newcombe (1998), Statistics in Medicine 17: 2635-2650, table II,
        // example (a): a = 36, b = 12, c = 2, d = 0 (n = 50), difference
        // 0.2; method 10 gives 0.0569 to 0.3404.
        let (difference, lower, upper) = newcombe_paired(36, 12, 2, 0).unwrap();
        assert!(close(difference, 0.2, 1e-12), "{difference}");
        assert!(close(lower, 0.0569, 5e-5), "{lower}");
        assert!(close(upper, 0.3404, 5e-5), "{upper}");
        // The other way round, the interval turns over.
        let (back, low, high) = newcombe_paired(36, 2, 12, 0).unwrap();
        assert!(
            close(back, -0.2, 1e-12) && close(low, -upper, 1e-12) && close(high, -lower, 1e-12)
        );
        assert_eq!(newcombe_paired(0, 0, 0, 0), None);
    }

    #[test]
    fn the_sign_test_agrees_with_published_and_exact_values() {
        // Fagerland, Lydersen and Laake (2013), BMC Medical Research
        // Methodology 13: 91: 1 and 7 discordant pairs, the exact
        // conditional p value 0.070; exactly 2 x 9 / 256.
        assert!(close(sign_test(1, 7).unwrap(), 18.0 / 256.0, 1e-12));
        assert!(close(sign_test(7, 1).unwrap(), 18.0 / 256.0, 1e-12));
        // Newcombe's example (a): 12 and 2, 2 x (1 + 14 + 91) / 2^14.
        assert!(close(sign_test(12, 2).unwrap(), 212.0 / 16384.0, 1e-12));
        // Even: the p value is held at 1.
        assert!(close(sign_test(5, 5).unwrap(), 1.0, 1e-12));
        assert_eq!(sign_test(0, 0), None);
    }

    const GROUP: &str = "group";

    /// One trial and one judgement a unit: `(case, verdict in a, verdict in
    /// b)`, a unit of each group that has a verdict, each trial costing 1 in
    /// a and 2 in b.
    fn of_cases(cases: &[(&str, Option<bool>, Option<bool>)]) -> (Vec<Trial>, Vec<Judgement>) {
        let key = ConditionKey::new(GROUP).unwrap();
        let mut trials = Vec::new();
        let mut judgements = Vec::new();
        for (case, a, b) in cases {
            for (group, verdict, cost) in [("a", a, 1.0), ("b", b, 2.0)] {
                let Some(good) = verdict else { continue };
                let unit = format!("{group}-{case}");
                let at = trials.len() as i64 * 10;
                let mut one = trial(&format!("t-{unit}"), &unit, "implement", at);
                one.conditions.insert(key.clone(), group.to_owned());
                one.case = Some(CaseId::new(*case).unwrap());
                one.cost = Measure::Present(Amount::new(cost).unwrap());
                trials.push(one);
                judgements.push(judgement("review", &unit, *good, at + 1));
            }
        }
        (trials, judgements)
    }

    /// Three both good, two both bad, five better in b, one worse; one case
    /// in a only, one in b only.
    fn eleven_pairs() -> Vec<(&'static str, Option<bool>, Option<bool>)> {
        let mut cases = vec![
            ("c01", Some(true), Some(true)),
            ("c02", Some(true), Some(true)),
            ("c03", Some(true), Some(true)),
            ("c04", Some(false), Some(false)),
            ("c05", Some(false), Some(false)),
        ];
        for case in ["c06", "c07", "c08", "c09", "c10"] {
            cases.push((case, Some(false), Some(true)));
        }
        cases.extend([
            ("c11", Some(true), Some(false)),
            ("c12", Some(true), None),
            ("c13", None, Some(false)),
        ]);
        cases
    }

    fn run(records: &Records, given: BTreeMap<String, Param>, assigned: bool) -> Finding {
        let Analysis::Groups(analysis) = build_method(NAME, given).unwrap() else {
            panic!("a group analysis");
        };
        let key = ConditionKey::new(GROUP).unwrap();
        let rate = rate_metric("pass");
        let cost = cost_metric();
        let id = MetricId::new("cost").unwrap();
        let (a, b) = (
            Slice::whole().with_condition(key.clone(), "a"),
            Slice::whole().with_condition(key, "b"),
        );
        let (rate_a, rate_b) = (
            rate.rate_series(records, &a).unwrap(),
            rate.rate_series(records, &b).unwrap(),
        );
        let (cost_a, cost_b) = (
            cost.value_series(records, &a).unwrap(),
            cost.value_series(records, &b).unwrap(),
        );
        analysis.analyse(&GroupInput {
            reference: ComparedGroup {
                name: "a",
                rate: &rate_a,
                values: BTreeMap::from([(&id, &cost_a)]),
                latest: rate.latest_trials(records, &a),
            },
            other: ComparedGroup {
                name: "b",
                rate: &rate_b,
                values: BTreeMap::from([(&id, &cost_b)]),
                latest: rate.latest_trials(records, &b),
            },
            assigned,
        })
    }

    fn figure<'a>(finding: &'a Finding, label: &str) -> &'a Quantity {
        let found = finding.figures().iter().find(|f| f.label == label);
        &found.unwrap_or_else(|| panic!("no {label}")).quantity
    }

    fn part_figure<'a>(finding: &'a Finding, part: usize, label: &str) -> &'a Quantity {
        let found = finding.parts()[part]
            .figures
            .iter()
            .find(|f| f.label == label);
        &found.unwrap().quantity
    }

    fn min(count: f64) -> BTreeMap<String, Param> {
        BTreeMap::from([("min_discordant".to_owned(), Param::Number(count))])
    }

    #[test]
    fn the_units_are_paired_by_case_and_a_case_of_several_units_by_its_latest() {
        let (mut trials, mut judgements) = of_cases(&eleven_pairs());
        // A second unit of c01 in b, later than the first and bad: it stands
        // for the case, and the first is left out.
        let key = ConditionKey::new(GROUP).unwrap();
        let mut later = trial("t-b-c01-again", "b-c01-again", "implement", 1000);
        later.conditions.insert(key.clone(), "b".to_owned());
        later.case = Some(CaseId::new("c01").unwrap());
        trials.push(later);
        judgements.push(judgement("review", "b-c01-again", false, 1001));
        // A unit of a without a case.
        let mut loose = trial("t-a-none", "a-none", "implement", 1002);
        loose.conditions.insert(key, "a".to_owned());
        trials.push(loose);
        judgements.push(judgement("review", "a-none", true, 1003));
        let records = Records::new(trials, judgements).unwrap();
        let finding = run(&records, min(5.0), true);
        // c01 is now worse in b: 2 both good, 2 both bad, 5 better, 2 worse.
        let count = |label: &str| figure(&finding, label).clone();
        assert_eq!(count("pairs"), Quantity::Count(11));
        assert_eq!(count("both good"), Quantity::Count(2));
        assert_eq!(count("both bad"), Quantity::Count(2));
        assert_eq!(count("better in the other group"), Quantity::Count(5));
        assert_eq!(count("worse in the other group"), Quantity::Count(2));
        assert_eq!(count("discordant pairs"), Quantity::Count(7));
        assert_eq!(
            count("cases in the reference group only"),
            Quantity::Count(1)
        );
        assert_eq!(count("cases in the other group only"), Quantity::Count(1));
        assert_eq!(
            part_figure(&finding, 0, "units without a case"),
            &Quantity::Count(1)
        );
        assert_eq!(
            part_figure(&finding, 1, "units left out (several of one case)"),
            &Quantity::Count(1)
        );
        assert!(finding.notes().iter().any(|note| note == RULE));
    }

    #[test]
    fn the_difference_and_the_conclusion_rest_on_the_pairs() {
        let (trials, judgements) = of_cases(&eleven_pairs());
        let records = Records::new(trials, judgements).unwrap();
        let finding = run(&records, min(5.0), true);
        // 3 both good, 5 better, 1 worse, 2 both bad: the reference 4/11,
        // the other 8/11, the difference 4/11; by the formula of the module
        // (method 10) the interval is -3.54 to +63.34 points, holding 0.
        let Quantity::Scalar { value, .. } = figure(&finding, "other minus reference") else {
            panic!("a number");
        };
        assert!(close(*value, 400.0 / 11.0, 1e-9), "{value}");
        let Quantity::Interval { lower, upper, .. } = figure(&finding, "interval") else {
            panic!("an interval");
        };
        assert!(
            close(*lower, -3.5434, 1e-3) && close(*upper, 63.3422, 1e-3),
            "{lower} {upper}"
        );
        assert_eq!(
            figure(&finding, "reference rate"),
            &Quantity::scalar(4.0 / 11.0, Unit::Proportion)
        );
        // 1 and 5 discordant: 2 x (1 + 6) / 64.
        let Quantity::Scalar { value: p, unit } = figure(&finding, "sign test p value") else {
            panic!("a number");
        };
        assert!(
            close(*p, 14.0 / 64.0, 1e-12) && *unit == Unit::Probability,
            "{p}"
        );
        assert_eq!(finding.conclusion().unwrap().code, "no_difference_shown");
        // By default ten discordant pairs are needed: six are too few.
        let few = run(&records, BTreeMap::new(), true);
        assert_eq!(few.evidence(), &Evidence::TooFew { have: 6, need: 10 });
        assert!(few.conclusion().is_none());
        // Split after the fact: the figures, a note, no conclusion.
        let after = run(&records, min(5.0), false);
        assert!(after.conclusion().is_none());
        assert!(after.notes().iter().any(|note| note == AFTER_THE_FACT));
    }

    #[test]
    fn ten_cases_better_and_none_worse_conclude_better() {
        let mut cases = vec![
            ("c01", Some(true), Some(true)),
            ("c02", Some(true), Some(true)),
            ("c03", Some(true), Some(true)),
            ("c04", Some(false), Some(false)),
            ("c05", Some(false), Some(false)),
        ];
        for case in ["d1", "d2", "d3", "d4", "d5", "d6", "d7", "d8", "d9", "d10"] {
            cases.push((case, Some(false), Some(true)));
        }
        let (trials, judgements) = of_cases(&cases);
        let records = Records::new(trials, judgements).unwrap();
        // (3, 10, 0, 2): the interval is +35.13 to +81.20 points.
        let finding = run(&records, BTreeMap::new(), true);
        assert_eq!(finding.evidence(), &Evidence::Enough);
        assert_eq!(finding.conclusion().unwrap().code, "better");
    }

    #[test]
    fn the_ratio_of_a_value_is_read_over_the_pairs() {
        let (trials, judgements) = of_cases(&eleven_pairs());
        let records = Records::new(trials, judgements).unwrap();
        let given = BTreeMap::from([
            ("value_metric".to_owned(), Param::Text("cost".to_owned())),
            ("draws".to_owned(), Param::Number(200.0)),
        ]);
        let finding = run(&records, given, true);
        // Every pair costs 1 in a and 2 in b.
        assert_eq!(
            figure(&finding, "pairs with the value"),
            &Quantity::Count(11)
        );
        assert_eq!(
            figure(&finding, "median ratio"),
            &Quantity::scalar(2.0, Unit::Ratio)
        );
        assert_eq!(
            figure(&finding, "ratio interval"),
            &Quantity::interval95(2.0, 2.0, Unit::Ratio)
        );
        let Analysis::Groups(analysis) = build_method(
            NAME,
            BTreeMap::from([("value_metric".to_owned(), Param::Text("cost".to_owned()))]),
        )
        .unwrap() else {
            panic!("a group analysis");
        };
        assert_eq!(analysis.values(), [MetricId::new("cost").unwrap()]);
    }

    #[test]
    fn records_without_a_case_say_that_no_case_is_recorded() {
        let (mut trials, judgements) = of_cases(&eleven_pairs());
        for one in &mut trials {
            one.case = None;
        }
        let records = Records::new(trials, judgements).unwrap();
        let finding = run(&records, BTreeMap::new(), true);
        assert_eq!(
            finding.evidence(),
            &Evidence::Unavailable(NO_CASE.to_owned())
        );
        assert!(matches!(
            build_method(NAME, min(0.0)),
            Err(ParamError::Invalid { ref key, .. }) if key == "min_discordant"
        ));
    }
}
