//! The agreement of two lenses on the same units.
//!
//! A rate rests on the verdicts of one lens. Whether that lens can be
//! trusted is read by setting it beside another over the units both judged:
//!
//! ```text
//! units of the slice ──► the standing verdict of each lens (the last stands)
//!                              │
//!   judged by both ──► table:             second good   second bad
//!                      first good         a             b
//!                      first bad          c             d
//!   judged by one only ──► counted, left out
//!                              │
//!   observed agreement (a + d) / n, with its Wilson interval
//!   Cohen's kappa with its large-sample interval
//!   positive agreement 2a / (2a + b + c), negative agreement 2d / (2d + b + c)
//!   the rate of each lens over the n units, side by side
//! ```
//!
//! The verdict of a lens for a unit is its last judgement of the unit and of
//! its trials: the last judgement of each lens stands, the same rule
//! `--judged` and `--reason` select by. A rate metric of the lens defined
//! with `standing = "first"` reads another verdict, and `agree` does not
//! follow it. Which units both lenses judged, and which only one, is decided
//! once, by [`judged_by_both`](crate::domain::metric::judged_by_both): the
//! table here and the counts of the report of `agree` both come from it.
//!
//! Kappa is Cohen's (1960, "A coefficient of agreement for nominal scales",
//! Educational and Psychological Measurement 20(1): 37-46). Its interval
//! rests on the large-sample standard error of Fleiss, Cohen and Everitt
//! (1969, "Large sample standard errors of kappa and weighted kappa",
//! Psychological Bulletin 72(5): 323-327), written here for the two by two
//! table with the cell proportions `p_ij` (`i` the verdict of the first
//! lens, `j` of the second, 1 good and 2 bad) and the margins `p_i.`,
//! `p_.j`:
//!
//! ```text
//! p_o = p_11 + p_22
//! p_e = p_1. p_.1 + p_2. p_.2
//! kappa = (p_o - p_e) / (1 - p_e)
//! var   = [ sum_i p_ii (1 - (p_i. + p_.i)(1 - kappa))^2
//!         + (1 - kappa)^2 sum_{i != j} p_ij (p_.i + p_j.)^2
//!         - (kappa - p_e (1 - kappa))^2 ] / (n (1 - p_e)^2)
//! interval = kappa -/+ 1.96 sqrt(var)
//! ```
//!
//! It replaces Cohen's own 1960 formula, `sqrt(p_o (1 - p_o) / (n (1 -
//! p_e)^2))`, the approximation the 1969 article corrected. When the
//! variance is not positive (as when the two lenses agree on every unit) the
//! interval is missing with the reason, and kappa is still given.
//!
//! The agreement on the good and on the bad verdicts are given apart, so a
//! lens that says bad almost always is seen: its kappa is low and its
//! negative agreement high.
//!
//! Method `agreement`, for two lenses (the command `agree`). Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `min_units` | 20 | the units judged by both that kappa needs, at least 1 |
//!
//! Figures: `units judged by both`, `judged by the first only`, `judged by
//! the second only`, `both good`, `first good second bad`, `first bad second
//! good`, `both bad`, `observed agreement` and `agreement interval`,
//! `kappa` and `kappa interval`, `positive agreement`, `negative
//! agreement`, `min units`. Parts, one for each lens (`first: <lens>`,
//! `second: <lens>`): `good`, `rate`, `interval` over the units judged by
//! both.
//!
//! Evidence: too few while fewer units than `min_units` were judged by both;
//! then the table, the rates and the observed agreement are given and kappa
//! is missing with the reason. A table with an empty row or column (a lens
//! that gave only one verdict on these units) gives the figures that exist,
//! and kappa is missing with the reason: agreement beyond chance cannot be
//! told for a lens that does not vary. The method concludes nothing: it
//! measures.

use std::sync::Arc;

use super::classic::rate_figures;
use super::{
    Analysis, Evidence, Finding, LensAnalysis, LensInput, Method, ParamError, Params, Part,
    Quantity, Shape, Unit,
};
use crate::domain::estimate::{RateEstimate, wilson};
use crate::domain::fact::{Lens, Verdict};
use crate::domain::metric::JudgedByBoth;

/// The name of the method.
const NAME: &str = "agreement";

/// The units judged by both that kappa needs when the parameters give none.
const DEFAULT_MIN_UNITS: u64 = 20;

