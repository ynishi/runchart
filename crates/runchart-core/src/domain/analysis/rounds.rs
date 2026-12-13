//! The distribution of a count per unit: how many rounds a unit took to its
//! first good verdict (`rounds`), and how many units have each whole value
//! of a value metric (`distribution`), such as the trials of a unit
//! (`of = "@trials"`).
//!
//! A rate shows one verdict a unit and a value its median: a process that
//! converges late cannot be told from one that does not converge. These two
//! methods show the whole distribution.
//!
//! ```text
//! rounds:        each unit of the metric
//!                  ├─ judged, first good at round k <= max ──► round k
//!                  ├─ judged, first good at a round above max ──► later
//!                  ├─ judged, never good (n rounds so far) ──► never passed
//!                  └─ not judged ──► no judgement (in no round)
//! distribution:  each unit counted ──► its whole value v
//!                  ├─ v <= max ──► value v
//!                  └─ v > max  ──► above max
//! ```
//!
//! The round of a unit is the place of its first good judgement among the
//! judgements of the lens on it and on its trials, ordered by their time,
//! then by their order in the input ([`Rounds`], computed with the standing
//! judgement in [`metric`](crate::domain::metric)). The rule of the metric
//! (`last`, `first`) does not enter.
//!
//! Method `rounds`, for a rate metric. Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `max` | 5 | the last round with a row of its own, from 1 to 1000; later rounds are folded into `later` |
//! | `by` | 1 | the round k of `share passed by round`, from 1 to 1000 |
//!
//! Figures: `units` (of the metric), `units judged`, `median round` (over
//! the units judged, a unit never passed counted above every round; missing
//! when that falls on such a unit), `by round` (k), `passed by round`
//! (passed at round k or before, of the units judged), `share passed by
//! round` and `interval` (Wilson, 95%). Parts: `round 1` to `round <max>`
//! with `units`, `share` (of the units judged) and `cumulative share`;
//! `later than round <max>` and `never passed` with `units` and `share`, the
//! latter with `median rounds so far` and `most rounds so far`; `no
//! judgement` with `units`. The units of the parts add up to the units of
//! the metric.
//!
//! Method `distribution`, for a value metric. Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `max` | 10 | the largest whole value with a row of its own, from 0 to 1000; larger values are folded into `above <max>` |
//!
//! Figures: `units` (counted), `not whole` (units whose value has a
//! fraction, counted at its whole part, with a note), `median`, `max`.
//! Parts: `value <v>` for each whole value from the smallest found up to
//! `max`, with `units`, `share` and `cumulative share` (of the units
//! counted); `above <max>` with `units` and `share`. The units of the parts
//! add up to the units counted.
//!
//! Neither method concludes: they describe. With no unit judged (no unit
//! counted) the evidence is unavailable, and the parts still add up.

use std::sync::Arc;

use super::{
    Analysis, Evidence, Finding, Labelled, Method, ParamError, Params, Part, Quantity,
    RateAnalysis, RateInput, Shape, Unit, ValueAnalysis, ValueInput, labelled,
};
use crate::domain::estimate::{median, wilson};
use crate::domain::metric::Rounds;

/// The rounds to the first good verdict.
pub const ROUNDS: Method = Method::new(
    "rounds",
    "the rounds of judgement each unit took to its first good verdict: by round, later, never",
    Shape::Rate,
    build_rounds,
);

/// The count of the units at each whole value of a value.
pub const DISTRIBUTION: Method = Method::new(
    "distribution",
    "the count of the units at each whole value of a value, folded above a declared value",
    Shape::Value,
    build_distribution,
);

/// The last round with a row of its own when the parameters give none.
const DEFAULT_MAX_ROUND: u64 = 5;

/// The largest whole value with a row of its own when the parameters give
/// none.
const DEFAULT_MAX_VALUE: u64 = 10;

/// The largest `max` of both methods and `by` of `rounds`: above it the
/// parameter is refused.
const MOST: u64 = 1000;

