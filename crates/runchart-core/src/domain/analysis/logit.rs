//! Logistic regression of a rate on a few declared variables, with no
//! conclusion while the data is too small.
//!
//! ```text
//! units ──► a row of each variable; a unit missing one is left out, counted
//!             │
//!             ▼  a variable with one value over the rows is left out, named
//!   good (1) or bad (0) on a constant and the variables left
//!             │  iteratively reweighted least squares (Newton), on the
//!             │  variables standardised, with step halving
//!             ▼
//!   per variable: odds ratio per raw unit and per standard deviation,
//!                 its 95% interval (Wald), p value (two-sided)
//!             │
//!   smaller of good and bad >= per_variable x variables fitted?
//!       no  ──► the figures, too few, no conclusion
//!       yes ──► factors_found (the variables whose interval does not hold 1)
//!               or no_factor_found
//! ```
//!
//! The fit works on each variable centred and divided by its standard
//! deviation over the units fitted, which leaves the odds ratios, intervals
//! and p values of the original scale unchanged once the coefficients are
//! divided back. It has converged when the largest entry of the gradient of
//! the log likelihood (the score) on that standardised scale is at most
//! `1e-10` times the units fitted. It does not converge, and no figure is
//! given, when the iterations reach 100, a Newton step halved 40 times still
//! lowers the likelihood, a standardised coefficient passes 30 in size, the
//! information matrix stops being positive definite once a standardised
//! coefficient is above 5 in size, or a fitted probability lies within
//! `1e-10` of 0 or 1: the signs of complete or quasi-complete separation.
//!
//! An information matrix that is not positive definite while every
//! standardised coefficient is at most 5 in size (at the first iteration
//! they are all 0) means the variables are collinear: one repeats another.
//! That is a reason of its own, `the variables are collinear: one repeats
//! another`, apart from the fit that does not converge.
//!
//! Scales: `odds ratio`, `odds ratio interval` and `p value` are per raw
//! unit of the variable (one more of the value, one step of the map, or the
//! condition holding against not); `odds ratio per standard deviation` is
//! per standard deviation of the variable over the units fitted, the scale
//! the fit works on. The p value is the same on both scales. For a variable
//! with a tiny spread a figure per raw unit can be too large to hold: it is
//! then missing, with the reason `too large to print per unit: read the
//! figure per standard deviation`.
//!
//! Method `logit`, for a rate metric with its factors. Parameters:
//!
//! | key | default | what |
//! |-----|---------|------|
//! | `variables` | required | a list of tables, one a variable (below) |
//! | `max` | 3 | the most variables accepted, at least 1 |
//! | `per_variable` | 10 | the units of the smaller side needed for each variable fitted, at least 1 |
//!
//! A variable is a table with a `name` and one of:
//!
//! - `value = "<value name>"`: a measured value of the unit (`cost` and
//!   `duration` included);
//! - `condition = "<key>"` with `map = { <text> = <number>, .. }`: the
//!   condition turned into a number; a text not in the map leaves the unit
//!   out;
//! - `condition = "<key>"` with `equals = "<text>"`: 1 when the condition
//!   has this text, 0 otherwise.
//!
//! The key of a condition may be one derived from the time (`@day`, `@week`,
//! `@month`, `@hour`, `@weekday`); any other key starting with `@` is
//! refused.
//!
//! Figures: `units`, `units fitted`, `units left out missing a variable`,
//! `good` (out of the units fitted), `variables left out with one value`,
//! `smaller side`, `needed`. Parts, one for each variable fitted and headed
//! by its name: `odds ratio`, `odds ratio interval`, `p value`, `odds ratio
//! per standard deviation`.
//!
//! Invariants:
//!
//! - only one kind of result, no usable variable, collinear variables, or a
//!   fit that does not converge gives an unavailable finding with the reason
//!   and no figure;
//! - no figure holds a number that is not finite: such a figure is missing,
//!   with the reason;
//! - below the size rule the figures are given and there is no conclusion;
//! - an odds ratio is an association: the factors were not assigned, and a
//!   note says so.

use std::collections::BTreeMap;
use std::sync::Arc;

use super::special::{normal_cdf, normal_quantile};
use super::{
    Analysis, Evidence, FactorAnalysis, FactorInput, FactorUnit, Finding, Method, Param,
    ParamError, Params, Part, Quantity, Shape, Unit, ValueName, labelled,
};
use crate::domain::fact::{ConditionKey, Verdict};
use crate::domain::period::DerivedKey;

/// The name of the method.
const NAME: &str = "logit";

/// The most Newton iterations of a fit.
const MOST_ITERATIONS: usize = 100;

/// The most halvings of one Newton step.
const HALVINGS: usize = 40;

/// A fit has converged when no entry of the gradient on the standardised
/// scale is larger than this times the units fitted.
const TOLERANCE: f64 = 1e-10;

/// A standardised coefficient beyond this in size is diverging.
const DIVERGED: f64 = 30.0;

/// While every standardised coefficient is at most this in size, an
/// information matrix that is not positive definite means collinearity.
const SMALL: f64 = 5.0;

/// A fitted probability within this of 0 or 1 is a sign of separation.
const EXTREME: f64 = 1e-10;