/// The 97.5% point of the standard normal distribution: a 95% interval.
const Z_95: f64 = 1.959_963_984_540_054;

/// The agreement of two lenses.
pub const AGREEMENT: Method = Method::new(
    NAME,
    "two lenses over the units both judged: the table, the observed agreement, Cohen's kappa, and the agreement on good and on bad apart",
    Shape::Lenses,
    build,
);

/// The analysis, with its parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Agreement {
    min_units: u64,
}

fn build(params: &mut Params) -> Result<Analysis, ParamError> {
    let min_units = params.whole_or("min_units", 1, DEFAULT_MIN_UNITS)?;
    Ok(Analysis::Lenses(Arc::new(Agreement { min_units })))
}

/// The verdicts of two lenses over the units both judged, and the units only
/// one of them judged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Table {
    both_good: u64,
    first_good_second_bad: u64,
    first_bad_second_good: u64,
    both_bad: u64,
    first_only: u64,
    second_only: u64,
}

impl Table {
    fn of(judged: &JudgedByBoth) -> Self {
        let mut table = Self {
            first_only: judged.first_only,
            second_only: judged.second_only,
            ..Self::default()
        };
        for verdicts in judged.both.values() {
            match verdicts {
                (Verdict::Good, Verdict::Good) => table.both_good += 1,
                (Verdict::Good, Verdict::Bad) => table.first_good_second_bad += 1,
                (Verdict::Bad, Verdict::Good) => table.first_bad_second_good += 1,
                (Verdict::Bad, Verdict::Bad) => table.both_bad += 1,
            }
        }
        table
    }

    fn both(self) -> u64 {
        self.both_good + self.first_good_second_bad + self.first_bad_second_good + self.both_bad
    }
}

/// Cohen's kappa with its large-sample 95% interval.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Kappa {
    /// Kappa.
    pub(super) value: f64,
    /// The standard error of Fleiss, Cohen and Everitt (1969), or why there
    /// is none: the variance is not positive.
    pub(super) se: Result<f64, String>,
}

impl Kappa {
    /// The 95% interval, `kappa -/+ 1.96 se`, or why there is none.
    fn interval(&self) -> Result<(f64, f64), String> {
        match &self.se {
            Ok(se) => Ok((self.value - Z_95 * se, self.value + Z_95 * se)),
            Err(why) => Err(why.clone()),
        }
    }
}

/// Cohen's kappa of a two by two table (`a` both good, `b` first good and
/// second bad, `c` first bad and second good, `d` both bad), with the
/// standard error of the module doc; why there is no kappa when a row or a
/// column is empty, or there is no unit. Every figure given is finite.
pub(super) fn kappa(a: u64, b: u64, c: u64, d: u64) -> Result<Kappa, String> {
    let n = a + b + c + d;
    let empty = [
        (a + b, "the first lens gave no good verdict"),
        (c + d, "the first lens gave no bad verdict"),
        (a + c, "the second lens gave no good verdict"),
        (b + d, "the second lens gave no bad verdict"),
    ];
    if n == 0 {
        return Err("no unit was judged by both lenses".to_owned());
    }
    if let Some((_, why)) = empty.iter().find(|(count, _)| *count == 0) {
        return Err(format!(
            "{why} on the units both judged: agreement beyond chance cannot be told for a lens whose verdict does not vary"
        ));
    }
    let total = n as f64;
    let [p11, p12, p21, p22] = [a, b, c, d].map(|count| count as f64 / total);
    // The margins: the rows are the first lens, the columns the second.
    let (row_good, row_bad) = (p11 + p12, p21 + p22);
    let (column_good, column_bad) = (p11 + p21, p12 + p22);
    let observed = p11 + p22;
    let chance = row_good * column_good + row_bad * column_bad;
    let beyond = 1.0 - chance;
    if beyond <= 0.0 {
        return Err("the agreement expected by chance is 1".to_owned());
    }
    let value = (observed - chance) / beyond;
    if !value.is_finite() {
        return Err("kappa is not a finite number for this table".to_owned());
    }
    // Fleiss, Cohen and Everitt (1969), the formula of the module doc.
    let rest = 1.0 - value;
    let good = p11 * (1.0 - (row_good + column_good) * rest).powi(2);
    let bad = p22 * (1.0 - (row_bad + column_bad) * rest).powi(2);
    let first_good_second_bad = p12 * (column_good + row_bad).powi(2);
    let first_bad_second_good = p21 * (column_bad + row_good).powi(2);
    let off_diagonal = rest.powi(2) * (first_good_second_bad + first_bad_second_good);
    let correction = (value - chance * rest).powi(2);
    let sum = good + bad + off_diagonal - correction;
    // With no disagreement kappa is 1 and the variance is exactly 0; the
    // sum is taken as 0 rather than as what rounding leaves of it.
    let variance = if b + c == 0 {
        0.0
    } else {
        sum / (total * beyond * beyond)
    };
    let se = if variance > 0.0 && variance.is_finite() {
        Ok(variance.sqrt())
    } else {
        Err(NO_VARIANCE.to_owned())
    };
    Ok(Kappa { value, se })
}

