//! A decision that weighs quality against a value such as cost: the utility
//! of the other group against the reference, its probability of being above
//! 0, and a conclusion.
//!
//! ```text
//! draw i:  difference_i  the other rate minus the reference rate, in points
//!          change_i      the change of the mean of the value, in percent
//!          U_i = difference_i - lambda x change_i
//!                   │
//!                   ▼
//! P(U > 0) >= threshold       adopt
//! P(U > 0) <= 1 - threshold   do not adopt
//! otherwise                   no clear difference
//! ```
//!
//! The draws are those of [`super::resample`], paired i-th with i-th, from
//! one generator made from the seed, in this order: the differences of the
//! rates, then the changes of the value, then the changes of each value of
//! `beside` in the order given. A step that cannot run (a group carries no
//! value) draws nothing.
//!
//! Lambda is a chosen weight: the points of rate a reader gives up for one
//! percent less of the value. The result says so, and gives the probability
//! for other lambdas too, to show whether the answer depends on the weight.
//!
//! Method `utility`, for two groups and a value metric. Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `value_metric` | required | the id of the value metric that enters U |
//! | `lambda` | 0.1 | the weight of one percent of the value, in points; at least 0 |
//! | `lambdas` | `[0.05, 0.1, 0.2]` | other weights the probability is given for |
//! | `threshold` | 0.8 | strictly between 0.5 and 1 |
//! | `needed` | 20 | the units each group needs, at least 1 |
//! | `beside` | none | ids of value metrics whose change is shown and does not enter U |
//! | `draws` | 10000 | the number of draws, from 100 to 1000000 |
//! | `seed` | 0 | the seed of the generator, a whole number |
//!
//! Figures: `value`, `lambda`, `median difference` and `difference interval`
//! (points), `median change` and `change interval` (percent), `median
//! utility` and `utility interval`, `probability utility above 0`,
//! `threshold`, `needed`, `draws`, `seed`. Parts: one for each group (headed
//! `reference: <name>` and `other: <name>`) with `units judged`, `good`,
//! `units carrying the value` and `mean of the value`; one headed
//! `probability utility above 0 by lambda` with a figure `lambda <weight>`
//! for each weight of `lambdas`; one headed `beside: <metric>` for each
//! value of `beside`, with `median change` and `change interval`.
//!
//! Evidence and conclusion:
//!
//! - unavailable, beginning `no value`, when a group carries no unit of the
//!   value; the figures that can be computed are still given;
//! - too few when either group has fewer units than `needed`, counting for
//!   each group the fewer of the units judged and the units carrying the
//!   value; the figures are given and there is no conclusion;
//! - otherwise `adopt`, `do_not_adopt` or `no_clear_difference`;
//! - groups not assigned by an experiment get the figures and the
//!   probability, a note that they say nothing about cause, and no
//!   conclusion.

use std::sync::Arc;

use super::random::Generator;
use super::resample::{
    RateCount, change_draws, draws_param, group_values, heading, mean, metric_param,
    probability_above_zero, rate_difference_draws, scalar_or, seed_param, summarise,
    summary_figures,
};
use super::{
    AFTER_THE_FACT, Analysis, Evidence, Finding, Group, GroupAnalysis, GroupInput, Method, Param,
    ParamError, Params, Part, Quantity, Shape, Unit, labelled,
};
use crate::domain::metric::MetricId;

/// The name of the method.
const NAME: &str = "utility";

/// The weights the probability is given for when the definitions give none.
const DEFAULT_LAMBDAS: [f64; 3] = [0.05, 0.1, 0.2];

/// The note that says what lambda is.
const LAMBDA_NOTE: &str =
    "lambda is a chosen weight (points of rate per percent of the value), not a measurement";

/// The reason of a figure of draws when no draw could be made.
const NO_DRAW: &str = "no draw could be made";

/// The values of a group, or why there are none.
type Values = Result<Vec<f64>, String>;

/// The utility of the other group against the reference.
pub const UTILITY: Method = Method::new(
    NAME,
    "rate difference less lambda times value change: P(U > 0) and a conclusion",
    Shape::Groups,
    build,
);

/// The analysis, with its parameters.
#[derive(Debug, Clone, PartialEq)]
struct Utility {
    value: MetricId,
    lambda: f64,
    lambdas: Vec<f64>,
    threshold: f64,
    needed: u64,
    beside: Vec<MetricId>,
    draws: usize,
    seed: u64,
}