/// The reason given when the fit does not converge.
const NOT_CONVERGING: &str = "the fit does not converge: a sign of complete separation";

/// The reason given when the variables are collinear.
const COLLINEAR: &str = "the variables are collinear: one repeats another";

/// The reason of a figure per raw unit that is too large to hold.
const TOO_LARGE: &str = "too large to print per unit: read the figure per standard deviation";

/// Logistic regression of a rate on declared variables.
pub const LOGIT: Method = Method::new(
    NAME,
    "logistic regression on a few variables: odds ratios, 95% intervals, p values",
    Shape::Factors,
    build,
);

/// Where the number of a variable comes from.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    /// A measured value of the unit.
    Value(ValueName),
    /// A condition, turned into a number by a map.
    Map {
        condition: ConditionKey,
        map: BTreeMap<String, f64>,
    },
    /// A condition: 1 when it has the text, 0 otherwise.
    Equals {
        condition: ConditionKey,
        equals: String,
    },
}

/// A declared variable.
#[derive(Debug, Clone, PartialEq)]
struct Variable {
    name: String,
    source: Source,
}

impl Variable {
    /// The number of the variable for a unit; `None` when the unit has none.
    fn of(&self, unit: &FactorUnit) -> Option<f64> {
        let number = match &self.source {
            Source::Value(name) => unit.values.get(name).copied(),
            Source::Map { condition, map } => unit
                .conditions
                .get(condition)
                .and_then(|text| map.get(text))
                .copied(),
            Source::Equals { condition, equals } => unit
                .conditions
                .get(condition)
                .map(|text| if text == equals { 1.0 } else { 0.0 }),
        };
        number.filter(|number| number.is_finite())
    }
}

/// The analysis, with its parameters.
#[derive(Debug, Clone, PartialEq)]
struct Logit {
    variables: Vec<Variable>,
    per_variable: u64,
}

/// Reads one variable from its table.
fn variable(mut table: Params) -> Result<Variable, ParamError> {
    let name = table.text("name")?.ok_or_else(|| table.missing("name"))?;
    if name.is_empty() || name.trim() != name {
        return Err(table.invalid("name", "a name, not empty and not padded"));
    }
    let value = table.text("value")?;
    let condition = table.text("condition")?;
    let source = match (value, condition) {
        (Some(value), None) => {
            let refused = table.invalid("value", "a value name");
            Source::Value(ValueName::new(value).map_err(|_| refused)?)
        }
        (None, Some(condition)) => {
            let refused = table.invalid(
                "condition",
                format!(
                    "a condition key (of those derived from the time: {})",
                    DerivedKey::listed(&DerivedKey::ALL, "or")
                ),
            );
            let condition = ConditionKey::new(condition)
                .ok()
                .filter(|key| DerivedKey::check(key).is_ok())
                .ok_or(refused)?;
            let map = table.take("map");
            let equals = table.text("equals")?;
            match (map, equals) {
                (Some(Param::Table(entries)), None) => {
                    let mut map = BTreeMap::new();
                    for (text, number) in entries {
                        match number {
                            Param::Number(number) if number.is_finite() => {
                                map.insert(text, number);
                            }
                            _ => return Err(table.invalid("map", "a table of numbers")),
                        }
                    }
                    if map.is_empty() {
                        return Err(table.invalid("map", "a table of at least one number"));
                    }
                    Source::Map { condition, map }
                }
                (None, Some(equals)) => Source::Equals { condition, equals },
                _ => {
                    let expected = "with it either map (a table of numbers) or equals (text)";
                    return Err(table.invalid("condition", expected));
                }
            }
        }
        (Some(_), Some(_)) => {
            return Err(table.invalid("value", "either value or condition, not both"));
        }
        (None, None) => return Err(table.missing("value")),
    };
    table.finish()?;
    Ok(Variable { name, source })
}

fn build(params: &mut Params) -> Result<Analysis, ParamError> {
    let most = params.whole_or("max", 1, 3)?;
    let per_variable = params.whole_or("per_variable", 1, 10)?;
    let tables = params
        .tables("variables")?
        .ok_or_else(|| params.missing("variables"))?;
    if tables.is_empty() {
        return Err(params.invalid("variables", "a list of at least one variable"));
    }
    if tables.len() as u64 > most {
        let expected = format!("at most {most} variables (the key max)");
        return Err(params.invalid("variables", expected));
    }
    let mut variables: Vec<Variable> = Vec::new();
    for table in tables {
        let variable = variable(table)?;
        if variables.iter().any(|known| known.name == variable.name) {
            return Err(params.invalid("variables", "variables with distinct names"));
        }
        variables.push(variable);
    }
    Ok(Analysis::Factors(Arc::new(Logit {
        variables,
        per_variable,
    })))
}

// ------------------------------------------------------------ the algebra

/// A square matrix, stored row by row.
#[derive(Debug, Clone, PartialEq)]
struct Square {
    size: usize,
    cells: Vec<f64>,
}

impl Square {
    fn zeros(size: usize) -> Self {
        Self {
            size,
            cells: vec![0.0; size * size],
        }
    }

    fn cell(&self, row: usize, column: usize) -> Option<f64> {
        if row < self.size && column < self.size {
            self.cells.get(row * self.size + column).copied()
        } else {
            None
        }
    }