/// The note of a value with a fraction.
const NOT_WHOLE: &str = "a value that is not whole is counted at its whole part";

/// A share of two counts, or missing with the reason when the whole is 0.
fn share(part: u64, whole: u64) -> Quantity {
    if whole == 0 {
        Quantity::Missing("nothing counted".to_owned())
    } else {
        Quantity::scalar(part as f64 / whole as f64, Unit::Proportion)
    }
}

/// The figures of a row: `units`, `share` and, when given, `cumulative
/// share`.
fn row(units: u64, whole: u64, cumulative: Option<u64>) -> Vec<Labelled> {
    let mut figures = vec![
        labelled("units", Quantity::Count(units)),
        labelled("share", share(units, whole)),
    ];
    if let Some(cumulative) = cumulative {
        figures.push(labelled("cumulative share", share(cumulative, whole)));
    }
    figures
}

// ------------------------------------------------------------------ rounds

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RoundsOf {
    max: u64,
    by: u64,
}

fn build_rounds(params: &mut Params) -> Result<Analysis, ParamError> {
    let max = capped(params, "max", 1, DEFAULT_MAX_ROUND)?;
    let by = capped(params, "by", 1, 1)?;
    Ok(Analysis::Rate(Arc::new(RoundsOf { max, by })))
}

/// Takes a whole number from `least` to [`MOST`], or the default: a row of
/// its own for each value up to it is made, so it is bounded as the draws
/// of a resampling method are.
fn capped(params: &mut Params, key: &str, least: u64, default: u64) -> Result<u64, ParamError> {
    let value = params.whole_or(key, least, default)?;
    if value > MOST {
        let expected = format!("a whole number from {least} to {MOST}");
        return Err(params.invalid(key, expected));
    }
    Ok(value)
}

/// The median of rounds with the units never passed counted above every
/// round: `passed` sorted, `never` of them after. `None` when the median
/// falls on a unit never passed, or there is no unit.
fn median_round(passed: &[u64], never: usize) -> Option<f64> {
    let n = passed.len() + never;
    let at = |index: usize| passed.get(index).map(|round| *round as f64);
    match n {
        0 => None,
        n if !n.is_multiple_of(2) => at(n / 2),
        n => Some((at(n / 2 - 1)? + at(n / 2)?) / 2.0),
    }
}