fn build(params: &mut Params) -> Result<Analysis, ParamError> {
    let value = metric_param(params, "value_metric")?;
    let lambda = params.number_or("lambda", 0.1)?;
    if lambda < 0.0 {
        return Err(params.invalid("lambda", "a number of at least 0"));
    }
    let lambdas = match params.list("lambdas")? {
        None => DEFAULT_LAMBDAS.to_vec(),
        Some(list) => list
            .into_iter()
            .map(|item| match item {
                Param::Number(weight) if weight.is_finite() && weight >= 0.0 => Some(weight),
                _ => None,
            })
            .collect::<Option<Vec<f64>>>()
            .ok_or_else(|| params.invalid("lambdas", "a list of numbers of at least 0"))?,
    };
    let threshold = params.number_or("threshold", 0.8)?;
    if threshold <= 0.5 || threshold >= 1.0 {
        return Err(params.invalid("threshold", "a number strictly between 0.5 and 1"));
    }
    let needed = params.whole_or("needed", 1, 20)?;
    let beside = match params.list("beside")? {
        None => Vec::new(),
        Some(list) => list
            .into_iter()
            .map(|item| match item {
                Param::Text(text) => MetricId::new(text).ok(),
                _ => None,
            })
            .collect::<Option<Vec<MetricId>>>()
            .ok_or_else(|| params.invalid("beside", "a list of metric ids"))?,
    };
    let draws = draws_param(params)?;
    let seed = seed_param(params)?;
    Ok(Analysis::Groups(Arc::new(Utility {
        value,
        lambda,
        lambdas,
        threshold,
        needed,
        beside,
        draws,
        seed,
    })))
}

/// The utility draw by draw at a weight: the i-th difference less lambda
/// times the i-th change. `None` when there is no change of the value.
fn utilities(differences: &[f64], changes: Option<&[f64]>, lambda: f64) -> Option<Vec<f64>> {
    let changes = changes?;
    let drawn = differences
        .iter()
        .zip(changes)
        .map(|(difference, change)| difference - lambda * change)
        .collect();
    Some(drawn)
}

/// Draws of the change of a value between the groups, or why there are none.
fn draw_changes(
    generator: &mut Generator,
    reference: &Values,
    other: &Values,
    draws: usize,
) -> Values {
    match (reference, other) {
        (Ok(reference), Ok(other)) => {
            let changes = change_draws(generator, reference, other, draws);
            changes.ok_or_else(|| "no value".to_owned())
        }
        (Err(reason), _) | (_, Err(reason)) => Err(reason.clone()),
    }
}

/// The units of a group carrying the value.
fn carrying(values: &Values) -> u64 {
    values.as_ref().map_or(0, |values| values.len() as u64)
}

/// The part of one group.
fn group_part(role: &str, group: &Group<'_>, values: &Values) -> Part {
    let count = RateCount::of(group.rate);
    let carried = carrying(values);
    let mean_of_value = match values {
        Ok(values) => scalar_or(mean(values), Unit::Number, "no value"),
        Err(reason) => Quantity::Missing(reason.clone()),
    };
    Part {
        heading: heading(role, group),
        figures: vec![
            labelled("units judged", Quantity::Count(count.total)),
            labelled(
                "good",
                Quantity::Fraction {
                    part: count.good,
                    whole: count.total,
                },
            ),
            labelled("units carrying the value", Quantity::Count(carried)),
            labelled("mean of the value", mean_of_value),
        ],
    }
}

/// The part of a value shown beside the utility.
fn beside_part(id: &MetricId, changes: &Values) -> Part {
    let (summary, reason) = match changes {
        Ok(changes) => (summarise(changes), "the mean of the reference group is 0"),
        Err(reason) => (None, reason.as_str()),
    };
    let [median, interval] = summary_figures(summary, Unit::Percent, reason);
    Part {
        heading: format!("beside: {id}"),
        figures: vec![
            labelled("median change", median),
            labelled("change interval", interval),
        ],
    }
}

impl Utility {
    /// The conclusion from the probability that the utility is above 0.
    fn conclusion(&self, probability: f64, other: &str) -> (&'static str, String) {
        let threshold = self.threshold;
        let p = format!("the probability that U is above 0 is {probability:.3}");
        if probability >= threshold {
            let words = format!("adopt {other}: {p}, at or above {threshold}");
            ("adopt", words)
        } else if probability <= 1.0 - threshold {
            let words = format!("do not adopt {other}: {p}, at or below 1 - {threshold}");
            ("do_not_adopt", words)
        } else {
            let words = format!("no clear difference: {p}");
            ("no_clear_difference", words)
        }
    }