    fn cell_mut(&mut self, row: usize, column: usize) -> Option<&mut f64> {
        if row < self.size && column < self.size {
            self.cells.get_mut(row * self.size + column)
        } else {
            None
        }
    }
}

/// The Cholesky factor `L` of a symmetric matrix, `A = L Lᵀ`. `None` when
/// the matrix is not positive definite, a pivot falling below `1e-12` of the
/// largest diagonal entry.
fn cholesky(matrix: &Square) -> Option<Square> {
    let size = matrix.size;
    let largest = (0..size)
        .filter_map(|index| matrix.cell(index, index))
        .fold(0.0, f64::max);
    if largest <= 0.0 || !largest.is_finite() {
        return None;
    }
    let mut lower = Square::zeros(size);
    for j in 0..size {
        let mut diagonal = matrix.cell(j, j)?;
        for k in 0..j {
            let entry = lower.cell(j, k)?;
            diagonal -= entry * entry;
        }
        if diagonal <= largest * 1e-12 || !diagonal.is_finite() {
            return None;
        }
        let root = diagonal.sqrt();
        *lower.cell_mut(j, j)? = root;
        for i in (j + 1)..size {
            let mut sum = matrix.cell(i, j)?;
            for k in 0..j {
                sum -= lower.cell(i, k)? * lower.cell(j, k)?;
            }
            *lower.cell_mut(i, j)? = sum / root;
        }
    }
    Some(lower)
}

/// Solves `L Lᵀ x = b` for `x`, given the Cholesky factor `L`.
fn solve(lower: &Square, b: &[f64]) -> Option<Vec<f64>> {
    let size = lower.size;
    let mut forward: Vec<f64> = Vec::with_capacity(size);
    for i in 0..size {
        let mut sum = *b.get(i)?;
        for (k, known) in forward.iter().enumerate() {
            sum -= lower.cell(i, k)? * known;
        }
        forward.push(sum / lower.cell(i, i)?);
    }
    let mut x = vec![0.0; size];
    for i in (0..size).rev() {
        let mut sum = *forward.get(i)?;
        for k in (i + 1)..size {
            sum -= lower.cell(k, i)? * x.get(k)?;
        }
        *x.get_mut(i)? = sum / lower.cell(i, i)?;
    }
    Some(x)
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// `1 / (1 + e^-t)`, without overflow.
fn sigmoid(t: f64) -> f64 {
    if t >= 0.0 {
        1.0 / (1.0 + (-t).exp())
    } else {
        let e = t.exp();
        e / (1.0 + e)
    }
}

/// `ln(1 + e^t)`, without overflow.
fn softplus(t: f64) -> f64 {
    if t > 0.0 {
        t + (-t).exp().ln_1p()
    } else {
        t.exp().ln_1p()
    }
}

/// The log likelihood of the coefficients.
fn log_likelihood(design: &[Vec<f64>], outcomes: &[f64], coefficients: &[f64]) -> f64 {
    design
        .iter()
        .zip(outcomes)
        .map(|(row, y)| {
            let t = dot(row, coefficients);
            y * t - softplus(t)
        })
        .sum()
}

/// The gradient `Xᵀ(y - p)` and the information `Xᵀ W X` of the log
/// likelihood at the coefficients.
fn newton_terms(
    design: &[Vec<f64>],
    outcomes: &[f64],
    coefficients: &[f64],
) -> Option<(Vec<f64>, Square)> {
    let size = coefficients.len();
    let mut gradient = vec![0.0; size];
    let mut information = Square::zeros(size);
    for (row, y) in design.iter().zip(outcomes) {
        let p = sigmoid(dot(row, coefficients));
        let weight = p * (1.0 - p);
        for (r, row_r) in row.iter().enumerate() {
            *gradient.get_mut(r)? += row_r * (y - p);
            for (c, row_c) in row.iter().enumerate() {
                *information.cell_mut(r, c)? += weight * row_r * row_c;
            }
        }
    }
    Some((gradient, information))
}

/// A logistic regression, on the original scale of the variables.
#[derive(Debug, Clone, PartialEq)]
struct Fit {
    /// The constant, then one coefficient for each variable.
    coefficients: Vec<f64>,
    /// The standard error of the coefficient of each variable.
    errors: Vec<f64>,
    /// The standard deviation of each variable over the rows: a coefficient
    /// times it is the coefficient per standard deviation.
    scales: Vec<f64>,
}

/// Why a fit gives no figure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FitError {
    /// The variables are collinear: the information matrix is not positive
    /// definite while the coefficients are small.
    Collinear,
    /// The fit does not converge: a sign of separation.
    NotConverging,
}

impl FitError {
    /// The reason of the finding.
    fn reason(self) -> &'static str {
        match self {
            Self::Collinear => COLLINEAR,
            Self::NotConverging => NOT_CONVERGING,
        }
    }
}

/// The Cholesky factor of the information at standardised coefficients, or
/// why there is none: collinear while every coefficient is small, not
/// converging otherwise.
fn factor_at(information: &Square, coefficients: &[f64]) -> Result<Square, FitError> {
    cholesky(information).ok_or_else(|| {
        if coefficients.iter().all(|c| c.abs() <= SMALL) {
            FitError::Collinear
        } else {
            FitError::NotConverging
        }
    })
}