/// Why kappa has no interval when its variance is not positive.
const NO_VARIANCE: &str = "the large-sample variance of kappa is not positive (as when the lenses agree on every unit), so there is no interval";

/// A share of two counts, or missing with the reason when the whole is 0.
fn share(part: u64, whole: u64, reason: &str) -> Quantity {
    if whole == 0 {
        Quantity::Missing(reason.to_owned())
    } else {
        Quantity::scalar(part as f64 / whole as f64, Unit::Proportion)
    }
}

impl LensAnalysis for Agreement {
    fn analyse(&self, input: &LensInput<'_>) -> Finding {
        let table = Table::of(input.judged);
        let n = table.both();
        let evidence = if n >= self.min_units {
            Evidence::Enough
        } else {
            Evidence::TooFew {
                have: n,
                need: self.min_units,
            }
        };
        let none = "no unit was judged by both lenses";
        let agreed = table.both_good + table.both_bad;
        let agreement_interval = wilson(agreed, n).map_or_else(
            || Quantity::Missing(none.to_owned()),
            |interval| Quantity::interval95(interval.lower, interval.upper, Unit::Proportion),
        );
        let (kappa_value, kappa_interval) = if n < self.min_units {
            let why = format!(
                "{n} units were judged by both, fewer than the {} kappa needs (min_units)",
                self.min_units
            );
            (Quantity::Missing(why.clone()), Quantity::Missing(why))
        } else {
            match kappa(
                table.both_good,
                table.first_good_second_bad,
                table.first_bad_second_good,
                table.both_bad,
            ) {
                Ok(kappa) => {
                    let interval = match kappa.interval() {
                        Ok((lower, upper)) => Quantity::interval95(lower, upper, Unit::Number),
                        Err(why) => Quantity::Missing(why),
                    };
                    (Quantity::scalar(kappa.value, Unit::Number), interval)
                }
                Err(why) => (Quantity::Missing(why.clone()), Quantity::Missing(why)),
            }
        };
        let disagreed = table.first_good_second_bad + table.first_bad_second_good;
        let positive = share(
            2 * table.both_good,
            2 * table.both_good + disagreed,
            "neither lens judged a unit both judged good",
        );
        let negative = share(
            2 * table.both_bad,
            2 * table.both_bad + disagreed,
            "neither lens judged a unit both judged bad",
        );
        let lens_part = |role: &str, lens: &Lens, good: u64| Part {
            heading: format!("{role}: {lens}"),
            figures: rate_figures(&RateEstimate::new(good, n)),
        };
        Finding::new(NAME, evidence)
            .figure("units judged by both", Quantity::Count(n))
            .figure(
                "judged by the first only",
                Quantity::Count(table.first_only),
            )
            .figure(
                "judged by the second only",
                Quantity::Count(table.second_only),
            )
            .figure("both good", Quantity::Count(table.both_good))
            .figure(
                "first good second bad",
                Quantity::Count(table.first_good_second_bad),
            )
            .figure(
                "first bad second good",
                Quantity::Count(table.first_bad_second_good),
            )
            .figure("both bad", Quantity::Count(table.both_bad))
            .figure("observed agreement", share(agreed, n, none))
            .figure("agreement interval", agreement_interval)
            .figure("kappa", kappa_value)
            .figure("kappa interval", kappa_interval)
            .figure("positive agreement", positive)
            .figure("negative agreement", negative)
            .figure("min units", Quantity::Count(self.min_units))
            .part(lens_part(
                "first",
                input.first,
                table.both_good + table.first_good_second_bad,
            ))
            .part(lens_part(
                "second",
                input.second,
                table.both_good + table.first_bad_second_good,
            ))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::domain::analysis::{Param, build as build_method};
    use crate::domain::fact::UnitId;

    fn close(actual: f64, expected: f64, tolerance: f64) -> bool {
        (actual - expected).abs() <= tolerance
    }

    #[test]
    fn kappa_agrees_with_the_published_worked_example() {
        // The worked example of the article "Cohen's kappa" (Wikipedia): 50
        // units, both yes 20, first yes and second no 5, first no and second
        // yes 10, both no 15: p_o = 0.7, p_e = 0.5, kappa = 0.4.
        let found = kappa(20, 5, 10, 15).unwrap();
        assert!(close(found.value, 0.4, 1e-12), "{}", found.value);
        // The standard error and the interval are computed by hand from the
        // formula of Fleiss, Cohen and Everitt (1969) in the module doc; they
        // are not taken from a published table. p11 0.4, p12 0.1, p21 0.2,
        // p22 0.3; rows 0.5 and 0.5, columns 0.6 and 0.4; 1 - kappa = 0.6.
        //   diagonal: 0.4 (1 - 1.1 x 0.6)^2 + 0.3 (1 - 0.9 x 0.6)^2
        //           = 0.4 x 0.1156 + 0.3 x 0.2116 = 0.10972
        //   off:      0.36 (0.1 x 1.1^2 + 0.2 x 0.9^2) = 0.36 x 0.283 = 0.10188
        //   less:     (0.4 - 0.5 x 0.6)^2 = 0.01
        //   var = (0.10972 + 0.10188 - 0.01) / (50 x 0.5^2) = 0.2016 / 12.5
        //       = 0.016128, se = 0.126996, and 0.4 -/+ 1.959964 x 0.126996
        //       = 0.4 -/+ 0.248908: 0.1511 to 0.6489.
        let se = found.se.clone().unwrap();
        assert!(close(se, 0.1270, 1e-4), "{se}");
        let (lower, upper) = found.interval().unwrap();
        assert!(close(lower, 0.1511, 1e-4), "{lower}");
        assert!(close(upper, 0.6489, 1e-4), "{upper}");
    }

    #[test]
    fn kappa_without_a_positive_variance_has_no_interval_and_says_why() {
        // The lenses agree on every unit: kappa 1, and the variance is
        // 1 - (1 - 0)^2 = 0 (the diagonal 0.5 + 0.5, less 1).
        let found = kappa(10, 0, 0, 10).unwrap();
        assert!(close(found.value, 1.0, 1e-12), "{}", found.value);
        assert_eq!(found.se, Err(NO_VARIANCE.to_owned()));
        let mut units = vec![(Some(true), Some(true)); 10];
        units.extend([(Some(false), Some(false)); 10]);
        let given = BTreeMap::from([("min_units".to_owned(), Param::Number(1.0))]);
        let finding = agree(&units, given);
        assert_eq!(
            figure(&finding, "kappa"),
            &Quantity::scalar(1.0, Unit::Number)
        );
        assert!(matches!(
            figure(&finding, "kappa interval"),
            Quantity::Missing(why) if why.contains("not positive")
        ));
    }

    #[test]
    fn kappa_has_none_for_an_empty_row_or_column_and_says_why() {
        let why = kappa(10, 5, 0, 0).unwrap_err();
        assert!(why.contains("the first lens gave no bad verdict"), "{why}");
        let why = kappa(10, 0, 5, 0).unwrap_err();
        assert!(why.contains("the second lens gave no bad verdict"), "{why}");
        assert!(kappa(0, 0, 0, 0).is_err());
    }

    /// The verdicts of two lenses: `(first, second)` a unit, `None` for no
    /// judgement.
    fn judged(units: &[(Option<bool>, Option<bool>)]) -> JudgedByBoth {
        let verdict = |good: bool| if good { Verdict::Good } else { Verdict::Bad };
        let mut judged = JudgedByBoth {
            selected: units.len() as u64,
            ..JudgedByBoth::default()
        };
        for (index, (one, other)) in units.iter().enumerate() {
            let unit = UnitId::new(format!("u{index:03}")).unwrap();
            match (one, other) {
                (Some(one), Some(other)) => {
                    judged.both.insert(unit, (verdict(*one), verdict(*other)));
                }
                (Some(_), None) => judged.first_only += 1,
                (None, Some(_)) => judged.second_only += 1,
                (None, None) => {}
            }
        }
        judged
    }

    fn agree(units: &[(Option<bool>, Option<bool>)], given: BTreeMap<String, Param>) -> Finding {
        let Analysis::Lenses(analysis) = build_method(NAME, given).unwrap() else {
            panic!("a lens analysis");
        };
        let judged = judged(units);
        let (review, tests) = (Lens::new("review").unwrap(), Lens::new("tests").unwrap());
        analysis.analyse(&LensInput {
            first: &review,
            second: &tests,
            judged: &judged,
        })
    }

    fn figure<'a>(finding: &'a Finding, label: &str) -> &'a Quantity {
        let found = finding.figures().iter().find(|f| f.label == label);
        &found.unwrap_or_else(|| panic!("no {label}")).quantity
    }

    /// The example of the article: 20, 5, 10, 15, and two units judged by
    /// one lens only.
    fn example() -> Vec<(Option<bool>, Option<bool>)> {
        let mut units = Vec::new();
        units.extend([(Some(true), Some(true)); 20]);
        units.extend([(Some(true), Some(false)); 5]);
        units.extend([(Some(false), Some(true)); 10]);
        units.extend([(Some(false), Some(false)); 15]);
        units.extend([(Some(true), None), (None, Some(false))]);
        units
    }

    #[test]
    fn the_table_the_agreements_and_the_rates_of_each_lens() {
        let finding = agree(&example(), BTreeMap::new());
        assert_eq!(finding.evidence(), &Evidence::Enough);
        let count = |label: &str| figure(&finding, label).clone();
        assert_eq!(count("units judged by both"), Quantity::Count(50));
        assert_eq!(count("judged by the first only"), Quantity::Count(1));
        assert_eq!(count("judged by the second only"), Quantity::Count(1));
        assert_eq!(count("first good second bad"), Quantity::Count(5));
        assert_eq!(
            count("observed agreement"),
            Quantity::scalar(35.0 / 50.0, Unit::Proportion)
        );
        let Quantity::Scalar { value, .. } = figure(&finding, "kappa") else {
            panic!("a number");
        };
        assert!(close(*value, 0.4, 1e-12), "{value}");
        // 2 x 20 / (40 + 15) and 2 x 15 / (30 + 15).
        assert_eq!(
            count("positive agreement"),
            Quantity::scalar(40.0 / 55.0, Unit::Proportion)
        );
        assert_eq!(
            count("negative agreement"),
            Quantity::scalar(30.0 / 45.0, Unit::Proportion)
        );
        // The rate of each lens over the fifty units: 25/50 and 30/50.
        assert_eq!(finding.parts()[0].heading, "first: review");
        assert_eq!(
            finding.parts()[0].figures[0].quantity,
            Quantity::Fraction {
                part: 25,
                whole: 50
            }
        );
        assert_eq!(
            finding.parts()[1].figures[0].quantity,
            Quantity::Fraction {
                part: 30,
                whole: 50
            }
        );
        assert!(finding.conclusion().is_none());
    }

    #[test]
    fn fewer_units_than_declared_give_the_table_and_no_kappa() {
        let given = BTreeMap::from([("min_units".to_owned(), Param::Number(60.0))]);
        let finding = agree(&example(), given);
        assert_eq!(finding.evidence(), &Evidence::TooFew { have: 50, need: 60 });
        assert_eq!(figure(&finding, "both good"), &Quantity::Count(20));
        assert!(matches!(
            figure(&finding, "kappa"),
            Quantity::Missing(why) if why.contains("min_units")
        ));
    }

    #[test]
    fn a_lens_that_always_says_bad_is_seen() {
        // The second lens says bad of every unit: an empty column, no kappa,
        // and no positive agreement.
        let mut units = vec![(Some(true), Some(false)); 15];
        units.extend([(Some(false), Some(false)); 10]);
        let finding = agree(&units, BTreeMap::new());
        assert!(matches!(
            figure(&finding, "kappa"),
            Quantity::Missing(why) if why.contains("the second lens gave no good verdict")
        ));
        assert_eq!(
            figure(&finding, "observed agreement"),
            &Quantity::scalar(10.0 / 25.0, Unit::Proportion)
        );
        assert_eq!(
            figure(&finding, "positive agreement"),
            &Quantity::scalar(0.0, Unit::Proportion)
        );
        assert_eq!(
            figure(&finding, "negative agreement"),
            &Quantity::scalar(20.0 / 35.0, Unit::Proportion)
        );
    }
}