    /// The evidence: no value, too few units in a group, or enough.
    fn evidence(&self, input: &GroupInput<'_>, values: [&Values; 2]) -> Evidence {
        let [reference_values, other_values] = values;
        if let Err(reason) = reference_values.as_ref().and(other_values.as_ref()) {
            return Evidence::Unavailable(format!("no value: {reason}"));
        }
        let reference = RateCount::of(input.reference.rate).total;
        let other = RateCount::of(input.other.rate).total;
        let have = reference
            .min(carrying(reference_values))
            .min(other)
            .min(carrying(other_values));
        if have < self.needed {
            Evidence::TooFew {
                have,
                need: self.needed,
            }
        } else {
            Evidence::Enough
        }
    }
}

impl GroupAnalysis for Utility {
    fn values(&self) -> Vec<MetricId> {
        let mut ids = vec![self.value.clone()];
        for id in &self.beside {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
        ids
    }

    fn analyse(&self, input: &GroupInput<'_>) -> Finding {
        let reference = RateCount::of(input.reference.rate);
        let other = RateCount::of(input.other.rate);
        let reference_values = group_values(&input.reference, &self.value);
        let other_values = group_values(&input.other, &self.value);

        // The order of the draws is part of the contract: see the module doc.
        let mut generator = Generator::new(self.seed);
        let differences = rate_difference_draws(&mut generator, reference, other, self.draws);
        let changes = draw_changes(&mut generator, &reference_values, &other_values, self.draws);
        let mut beside = Vec::new();
        for id in &self.beside {
            let reference_beside = group_values(&input.reference, id);
            let other_beside = group_values(&input.other, id);
            let drawn = draw_changes(&mut generator, &reference_beside, &other_beside, self.draws);
            beside.push(beside_part(id, &drawn));
        }

        let evidence = self.evidence(input, [&reference_values, &other_values]);
        let enough = evidence == Evidence::Enough;
        let no_value = match &changes {
            Ok(_) => NO_DRAW.to_owned(),
            Err(reason) => reason.clone(),
        };
        let change_slice = changes.as_deref().ok();
        let utility = utilities(&differences, change_slice, self.lambda);
        let probability = utility.as_deref().and_then(probability_above_zero);

        let difference_summary = summarise(&differences);
        let [difference_median, difference_interval] =
            summary_figures(difference_summary, Unit::Points, NO_DRAW);
        let change_summary = change_slice.and_then(summarise);
        let [change_median, change_interval] =
            summary_figures(change_summary, Unit::Percent, &no_value);
        let utility_summary = utility.as_deref().and_then(summarise);
        let [utility_median, utility_interval] =
            summary_figures(utility_summary, Unit::Number, &no_value);
        let mut by_lambda = Vec::new();
        for lambda in &self.lambdas {
            let at = utilities(&differences, change_slice, *lambda);
            let at = at.as_deref().and_then(probability_above_zero);
            let figure = scalar_or(at, Unit::Probability, &no_value);
            by_lambda.push(labelled(format!("lambda {lambda}"), figure));
        }

        let mut finding = Finding::new(NAME, evidence)
            .part(group_part("reference", &input.reference, &reference_values))
            .part(group_part("other", &input.other, &other_values))
            .figure("value", Quantity::Text(self.value.to_string()))
            .figure("lambda", Quantity::scalar(self.lambda, Unit::Number))
            .figure("median difference", difference_median)
            .figure("difference interval", difference_interval)
            .figure("median change", change_median)
            .figure("change interval", change_interval)
            .figure("median utility", utility_median)
            .figure("utility interval", utility_interval)
            .figure(
                "probability utility above 0",
                scalar_or(probability, Unit::Probability, &no_value),
            )
            .part(Part {
                heading: "probability utility above 0 by lambda".to_owned(),
                figures: by_lambda,
            });
        for part in beside {
            finding = finding.part(part);
        }
        finding = finding
            .figure(
                "threshold",
                Quantity::scalar(self.threshold, Unit::Probability),
            )
            .figure("needed", Quantity::Count(self.needed))
            .figure("draws", Quantity::Count(self.draws as u64))
            .figure("seed", Quantity::Count(self.seed))
            .note(LAMBDA_NOTE);
        if !input.assigned {
            return finding.note(AFTER_THE_FACT);
        }
        match probability {
            Some(probability) if enough => {
                let (code, words) = self.conclusion(probability, input.other.name);
                finding
                    .clone()
                    .with_conclusion(code, words)
                    .unwrap_or(finding)
            }
            _ => finding,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::domain::analysis::build as build_method;
    use crate::domain::fact::{Amount, Verdict};
    use crate::domain::metric::Series;
    use crate::domain::metric::tests::{cost_series, rate_series};

    fn verdicts(good: usize, total: usize) -> Vec<bool> {
        (0..total).map(|index| index < good).collect()
    }

    fn params(extra: &[(&str, Param)]) -> BTreeMap<String, Param> {
        let mut given = BTreeMap::from([
            ("value_metric".to_owned(), Param::Text("cost".to_owned())),
            ("draws".to_owned(), Param::Number(2000.0)),
            ("seed".to_owned(), Param::Number(1.0)),
        ]);
        for (key, value) in extra {
            given.insert((*key).to_owned(), value.clone());
        }
        given
    }

    fn analysis(given: BTreeMap<String, Param>) -> Arc<dyn GroupAnalysis> {
        match build_method(NAME, given).unwrap() {
            Analysis::Groups(analysis) => analysis,
            other => panic!("{other:?}"),
        }
    }

    /// The series of two groups: rates and costs. The duration of a unit is
    /// its cost, under another metric id.
    struct Sides {
        cost: MetricId,
        duration: MetricId,
        reference_rate: Series<Verdict>,
        other_rate: Series<Verdict>,
        reference_cost: Series<Amount>,
        other_cost: Series<Amount>,
    }

    impl Sides {
        fn new(rates: [(usize, usize); 2], costs: [(f64, usize); 2]) -> Self {
            let [(reference_good, reference_total), (other_good, other_total)] = rates;
            let [
                (reference_value, reference_count),
                (other_value, other_count),
            ] = costs;
            Self {
                cost: MetricId::new("cost").unwrap(),
                duration: MetricId::new("duration").unwrap(),
                reference_rate: rate_series(&verdicts(reference_good, reference_total)),
                other_rate: rate_series(&verdicts(other_good, other_total)),
                reference_cost: cost_series(&vec![reference_value; reference_count]),
                other_cost: cost_series(&vec![other_value; other_count]),
            }
        }

        fn values<'a>(
            &'a self,
            series: &'a Series<Amount>,
            given: bool,
        ) -> BTreeMap<&'a MetricId, &'a Series<Amount>> {
            if given {
                BTreeMap::from([(&self.cost, series), (&self.duration, series)])
            } else {
                BTreeMap::new()
            }
        }

        fn input(&self, assigned: bool, given: bool) -> GroupInput<'_> {
            GroupInput {
                reference: Group {
                    name: "before",
                    rate: &self.reference_rate,
                    values: self.values(&self.reference_cost, given),
                },
                other: Group {
                    name: "after",
                    rate: &self.other_rate,
                    values: self.values(&self.other_cost, given),
                },
                assigned,
            }
        }
    }

    fn figure<'a>(finding: &'a Finding, label: &str) -> &'a Quantity {
        let figure = finding.figures().iter().find(|f| f.label == label);
        &figure.unwrap().quantity
    }

    fn value(quantity: &Quantity) -> f64 {
        match quantity {
            Quantity::Scalar { value, .. } => *value,
            other => panic!("{other:?}"),
        }
    }

    /// The number of a top figure.
    fn number(finding: &Finding, label: &str) -> f64 {
        value(figure(finding, label))
    }

    const ABOVE: &str = "probability utility above 0";

    #[test]
    fn two_points_lower_at_half_the_cost_is_adopted() {
        let sides = Sides::new([(800, 1000), (780, 1000)], [(10.0, 50), (5.0, 50)]);
        let finding = analysis(params(&[])).analyse(&sides.input(true, true));
        assert_eq!(finding.evidence(), &Evidence::Enough);
        let difference = number(&finding, "median difference");
        assert!((difference + 2.0).abs() < 0.5, "{difference}");
        assert!((number(&finding, "median change") + 50.0).abs() < 1e-9);
        // U = difference + 0.1 x 50.
        assert!(number(&finding, "median utility") > 0.0);
        assert!(number(&finding, ABOVE) >= 0.8);
        assert_eq!(finding.conclusion().map(|c| c.code), Some("adopt"));
        assert!(finding.notes().iter().any(|note| note == LAMBDA_NOTE));
    }

    #[test]
    fn the_same_rate_at_forty_percent_more_cost_is_not_adopted() {
        let sides = Sides::new([(800, 1000), (800, 1000)], [(10.0, 50), (14.0, 50)]);
        let finding = analysis(params(&[])).analyse(&sides.input(true, true));
        assert!((number(&finding, "median change") - 40.0).abs() < 1e-9);
        // U = difference - 0.1 x 40.
        assert!(number(&finding, "median utility") < 0.0);
        assert!(number(&finding, ABOVE) <= 0.2);
        assert_eq!(finding.conclusion().map(|c| c.code), Some("do_not_adopt"));
    }

    #[test]
    fn the_same_rate_at_the_same_cost_has_no_clear_difference() {
        let sides = Sides::new([(800, 1000), (800, 1000)], [(10.0, 50), (10.0, 50)]);
        let finding = analysis(params(&[])).analyse(&sides.input(true, true));
        let p = number(&finding, ABOVE);
        assert!(p > 0.2 && p < 0.8, "{p}");
        let code = finding.conclusion().map(|c| c.code);
        assert_eq!(code, Some("no_clear_difference"));
    }

    #[test]
    fn groups_split_after_the_fact_get_figures_and_no_conclusion() {
        let sides = Sides::new([(800, 1000), (780, 1000)], [(10.0, 50), (5.0, 50)]);
        let finding = analysis(params(&[])).analyse(&sides.input(false, true));
        assert_eq!(finding.evidence(), &Evidence::Enough);
        assert!(number(&finding, ABOVE) >= 0.8);
        assert_eq!(finding.conclusion(), None);
        assert!(finding.notes().iter().any(|note| note == AFTER_THE_FACT));
    }

    #[test]
    fn too_few_units_print_the_figures_and_conclude_nothing() {
        // 1000 judged in each group but only 10 carrying the cost.
        let sides = Sides::new([(800, 1000), (780, 1000)], [(10.0, 10), (5.0, 10)]);
        let finding = analysis(params(&[])).analyse(&sides.input(true, true));
        let too_few = Evidence::TooFew { have: 10, need: 20 };
        assert_eq!(finding.evidence(), &too_few);
        assert!(number(&finding, "median utility") > 0.0);
        assert_eq!(finding.conclusion(), None);
    }

    #[test]
    fn no_value_is_unavailable_with_the_rate_figures_still_given() {
        let sides = Sides::new([(800, 1000), (780, 1000)], [(10.0, 50), (5.0, 50)]);
        let finding = analysis(params(&[])).analyse(&sides.input(true, false));
        assert!(matches!(
            finding.evidence(),
            Evidence::Unavailable(reason) if reason.starts_with("no value")
        ));
        let utility = figure(&finding, "median utility");
        assert!(matches!(utility, Quantity::Missing(_)));
        let difference = figure(&finding, "median difference");
        assert!(matches!(difference, Quantity::Scalar { .. }));
        assert_eq!(finding.conclusion(), None);
    }

    #[test]
    fn the_output_repeats_and_a_value_beside_does_not_enter_the_utility() {
        let sides = Sides::new([(800, 1000), (780, 1000)], [(10.0, 50), (5.0, 50)]);
        let input = sides.input(true, true);
        let plain = analysis(params(&[]));
        assert_eq!(plain.analyse(&input), plain.analyse(&input));
        let duration = Param::List(vec![Param::Text("duration".to_owned())]);
        let beside = analysis(params(&[("beside", duration)]));
        let ids = vec![sides.cost.clone(), sides.duration.clone()];
        assert_eq!(beside.values(), ids);
        let with = beside.analyse(&input);
        let without = plain.analyse(&input);
        let utility = figure(&with, "median utility");
        assert_eq!(utility, figure(&without, "median utility"));
        let headings: Vec<&str> = with.parts().iter().map(|p| p.heading.as_str()).collect();
        assert!(headings.contains(&"beside: duration"));
        let lambdas = with
            .parts()
            .iter()
            .find(|part| part.heading == "probability utility above 0 by lambda")
            .unwrap();
        let labels: Vec<&str> = lambdas.figures.iter().map(|f| f.label.as_str()).collect();
        assert_eq!(labels, ["lambda 0.05", "lambda 0.1", "lambda 0.2"]);
        assert_eq!(figure(&with, "seed"), &Quantity::Count(1));
    }

    #[test]
    fn the_parameters_are_checked() {
        let refused = |extra: &[(&str, Param)]| {
            matches!(
                build_method(NAME, params(extra)),
                Err(ParamError::Invalid { .. })
            )
        };
        assert!(refused(&[("threshold", Param::Number(0.5))]));
        assert!(refused(&[("threshold", Param::Number(1.0))]));
        assert!(refused(&[("lambda", Param::Number(-0.1))]));
        assert!(refused(&[("needed", Param::Number(0.0))]));
        let text = Param::List(vec![Param::Text("x".to_owned())]);
        assert!(refused(&[("lambdas", text)]));
        assert!(refused(&[(
            "beside",
            Param::List(vec![Param::Number(1.0)])
        )]));
        assert!(matches!(
            build_method(NAME, BTreeMap::new()),
            Err(ParamError::Missing { ref key, .. }) if key == "value_metric"
        ));
    }
}