/// The column of a variable: its centre and its scale.
fn standardise(rows: &[Vec<f64>], column: usize) -> Option<(f64, f64)> {
    let count = rows.len() as f64;
    let values: Vec<f64> = rows
        .iter()
        .filter_map(|row| row.get(column).copied())
        .collect();
    if values.len() != rows.len() {
        return None;
    }
    let centre = values.iter().sum::<f64>() / count;
    let spread = values.iter().map(|x| (x - centre).powi(2)).sum::<f64>() / count;
    let scale = spread.sqrt();
    if scale <= 0.0 || !scale.is_finite() {
        return None;
    }
    Some((centre, scale))
}

/// Fits good (1) or bad (0) on a constant and the columns of the rows.
/// [`FitError::Collinear`] when the columns are collinear;
/// [`FitError::NotConverging`] when the fit does not converge (see the
/// module doc), when a column has one value, or when the rows are not all of
/// one length.
fn fit(rows: &[Vec<f64>], outcomes: &[f64]) -> Result<Fit, FitError> {
    use FitError::NotConverging;
    let columns = rows.first().ok_or(NotConverging)?.len();
    if columns == 0 || outcomes.len() != rows.len() {
        return Err(NotConverging);
    }
    let mut centres = Vec::with_capacity(columns);
    let mut scales = Vec::with_capacity(columns);
    for column in 0..columns {
        let (centre, scale) = standardise(rows, column).ok_or(NotConverging)?;
        centres.push(centre);
        scales.push(scale);
    }
    let design: Vec<Vec<f64>> = rows
        .iter()
        .map(|row| {
            let standard = row
                .iter()
                .zip(centres.iter().zip(&scales))
                .map(|(x, (centre, scale))| (x - centre) / scale);
            std::iter::once(1.0).chain(standard).collect()
        })
        .collect();

    let mut coefficients = vec![0.0; columns + 1];
    let mut likelihood = log_likelihood(&design, outcomes, &coefficients);
    let enough = TOLERANCE * rows.len() as f64;
    let mut converged_information = None;
    for _ in 0..MOST_ITERATIONS {
        let terms = newton_terms(&design, outcomes, &coefficients);
        let (gradient, information) = terms.ok_or(NotConverging)?;
        // Converged when the score is 0 to within the tolerance; a step that
        // only shrank by halving says nothing about that.
        let score = gradient.iter().fold(0.0_f64, |most, g| most.max(g.abs()));
        if score.is_finite() && score <= enough {
            converged_information = Some(information);
            break;
        }
        let factor = factor_at(&information, &coefficients)?;
        let step = solve(&factor, &gradient).ok_or(NotConverging)?;
        let floor = likelihood - 1e-12 * likelihood.abs().max(1.0);
        let mut length = 1.0;
        let mut accepted = None;
        for _ in 0..HALVINGS {
            let next: Vec<f64> = coefficients
                .iter()
                .zip(&step)
                .map(|(coefficient, change)| coefficient + length * change)
                .collect();
            let next_likelihood = log_likelihood(&design, outcomes, &next);
            if next_likelihood >= floor {
                accepted = Some((next, next_likelihood));
                break;
            }
            length *= 0.5;
        }
        // Halving that finds no step keeping the likelihood is not
        // convergence.
        let (next, next_likelihood) = accepted.ok_or(NotConverging)?;
        coefficients = next;
        likelihood = next_likelihood;
        if coefficients
            .iter()
            .any(|coefficient| !coefficient.is_finite() || coefficient.abs() > DIVERGED)
        {
            return Err(NotConverging);
        }
    }
    let information = converged_information.ok_or(NotConverging)?;
    for row in &design {
        let p = sigmoid(dot(row, &coefficients));
        if !(EXTREME..=1.0 - EXTREME).contains(&p) {
            return Err(NotConverging);
        }
    }

    let factor = factor_at(&information, &coefficients)?;
    let mut original = vec![0.0; columns + 1];
    let mut errors = Vec::with_capacity(columns);
    let mut constant = *coefficients.first().ok_or(NotConverging)?;
    for column in 0..columns {
        let index = column + 1;
        let mut unit = vec![0.0; columns + 1];
        *unit.get_mut(index).ok_or(NotConverging)? = 1.0;
        let variance = *solve(&factor, &unit)
            .ok_or(NotConverging)?
            .get(index)
            .ok_or(NotConverging)?;
        if variance <= 0.0 || !variance.is_finite() {
            return Err(NotConverging);
        }
        let scale = *scales.get(column).ok_or(NotConverging)?;
        let coefficient = *coefficients.get(index).ok_or(NotConverging)? / scale;
        constant -= coefficient * *centres.get(column).ok_or(NotConverging)?;
        *original.get_mut(index).ok_or(NotConverging)? = coefficient;
        errors.push(variance.sqrt() / scale);
    }
    *original.first_mut().ok_or(NotConverging)? = constant;
    Ok(Fit {
        coefficients: original,
        errors,
        scales,
    })
}

// ----------------------------------------------------------- the analysis