impl RateAnalysis for RoundsOf {
    fn analyse(&self, input: &RateInput<'_>) -> Finding {
        let selected = input.series.counts().selected;
        let mut passed: Vec<u64> = Vec::new();
        let mut so_far: Vec<u64> = Vec::new();
        for rounds in input.rounds.values() {
            match rounds {
                Rounds::PassedAt(round) => passed.push(*round),
                Rounds::NotYet(count) => so_far.push(*count),
            }
        }
        passed.sort_unstable();
        so_far.sort_unstable();
        let judged = (passed.len() + so_far.len()) as u64;
        let no_judgement = selected.saturating_sub(judged);
        let evidence = if judged == 0 {
            Evidence::Unavailable("no unit was judged yet".to_owned())
        } else {
            Evidence::Enough
        };
        let at_round = |round: u64| passed.iter().filter(|r| **r == round).count() as u64;
        let by_round = passed.iter().filter(|r| **r <= self.by).count() as u64;
        let mut finding = Finding::new(ROUNDS.name, evidence)
            .figure("units", Quantity::Count(selected))
            .figure("units judged", Quantity::Count(judged))
            .figure(
                "median round",
                median_round(&passed, so_far.len()).map_or_else(
                    || {
                        Quantity::Missing(
                            "the median falls on a unit that has not passed".to_owned(),
                        )
                    },
                    |value| Quantity::scalar(value, Unit::Number),
                ),
            )
            .figure("by round", Quantity::Count(self.by))
            .figure(
                "passed by round",
                Quantity::Fraction {
                    part: by_round,
                    whole: judged,
                },
            )
            .figure("share passed by round", share(by_round, judged))
            .figure(
                "interval",
                wilson(by_round, judged).map_or_else(
                    || Quantity::Missing("nothing counted".to_owned()),
                    |interval| {
                        Quantity::interval95(interval.lower, interval.upper, Unit::Proportion)
                    },
                ),
            );
        let mut cumulative = 0;
        for round in 1..=self.max {
            let units = at_round(round);
            cumulative += units;
            finding = finding.part(Part {
                heading: format!("round {round}"),
                figures: row(units, judged, Some(cumulative)),
            });
        }
        let later = passed.iter().filter(|r| **r > self.max).count() as u64;
        let never = so_far.len() as u64;
        let mut never_figures = row(never, judged, None);
        let so_far_values: Vec<f64> = so_far.iter().map(|count| *count as f64).collect();
        never_figures.push(labelled(
            "median rounds so far",
            median(&so_far_values).map_or_else(
                || Quantity::Missing("no unit is without a good verdict".to_owned()),
                |value| Quantity::scalar(value, Unit::Number),
            ),
        ));
        never_figures.push(labelled(
            "most rounds so far",
            so_far.last().map_or_else(
                || Quantity::Missing("no unit is without a good verdict".to_owned()),
                |most| Quantity::Count(*most),
            ),
        ));
        finding
            .part(Part {
                heading: format!("later than round {}", self.max),
                figures: row(later, judged, None),
            })
            .part(Part {
                heading: "never passed".to_owned(),
                figures: never_figures,
            })
            .part(Part {
                heading: "no judgement".to_owned(),
                figures: vec![labelled("units", Quantity::Count(no_judgement))],
            })
    }
}

// ------------------------------------------------------------ distribution

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Distribution {
    max: u64,
}

fn build_distribution(params: &mut Params) -> Result<Analysis, ParamError> {
    let max = capped(params, "max", 0, DEFAULT_MAX_VALUE)?;
    Ok(Analysis::Value(Arc::new(Distribution { max })))
}