/// A ratio, or missing with the reason when it is not finite.
fn ratio_or(value: f64, reason: &str) -> Quantity {
    if value.is_finite() {
        Quantity::scalar(value, Unit::Ratio)
    } else {
        Quantity::Missing(reason.to_owned())
    }
}

/// One coefficient of a variable as the fit gives it.
#[derive(Debug, Clone, Copy)]
struct Slope {
    /// The coefficient per raw unit.
    coefficient: f64,
    /// Its standard error, per raw unit.
    error: f64,
    /// The standard deviation of the variable.
    scale: f64,
}

/// The figures of one variable, and whether its interval holds 1.
fn variable_part(name: &str, slope: Slope, z: f64) -> (Part, bool) {
    let Slope {
        coefficient,
        error,
        scale,
    } = slope;
    // The interval on the log scale: it holds 1 when it holds 0 there.
    let log_lower = coefficient - z * error;
    let log_upper = coefficient + z * error;
    let (lower, upper) = (log_lower.exp(), log_upper.exp());
    let interval = if lower.is_finite() && upper.is_finite() {
        Quantity::interval95(lower, upper, Unit::Ratio)
    } else {
        Quantity::Missing(TOO_LARGE.to_owned())
    };
    let p_value = normal_cdf(-(coefficient / error).abs())
        .map(|tail| (2.0 * tail).min(1.0))
        .filter(|p| p.is_finite());
    let p_figure = p_value.map_or_else(
        || Quantity::Missing("could not be computed".to_owned()),
        |p| Quantity::scalar(p, Unit::Probability),
    );
    let part = Part {
        heading: name.to_owned(),
        figures: vec![
            labelled("odds ratio", ratio_or(coefficient.exp(), TOO_LARGE)),
            labelled("odds ratio interval", interval),
            labelled("p value", p_figure),
            labelled(
                "odds ratio per standard deviation",
                ratio_or((coefficient * scale).exp(), "could not be computed"),
            ),
        ],
    };
    (part, log_lower > 0.0 || log_upper < 0.0)
}

impl FactorAnalysis for Logit {
    fn analyse(&self, input: &FactorInput<'_>) -> Finding {
        let mut rows = Vec::new();
        let mut outcomes = Vec::new();
        let mut left_out = 0_u64;
        for unit in input.units {
            let row: Option<Vec<f64>> = self.variables.iter().map(|v| v.of(unit)).collect();
            match row {
                Some(row) => {
                    rows.push(row);
                    outcomes.push(if unit.verdict == Verdict::Good {
                        1.0
                    } else {
                        0.0
                    });
                }
                None => left_out += 1,
            }
        }
        let fitted = rows.len() as u64;
        let good = outcomes.iter().filter(|y| **y > 0.5).count() as u64;
        let bad = fitted.saturating_sub(good);
        if fitted == 0 {
            return Finding::unavailable(NAME, "no unit has a value of every variable");
        }
        if good == 0 || bad == 0 {
            return Finding::unavailable(NAME, "only one kind of result among the units fitted");
        }

        let mut kept = Vec::new();
        let mut one_value = Vec::new();
        for (index, variable) in self.variables.iter().enumerate() {
            let mut values = rows.iter().filter_map(|row| row.get(index).copied());
            let constant = match values.next() {
                None => true,
                Some(first) => values.all(|value| value == first),
            };
            if constant {
                one_value.push(variable.name.as_str());
            } else {
                kept.push(index);
            }
        }
        if kept.is_empty() {
            let names = one_value.join(", ");
            let why = format!("no usable variable: {names} have one value over the units fitted");
            return Finding::unavailable(NAME, why);
        }
        let pick = |row: &Vec<f64>| -> Vec<f64> {
            kept.iter().filter_map(|i| row.get(*i).copied()).collect()
        };
        let design: Vec<Vec<f64>> = rows.iter().map(pick).collect();
        let result = match fit(&design, &outcomes) {
            Ok(result) => result,
            Err(error) => return Finding::unavailable(NAME, error.reason()),
        };
        let Some(z) = normal_quantile(0.975) else {
            return Finding::unavailable(NAME, "the normal quantile could not be computed");
        };

        let need = self.per_variable.saturating_mul(kept.len() as u64);
        let smaller = good.min(bad);
        let evidence = if smaller < need {
            Evidence::TooFew {
                have: smaller,
                need,
            }
        } else {
            Evidence::Enough
        };
        let left_out_names = if one_value.is_empty() {
            "none".to_owned()
        } else {
            one_value.join(", ")
        };
        let mut finding = Finding::new(NAME, evidence.clone())
            .figure("units", Quantity::Count(input.units.len() as u64))
            .figure("units fitted", Quantity::Count(fitted))
            .figure(
                "units left out missing a variable",
                Quantity::Count(left_out),
            )
            .figure(
                "good",
                Quantity::Fraction {
                    part: good,
                    whole: fitted,
                },
            )
            .figure(
                "variables left out with one value",
                Quantity::Text(left_out_names),
            )
            .figure("smaller side", Quantity::Count(smaller))
            .figure("needed", Quantity::Count(need))
            .note("the factors were not assigned: an odds ratio is an association, not a cause");
        let mut found = Vec::new();
        let slopes = result
            .coefficients
            .iter()
            .skip(1)
            .zip(&result.errors)
            .zip(&result.scales)
            .map(|((coefficient, error), scale)| Slope {
                coefficient: *coefficient,
                error: *error,
                scale: *scale,
            });
        for (index, slope) in kept.iter().zip(slopes) {
            let Some(variable) = self.variables.get(*index) else {
                continue;
            };
            let (part, excludes_one) = variable_part(&variable.name, slope, z);
            if excludes_one {
                found.push(variable.name.as_str());
            }
            finding = finding.part(part);
        }
        if evidence != Evidence::Enough {
            return finding;
        }
        let (code, words) = if found.is_empty() {
            let words = "no variable has an interval of the odds ratio that does not hold 1";
            ("no_factor_found", words.to_owned())
        } else {
            let names = found.join(", ");
            let words = format!("the interval of the odds ratio does not hold 1 for: {names}");
            ("factors_found", words)
        };
        finding
            .clone()
            .with_conclusion(code, words)
            .unwrap_or(finding)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::analysis::build as build_method;
    use crate::domain::analysis::random::Generator;
    use crate::domain::estimate::Baseline;
    use crate::domain::fact::{Conditions, Timestamp, UnitId};

    fn text(text: &str) -> Param {
        Param::Text(text.to_owned())
    }

    fn given(variables: Vec<Param>) -> BTreeMap<String, Param> {
        BTreeMap::from([("variables".to_owned(), Param::List(variables))])
    }

    fn scalar_of(quantity: &Quantity) -> f64 {
        match quantity {
            Quantity::Scalar { value, .. } => *value,
            other => panic!("{other:?}"),
        }
    }

    fn interval_of(quantity: &Quantity) -> (f64, f64) {
        match quantity {
            Quantity::Interval { lower, upper, .. } => (*lower, *upper),
            other => panic!("{other:?}"),
        }
    }

    fn table(entries: &[(&str, Param)]) -> Param {
        let entries = entries.iter().map(|(k, v)| ((*k).to_owned(), v.clone()));
        Param::Table(entries.collect())
    }

    fn analysis(variables: Vec<Param>, extra: &[(&str, Param)]) -> Arc<dyn FactorAnalysis> {
        let mut params = given(variables);
        for (key, value) in extra {
            params.insert((*key).to_owned(), value.clone());
        }
        match build_method(NAME, params).unwrap() {
            Analysis::Factors(analysis) => analysis,
            other => panic!("{other:?}"),
        }
    }

    fn indicator() -> Param {
        table(&[
            ("name", text("integration")),
            ("condition", text("workflow")),
            ("equals", text("integration")),
        ])
    }

    fn unit(
        index: usize,
        good: bool,
        workflow: Option<&str>,
        values: &[(&str, f64)],
    ) -> FactorUnit {
        let mut conditions = Conditions::new();
        if let Some(workflow) = workflow {
            let key = ConditionKey::new("workflow").unwrap();
            conditions.insert(key, workflow.to_owned());
        }
        let values = values
            .iter()
            .map(|(name, value)| (ValueName::new(*name).unwrap(), *value));
        FactorUnit {
            unit: UnitId::new(format!("u{index:04}")).unwrap(),
            at: Timestamp::from_millis(index as i64),
            verdict: if good { Verdict::Good } else { Verdict::Bad },
            reason: None,
            conditions,
            values: values.collect(),
        }
    }

    /// The 2 x 2 table: a good and b bad with the integration workflow, c
    /// good and d bad with the unit workflow.
    fn table_units(a: usize, b: usize, c: usize, d: usize) -> Vec<FactorUnit> {
        let mut units = Vec::new();
        let cells = [
            (a, true, "integration"),
            (b, false, "integration"),
            (c, true, "unit"),
            (d, false, "unit"),
        ];
        for (count, good, workflow) in cells {
            for _ in 0..count {
                units.push(unit(units.len(), good, Some(workflow), &[]));
            }
        }
        units
    }

    fn run(analysis: &Arc<dyn FactorAnalysis>, units: &[FactorUnit]) -> Finding {
        analysis.analyse(&FactorInput {
            units,
            baseline: Baseline::default(),
        })
    }

    fn figure<'a>(finding: &'a Finding, heading: &str, label: &str) -> &'a Quantity {
        let part = finding.parts().iter().find(|p| p.heading == heading);
        let figure = part.and_then(|p| p.figures.iter().find(|f| f.label == label));
        &figure.unwrap().quantity
    }

    fn top(finding: &Finding, label: &str) -> Quantity {
        let figure = finding.figures().iter().find(|f| f.label == label);
        figure.unwrap().quantity.clone()
    }

    fn close(actual: f64, expected: f64) -> bool {
        (actual - expected).abs() <= 1e-7 * expected.abs().max(1.0)
    }

    #[test]
    fn one_binary_variable_gives_the_odds_ratio_of_the_two_by_two_table() {
        // The model is saturated, so the fit reproduces the table: the odds
        // ratio is a d / (b c) and the standard error of its log is
        // sqrt(1/a + 1/b + 1/c + 1/d) (Woolf).
        let (a, b, c, d) = (30.0_f64, 10.0_f64, 20.0_f64, 25.0_f64);
        let units = table_units(30, 10, 20, 25);
        let finding = run(&analysis(vec![indicator()], &[]), &units);
        let ratio = a * d / (b * c);
        let error = (1.0 / a + 1.0 / b + 1.0 / c + 1.0 / d).sqrt();
        let z = 1.959963984540054;
        let odds = scalar_of(figure(&finding, "integration", "odds ratio"));
        assert!(close(odds, ratio), "{odds}");
        let (lower, upper) = interval_of(figure(&finding, "integration", "odds ratio interval"));
        let expected_lower = (ratio.ln() - z * error).exp();
        let expected_upper = (ratio.ln() + z * error).exp();
        assert!(close(lower, expected_lower), "{lower}");
        assert!(close(upper, expected_upper), "{upper}");
        let p = scalar_of(figure(&finding, "integration", "p value"));
        let expected_p = 2.0 * normal_cdf(-ratio.ln() / error).unwrap();
        assert!(close(p, expected_p), "{p}");
        assert_eq!(finding.evidence(), &Evidence::Enough);
        let code = finding.conclusion().map(|c| c.code);
        assert_eq!(code, Some("factors_found"));
    }

    #[test]
    fn a_map_gives_the_same_fit_as_an_indicator() {
        let units = table_units(30, 10, 20, 25);
        let map = table(&[
            ("unit", Param::Number(0.0)),
            ("integration", Param::Number(1.0)),
        ]);
        let mapped = table(&[
            ("name", text("integration")),
            ("condition", text("workflow")),
            ("map", map),
        ]);
        let by_map = run(&analysis(vec![mapped], &[]), &units);
        let by_indicator = run(&analysis(vec![indicator()], &[]), &units);
        assert_eq!(by_map.parts(), by_indicator.parts());
    }

    #[test]
    fn the_score_equations_hold_at_the_fit() {
        // At the maximum of the likelihood, X'(y - p) = 0 on the original
        // scale, the constant included.
        let mut generator = Generator::new(9);
        let mut rows = Vec::new();
        let mut outcomes = Vec::new();
        for _ in 0..300 {
            let x1 = generator.normal();
            let x2 = 10.0 * generator.uniform();
            let x3 = if generator.uniform() < 0.4 { 1.0 } else { 0.0 };
            let p = sigmoid(0.5 + 0.8 * x1 - 0.2 * x2 + 0.7 * x3);
            outcomes.push(if generator.uniform() < p { 1.0 } else { 0.0 });
            rows.push(vec![x1, x2, x3]);
        }
        let result = fit(&rows, &outcomes).unwrap();
        let mut score = [0.0_f64; 4];
        for (row, y) in rows.iter().zip(&outcomes) {
            let full: Vec<f64> = std::iter::once(1.0).chain(row.iter().copied()).collect();
            let p = sigmoid(dot(&full, &result.coefficients));
            for (total, x) in score.iter_mut().zip(&full) {
                *total += x * (y - p);
            }
        }
        assert!(score.iter().all(|s| s.abs() < 1e-6), "{score:?}");
        assert!(result.errors.iter().all(|e| *e > 0.0 && e.is_finite()));
    }

    #[test]
    fn a_separated_set_is_reported_as_not_converging() {
        let mut units = Vec::new();
        for size in 1..=20 {
            units.push(unit(size, size > 10, None, &[("size", size as f64)]));
        }
        let size = table(&[("name", text("size")), ("value", text("size"))]);
        let finding = run(&analysis(vec![size], &[]), &units);
        let reason = Evidence::Unavailable(NOT_CONVERGING.to_owned());
        assert_eq!(finding.evidence(), &reason);
        assert!(finding.figures().is_empty());
        assert!(finding.parts().is_empty());
    }

    #[test]
    fn collinear_variables_are_reported_as_collinear() {
        let mut units = Vec::new();
        for index in 1..=40 {
            let x = index as f64;
            let values = [("a", x), ("b", 2.0 * x)];
            units.push(unit(index, index % 3 != 0 || index > 30, None, &values));
        }
        let a = table(&[("name", text("a")), ("value", text("a"))]);
        let b = table(&[("name", text("b")), ("value", text("b"))]);
        let finding = run(&analysis(vec![a, b], &[]), &units);
        assert_eq!(
            finding.evidence(),
            &Evidence::Unavailable(COLLINEAR.to_owned())
        );
        assert!(finding.parts().is_empty());
    }

    #[test]
    fn a_variable_of_a_tiny_spread_is_read_per_standard_deviation() {
        let mut units = Vec::new();
        for index in 1..=60 {
            let values = [("tiny", index as f64 * 1e-9)];
            units.push(unit(index, index % 3 != 0 || index > 40, None, &values));
        }
        let tiny = table(&[("name", text("tiny")), ("value", text("tiny"))]);
        let finding = run(&analysis(vec![tiny], &[]), &units);
        let too_large = Quantity::Missing(TOO_LARGE.to_owned());
        assert_eq!(figure(&finding, "tiny", "odds ratio"), &too_large);
        assert_eq!(figure(&finding, "tiny", "odds ratio interval"), &too_large);
        let per_sd = scalar_of(figure(
            &finding,
            "tiny",
            "odds ratio per standard deviation",
        ));
        assert!(per_sd.is_finite() && per_sd > 1.0, "{per_sd}");
        let p = scalar_of(figure(&finding, "tiny", "p value"));
        assert!((0.0..=1.0).contains(&p));
    }

    #[test]
    fn the_odds_ratio_per_standard_deviation_is_the_ratio_per_unit_to_the_spread() {
        let units = table_units(30, 10, 20, 25);
        let finding = run(&analysis(vec![indicator()], &[]), &units);
        let per_unit = scalar_of(figure(&finding, "integration", "odds ratio"));
        let per_sd = scalar_of(figure(
            &finding,
            "integration",
            "odds ratio per standard deviation",
        ));
        // 40 of the 85 units have the integration workflow.
        let share: f64 = 40.0 / 85.0;
        let spread = (share * (1.0 - share)).sqrt();
        assert!(close(per_sd, per_unit.powf(spread)), "{per_sd}");
    }

    #[test]
    fn below_the_size_rule_the_figures_are_given_and_nothing_is_concluded() {
        let units = table_units(30, 10, 20, 25);
        let per_variable = [("per_variable", Param::Number(40.0))];
        let finding = run(&analysis(vec![indicator()], &per_variable), &units);
        let too_few = Evidence::TooFew { have: 35, need: 40 };
        assert_eq!(finding.evidence(), &too_few);
        assert_eq!(finding.parts().len(), 1);
        assert_eq!(finding.conclusion(), None);
    }

    #[test]
    fn units_missing_a_variable_are_counted_and_a_constant_variable_is_named() {
        let mut units = table_units(30, 10, 20, 25);
        for unit in &mut units {
            unit.values.insert(ValueName::new("cost").unwrap(), 1.0);
        }
        for index in 0..5 {
            units.push(unit(100 + index, index < 3, None, &[("cost", 1.0)]));
        }
        let cost = table(&[("name", text("cost")), ("value", text("cost"))]);
        let finding = run(&analysis(vec![indicator(), cost], &[]), &units);
        assert_eq!(top(&finding, "units"), Quantity::Count(90));
        assert_eq!(top(&finding, "units fitted"), Quantity::Count(85));
        let missing = top(&finding, "units left out missing a variable");
        assert_eq!(missing, Quantity::Count(5));
        let constant = top(&finding, "variables left out with one value");
        assert_eq!(constant, Quantity::Text("cost".to_owned()));
        let headings: Vec<&str> = finding.parts().iter().map(|p| p.heading.as_str()).collect();
        assert_eq!(headings, ["integration"]);
    }

    #[test]
    fn one_kind_of_result_or_no_usable_variable_is_unavailable() {
        let all_good: Vec<FactorUnit> = (0..30)
            .map(|index| unit(index, true, Some("unit"), &[]))
            .collect();
        let finding = run(&analysis(vec![indicator()], &[]), &all_good);
        assert!(matches!(finding.evidence(), Evidence::Unavailable(_)));
        let one_workflow: Vec<FactorUnit> = (0..30)
            .map(|index| unit(index, index % 3 == 1, Some("unit"), &[]))
            .collect();
        let finding = run(&analysis(vec![indicator()], &[]), &one_workflow);
        assert!(matches!(
            finding.evidence(),
            Evidence::Unavailable(reason) if reason.starts_with("no usable variable")
        ));
    }

    #[test]
    fn the_parameters_are_checked() {
        let named = |name: &str| table(&[("name", text(name)), ("value", text("cost"))]);
        let four = vec![named("a"), named("b"), named("c"), named("d")];
        assert!(matches!(
            build_method(NAME, given(four)),
            Err(ParamError::Invalid { ref key, .. }) if key == "variables"
        ));
        let three = vec![named("a"), named("b"), named("c")];
        assert!(build_method(NAME, given(three)).is_ok());
        let twice = vec![indicator(), indicator()];
        assert!(build_method(NAME, given(twice)).is_err());
        let both = table(&[
            ("name", text("x")),
            ("value", text("cost")),
            ("condition", text("workflow")),
        ]);
        assert!(build_method(NAME, given(vec![both])).is_err());
        let neither = table(&[("name", text("x"))]);
        assert!(build_method(NAME, given(vec![neither])).is_err());
        // A derived key is one of those `DerivedKey` names; a misspelt one
        // is refused.
        let week = |key: &str| {
            table(&[
                ("name", text("w")),
                ("condition", text(key)),
                ("equals", text("2026-W50")),
            ])
        };
        assert!(build_method(NAME, given(vec![week("@week")])).is_ok());
        assert!(build_method(NAME, given(vec![week("@weeek")])).is_err());
        let typo = table(&[
            ("name", text("x")),
            ("value", text("cost")),
            ("scale", text("log")),
        ]);
        assert!(matches!(
            build_method(NAME, given(vec![typo])),
            Err(ParamError::UnknownKey { ref key, .. }) if key == "scale"
        ));
        assert!(matches!(
            build_method(NAME, BTreeMap::new()),
            Err(ParamError::Missing { ref key, .. }) if key == "variables"
        ));
    }
}