impl ValueAnalysis for Distribution {
    fn analyse(&self, input: &ValueInput<'_>) -> Finding {
        let values: Vec<f64> = input
            .series
            .points()
            .iter()
            .map(|point| point.value.get())
            .collect();
        let counted = values.len() as u64;
        let not_whole = values.iter().filter(|value| value.fract() != 0.0).count() as u64;
        // A value is an amount: finite and at or above 0, so its whole part
        // is a count (a cast of a float saturates).
        let wholes: Vec<u64> = values.iter().map(|value| value.floor() as u64).collect();
        let evidence = if counted == 0 {
            Evidence::Unavailable("none yet".to_owned())
        } else {
            Evidence::Enough
        };
        let mut finding = Finding::new(DISTRIBUTION.name, evidence)
            .figure("units", Quantity::Count(counted))
            .figure("not whole", Quantity::Count(not_whole))
            .figure(
                "median",
                median(&values).map_or_else(
                    || Quantity::Missing("nothing counted".to_owned()),
                    |value| Quantity::scalar(value, Unit::Number),
                ),
            )
            .figure("max", Quantity::Count(self.max));
        let lowest = wholes.iter().copied().min().unwrap_or(0);
        let mut cumulative = 0;
        if lowest <= self.max {
            for value in lowest..=self.max {
                let units = wholes.iter().filter(|whole| **whole == value).count() as u64;
                cumulative += units;
                finding = finding.part(Part {
                    heading: format!("value {value}"),
                    figures: row(units, counted, Some(cumulative)),
                });
            }
        }
        let above = wholes.iter().filter(|whole| **whole > self.max).count() as u64;
        finding = finding.part(Part {
            heading: format!("above {}", self.max),
            figures: row(above, counted, None),
        });
        if not_whole > 0 {
            finding = finding.note(NOT_WHOLE);
        }
        finding
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::domain::analysis::{Param, build};
    use crate::domain::estimate::Baseline;
    use crate::domain::fact::Records;
    use crate::domain::fact::tests::{judgement, trial};
    use crate::domain::metric::tests::{cost_series, rate_metric};
    use crate::domain::slice::Slice;

    fn part<'a>(finding: &'a Finding, heading: &str) -> &'a Part {
        let found = finding.parts().iter().find(|part| part.heading == heading);
        found.unwrap_or_else(|| panic!("no part {heading}"))
    }

    fn units_of(part: &Part) -> u64 {
        match &part.figures[0].quantity {
            Quantity::Count(units) => *units,
            other => panic!("{other:?}"),
        }
    }

    fn figure<'a>(finding: &'a Finding, label: &str) -> &'a Quantity {
        let found = finding.figures().iter().find(|f| f.label == label);
        &found.unwrap_or_else(|| panic!("no {label}")).quantity
    }

    /// Seven units: u1 and u7 good at once, u2 at round 2, u3 at round 3,
    /// u4 at round 7, u5 bad twice and never good, u6 not judged.
    fn records() -> Records {
        let mut trials = Vec::new();
        let mut judgements = Vec::new();
        let verdicts: [&[bool]; 7] = [
            &[true],
            &[false, true],
            &[false, false, true],
            &[false, false, false, false, false, false, true],
            &[false, false],
            &[],
            &[true],
        ];
        for (index, list) in verdicts.iter().enumerate() {
            let unit = format!("u{}", index + 1);
            let at = index as i64 * 100;
            trials.push(trial(&format!("t{}", index + 1), &unit, "implement", at));
            for (round, good) in list.iter().enumerate() {
                judgements.push(judgement("review", &unit, *good, at + 1 + round as i64));
            }
        }
        Records::new(trials, judgements).unwrap()
    }

    fn rounds(given: BTreeMap<String, Param>) -> Finding {
        let Analysis::Rate(analysis) = build("rounds", given).unwrap() else {
            panic!("a rate analysis");
        };
        let records = records();
        let metric = rate_metric("pass");
        let series = metric.rate_series(&records, &Slice::whole()).unwrap();
        let rounds = metric.rate_rounds(&records, &Slice::whole()).unwrap();
        analysis.analyse(&RateInput {
            series: &series,
            baseline: Baseline::default(),
            rounds: &rounds,
        })
    }

    #[test]
    fn the_rows_of_the_rounds_add_up_to_the_units_of_the_metric() {
        let finding = rounds(BTreeMap::from([("by".to_owned(), Param::Number(2.0))]));
        assert_eq!(finding.evidence(), &Evidence::Enough);
        assert_eq!(figure(&finding, "units"), &Quantity::Count(7));
        assert_eq!(figure(&finding, "units judged"), &Quantity::Count(6));
        let rows: Vec<(String, u64)> = finding
            .parts()
            .iter()
            .map(|part| (part.heading.clone(), units_of(part)))
            .collect();
        let expected = [
            ("round 1", 2),
            ("round 2", 1),
            ("round 3", 1),
            ("round 4", 0),
            ("round 5", 0),
            ("later than round 5", 1),
            ("never passed", 1),
            ("no judgement", 1),
        ];
        assert_eq!(
            rows,
            expected
                .iter()
                .map(|(heading, units)| ((*heading).to_owned(), *units))
                .collect::<Vec<_>>()
        );
        assert_eq!(rows.iter().map(|(_, units)| units).sum::<u64>(), 7);
        // 1, 1, 2, 3, 7 and one never: the median of the six is (2 + 3) / 2.
        assert_eq!(
            figure(&finding, "median round"),
            &Quantity::scalar(2.5, Unit::Number)
        );
        // Passed by round 2: u1, u7 and u2, 3 of the 6 judged.
        assert_eq!(
            figure(&finding, "passed by round"),
            &Quantity::Fraction { part: 3, whole: 6 }
        );
        assert_eq!(
            figure(&finding, "share passed by round"),
            &Quantity::scalar(0.5, Unit::Proportion)
        );
        let never = part(&finding, "never passed");
        assert_eq!(
            never.figures[2].quantity,
            Quantity::scalar(2.0, Unit::Number)
        );
        assert_eq!(never.figures[3].quantity, Quantity::Count(2));
        // Round 3 brings the cumulative share to 4 of 6.
        assert_eq!(
            part(&finding, "round 3").figures[2].quantity,
            Quantity::scalar(4.0 / 6.0, Unit::Proportion)
        );
        assert!(finding.conclusion().is_none());
    }

    #[test]
    fn a_median_on_a_unit_never_passed_is_missing() {
        assert_eq!(median_round(&[1], 2), None);
        assert_eq!(median_round(&[1, 2], 1), Some(2.0));
        assert_eq!(median_round(&[], 0), None);
        let wider = rounds(BTreeMap::from([("max".to_owned(), Param::Number(8.0))]));
        assert_eq!(units_of(part(&wider, "round 7")), 1);
        assert_eq!(units_of(part(&wider, "later than round 8")), 0);
        assert!(
            build(
                "rounds",
                BTreeMap::from([("max".to_owned(), Param::Number(0.0))])
            )
            .is_err()
        );
    }

    #[test]
    fn a_row_count_above_1000_is_refused() {
        let given = |method: &str, key: &str, value: f64| {
            let params = BTreeMap::from([(key.to_owned(), Param::Number(value))]);
            build(method, params)
        };
        for (method, key) in [("rounds", "max"), ("rounds", "by"), ("distribution", "max")] {
            assert!(given(method, key, 1000.0).is_ok(), "{method} {key}");
            let refused = given(method, key, 1001.0).unwrap_err();
            assert!(
                refused.to_string().contains("to 1000"),
                "{method} {key}: {refused}"
            );
        }
    }

    fn distribution(values: &[f64], max: f64) -> Finding {
        let given = BTreeMap::from([("max".to_owned(), Param::Number(max))]);
        let Analysis::Value(analysis) = build("distribution", given).unwrap() else {
            panic!("a value analysis");
        };
        let series = cost_series(values);
        analysis.analyse(&ValueInput {
            series: &series,
            conditions: &BTreeMap::new(),
        })
    }

    #[test]
    fn the_distribution_counts_each_whole_value_and_folds_above_max() {
        let finding = distribution(&[1.0, 1.0, 2.0, 3.0, 3.0, 3.0, 12.0], 5.0);
        let rows: Vec<(String, u64)> = finding
            .parts()
            .iter()
            .map(|part| (part.heading.clone(), units_of(part)))
            .collect();
        let expected = [
            ("value 1", 2),
            ("value 2", 1),
            ("value 3", 3),
            ("value 4", 0),
            ("value 5", 0),
            ("above 5", 1),
        ];
        assert_eq!(
            rows,
            expected
                .iter()
                .map(|(heading, units)| ((*heading).to_owned(), *units))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            part(&finding, "value 3").figures[2].quantity,
            Quantity::scalar(6.0 / 7.0, Unit::Proportion)
        );
        assert_eq!(figure(&finding, "not whole"), &Quantity::Count(0));
        assert!(finding.notes().is_empty());
        // A fraction is counted at its whole part, and said so.
        let halves = distribution(&[1.5, 2.0], 10.0);
        assert_eq!(units_of(part(&halves, "value 1")), 1);
        assert_eq!(figure(&halves, "not whole"), &Quantity::Count(1));
        assert_eq!(halves.notes(), [NOT_WHOLE.to_owned()]);
        // Every value above max: only the folded row.
        let above = distribution(&[20.0], 3.0);
        assert_eq!(above.parts().len(), 1);
        assert!(matches!(
            distribution(&[], 3.0).evidence(),
            Evidence::Unavailable(_)
        ));
    }
}
