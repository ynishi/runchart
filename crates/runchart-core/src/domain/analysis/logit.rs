//! Logistic regression of a rate on a few declared variables, with no
//! conclusion while the data is too small.
//!
//! ```text
//! units ──► a row of each variable (a value as it is, or its logarithm);
//!             │  a unit missing one is left out, counted (an indicator of a
//!             │  condition is by default 0 for a unit that does not record it)
//!             ▼  a variable with one value over the rows is left out, named
//!   does one variable separate the good units from the bad?
//!       yes ──► no fit: the variable, the side and the counts
//!             │
//!             ▼
//!   good (1) or bad (0) on a constant and the variables left
//!             │  Newton steps on the variables standardised, with step
//!             │  halving, until a step no longer moves a coefficient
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
//! # When there is a fit
//!
//! The likelihood has a maximum, and so the regression has coefficients,
//! unless the units are separated: some combination of the variables is at
//! or above a bound for every good unit and at or below it for every bad
//! one. Then the likelihood keeps rising as the coefficients grow without
//! end, and any figure would be an artefact of where the iterations stopped.
//! A unit far out on a long-tailed variable, with a fitted probability next
//! to 0 or 1, is not separation, and is fitted as long as the steps can be
//! computed (below).
//!
//! Separation is told from its definition, never from the size of a
//! coefficient or of a fitted probability:
//!
//! - one variable separates when every bad unit has it at most a bound and
//!   every good unit at least that bound, or the other way round. This is
//!   checked on the rows before the fit, it is exact, and the reason names
//!   the variable, the side and the counts (for a variable of two values,
//!   the value whose units are all good or all bad);
//! - the variables together separate completely when some coefficients put
//!   every good unit strictly on one side and every bad unit strictly on the
//!   other. Each step of the fit is checked for it: coefficients that do so
//!   are the proof.
//!
//! The fit works on each variable centred and divided by its standard
//! deviation over the units fitted, which leaves the odds ratios, intervals
//! and p values of the original scale unchanged once the coefficients are
//! divided back. It has converged when a Newton step would move no
//! standardised coefficient by more than `1e-10` times 1 plus its size. At
//! a maximum the step shrinks to nothing; under separation the gradient and
//! the curvature fall away together and the step stays a share of the
//! coefficient it adds to, so this test cannot pass where there is no
//! maximum.
//!
//! A fit gives no figure, and the reason says that it did not converge with
//! the variable whose coefficient had grown largest, when after 100 steps
//! the steps have not settled, when the information matrix loses its
//! curvature on the way, when a step halved 40 times still lowers the
//! likelihood, or when a step is not a finite number. The reason does not
//! say that the units are separated, since no proof of that was found. What
//! can lie behind it: variables that together separate the units except for
//! some on the bound, which has no proof here; a complete separation whose
//! proof the steps did not reach before the curvature was lost; or columns
//! so nearly collinear, or a column so stretched by one unit, that the
//! steps cannot be computed to the tolerance. With one variable fitted only
//! the last can be, since a variable that separates on its own is told
//! before the fit.
//!
//! An information matrix that is not positive definite at the first step,
//! where every coefficient is 0 and every unit weighs the same, means the
//! variables are collinear: one repeats another. That is a reason of its
//! own, `the variables are collinear: one repeats another`.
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
//!   `duration` included). With `transform = "log"` the variable is the
//!   natural logarithm of the value, with `transform = "log1p"` that of the
//!   value plus 1 (for a count that can be 0): for a long-tailed value,
//!   where one more of it means less the more there is. A unit whose value
//!   has no logarithm (0 or below for `log`, -1 or below for `log1p`) is
//!   left out and counted with the units missing a variable. The part of
//!   the variable is headed `<name> (log)` or `<name> (log1p)`, and its odds
//!   ratio is per 1 of the logarithm: per a factor of e (about 2.72) of the
//!   value, or of the value plus 1 for `log1p`. A reason that names a bound
//!   of the variable gives it as a value, not as a logarithm;
//! - `condition = "<key>"` with `map = { <text> = <number>, .. }`: the
//!   condition turned into a number; a text not in the map leaves the unit
//!   out;
//! - `condition = "<key>"` with `equals = "<text>"`: 1 when the condition
//!   has this text, 0 otherwise. A unit that does not record the condition
//!   is not of this text and counts as 0 too, and a note says how many such
//!   units there are; with `absent = "left out"` such a unit is left out
//!   instead and counted with the units missing a variable (`absent =
//!   "other"` is the default written out). Leave them out when a unit
//!   without the condition is one whose kind is not known, not one of
//!   another kind.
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
//! - only one kind of result, no usable variable, collinear variables,
//!   separated units, or a fit that did not converge gives an unavailable
//!   finding with the reason and no figure;
//! - a reason says `separation` only with its proof: one variable with its
//!   bound, or coefficients that part every good unit from every bad one;
//! - a fit that converged is reported, whatever its fitted probabilities;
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

/// A fit has converged when a Newton step would move no standardised
/// coefficient by more than this times 1 plus the size of the coefficient.
const TOLERANCE: f64 = 1e-10;

/// The reason given when the variables are collinear.
const COLLINEAR: &str = "the variables are collinear: one repeats another";

/// The reason given when the variables together part every good unit from
/// every bad one.
const SEPARATED: &str = "separation: the variables together put every good unit on one side and every bad unit on the other, so the likelihood has no maximum and there is no fit to report";

/// The reason of a figure per raw unit that is too large to hold.
const TOO_LARGE: &str = "too large to print per unit: read the figure per standard deviation";

/// Logistic regression of a rate on declared variables.
pub const LOGIT: Method = Method::new(
    NAME,
    "logistic regression on a few variables: odds ratios, 95% intervals, p values",
    Shape::Factors,
    build,
);

/// What is done to a measured value before it is a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Transform {
    /// Nothing: the value as it is.
    Identity,
    /// The natural logarithm of the value.
    Log,
    /// The natural logarithm of the value plus 1.
    Log1p,
}

impl Transform {
    /// The transform of the name the parameters give it.
    fn named(name: &str) -> Option<Self> {
        match name {
            "log" => Some(Self::Log),
            "log1p" => Some(Self::Log1p),
            _ => None,
        }
    }

    /// The value transformed; `None` when it has no logarithm.
    fn of(self, value: f64) -> Option<f64> {
        match self {
            Self::Identity => Some(value),
            Self::Log => (value > 0.0).then(|| value.ln()),
            Self::Log1p => (value > -1.0).then(|| value.ln_1p()),
        }
    }

    /// The value a transformed number came from, to nine significant
    /// figures: the exponential gives `10.000000000000002` back for the
    /// logarithm of 10, and a reader is shown `10`.
    fn back(self, number: f64) -> f64 {
        let value = match self {
            Self::Identity => return number,
            Self::Log => number.exp(),
            Self::Log1p => number.exp_m1(),
        };
        format!("{value:.8e}").parse().unwrap_or(value)
    }

    /// What the heading of the variable says after its name.
    fn mark(self) -> &'static str {
        match self {
            Self::Identity => "",
            Self::Log => " (log)",
            Self::Log1p => " (log1p)",
        }
    }
}

/// Where the number of a variable comes from.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    /// A measured value of the unit, as it is or transformed.
    Value(ValueName, Transform),
    /// A condition, turned into a number by a map.
    Map {
        condition: ConditionKey,
        map: BTreeMap<String, f64>,
    },
    /// A condition: 1 when it has the text, 0 otherwise.
    Equals {
        condition: ConditionKey,
        equals: String,
        absent: Absent,
    },
}

/// What an indicator is for a unit that does not record its condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Absent {
    /// 0: the unit is not of the text, as a unit of another text is not.
    Other,
    /// Nothing: the unit is left out as one missing the variable.
    LeftOut,
}

impl Absent {
    /// The texts the parameters take, as an error names them.
    const EXPECTED: &'static str = "\"other\" or \"left out\"";

    /// The choice of the text the parameters give it.
    fn named(name: &str) -> Option<Self> {
        match name {
            "other" => Some(Self::Other),
            "left out" => Some(Self::LeftOut),
            _ => None,
        }
    }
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
            Source::Value(name, transform) => {
                unit.values.get(name).and_then(|value| transform.of(*value))
            }
            Source::Map { condition, map } => unit
                .conditions
                .get(condition)
                .and_then(|text| map.get(text))
                .copied(),
            Source::Equals {
                condition,
                equals,
                absent,
            } => match (unit.conditions.get(condition), absent) {
                (Some(text), _) => Some(if text == equals { 1.0 } else { 0.0 }),
                (None, Absent::Other) => Some(0.0),
                (None, Absent::LeftOut) => None,
            },
        };
        number.filter(|number| number.is_finite())
    }

    /// The note on the units that count as 0 for this indicator because they
    /// do not record its condition; `None` when the variable is no such
    /// indicator or every unit of `units` records the condition.
    fn absent_note<'a>(&self, units: impl Iterator<Item = &'a FactorUnit>) -> Option<String> {
        let Source::Equals {
            condition,
            equals,
            absent: Absent::Other,
        } = &self.source
        else {
            return None;
        };
        let count = units
            .filter(|unit| !unit.conditions.contains_key(condition))
            .count();
        (count > 0).then(|| {
            format!(
                "{}: {count} of the units fitted do not record {condition} and count as other than {equals}; absent = \"left out\" in the variable leaves them out",
                self.name
            )
        })
    }

    /// The name the output gives the variable: its name, and for a
    /// transformed value the transform.
    fn label(&self) -> String {
        match &self.source {
            Source::Value(_, transform) => format!("{}{}", self.name, transform.mark()),
            Source::Map { .. } | Source::Equals { .. } => self.name.clone(),
        }
    }

    /// A number of the variable as a reader knows it: for a transformed
    /// value the value it came from, otherwise the number.
    fn shown(&self, number: f64) -> f64 {
        match &self.source {
            Source::Value(_, transform) => transform.back(number),
            Source::Map { .. } | Source::Equals { .. } => number,
        }
    }

    /// The units that have this number of the variable, in words: for an
    /// indicator the condition it stands for, for a map the texts of the
    /// condition it gives this number, for a value the name and the value.
    fn level(&self, number: f64) -> String {
        match &self.source {
            Source::Equals {
                condition, equals, ..
            } if number == 1.0 => {
                format!("{condition} = {equals}")
            }
            Source::Equals {
                condition, equals, ..
            } => format!("{condition} other than {equals}"),
            Source::Map { condition, map } => {
                let texts: Vec<&str> = map
                    .iter()
                    .filter(|(_, mapped)| **mapped == number)
                    .map(|(text, _)| text.as_str())
                    .collect();
                format!("{condition} = {}", texts.join(" or "))
            }
            Source::Value(..) => format!("{} = {}", self.name, self.shown(number)),
        }
    }

    /// The reason there is no fit when this variable alone separates the
    /// good units from the bad: every bad unit has it at most a bound and
    /// every good unit at least that bound, or the other way round. `None`
    /// when it does not. `values` are the numbers of the variable over the
    /// units fitted and `outcomes` their results (1 good, 0 bad), with both
    /// kinds present and the variable not constant.
    fn separation(&self, values: &[f64], outcomes: &[f64]) -> Option<String> {
        let of = |good: bool| {
            values
                .iter()
                .zip(outcomes)
                .filter(move |(_, outcome)| (**outcome > 0.5) == good)
                .map(|(value, _)| *value)
        };
        let lowest = |good: bool| of(good).fold(f64::INFINITY, f64::min);
        let highest = |good: bool| of(good).fold(f64::NEG_INFINITY, f64::max);
        let (good, bad) = (of(true).count(), of(false).count());
        // Which kind lies above the other, if either does.
        let (above, below) = if highest(false) <= lowest(true) {
            (true, false)
        } else if highest(true) <= lowest(false) {
            (false, true)
        } else {
            return None;
        };
        let kind = |good: bool| if good { "good" } else { "bad" };
        let low = values.iter().copied().fold(f64::INFINITY, f64::min);
        let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let two_values = values.iter().all(|value| *value == low || *value == high);
        let label = self.label();
        let what = if two_values {
            // One of the two values has units of one kind only: the high
            // one when no unit of the kind below is there, else the low one.
            let (pure, pure_kind) = if highest(below) < high {
                (high, above)
            } else {
                (low, below)
            };
            let count = values.iter().filter(|value| **value == pure).count();
            format!(
                "all {count} units with {} are {}",
                self.level(pure),
                kind(pure_kind)
            )
        } else {
            format!(
                "every {} unit has {} at most {} and every {} unit at least {}",
                kind(below),
                self.name,
                self.shown(highest(below)),
                kind(above),
                self.shown(lowest(above))
            )
        };
        Some(format!(
            "separation by {label}: {what} ({good} good and {bad} bad units fitted), so the likelihood has no maximum and there is no fit to report"
        ))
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
    let transform = match table.text("transform")? {
        None => Transform::Identity,
        Some(_) if value.is_none() => {
            return Err(table.invalid("transform", "a transform only of a value"));
        }
        Some(named) => Transform::named(&named)
            .ok_or_else(|| table.invalid("transform", "\"log\" or \"log1p\""))?,
    };
    let source = match (value, condition) {
        (Some(value), None) => {
            let refused = table.invalid("value", "a value name");
            Source::Value(ValueName::new(value).map_err(|_| refused)?, transform)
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
            let absent = match table.text("absent")? {
                None => Absent::Other,
                Some(_) if equals.is_none() => {
                    return Err(table.invalid("absent", "absent only with equals"));
                }
                Some(named) => Absent::named(&named)
                    .ok_or_else(|| table.invalid("absent", Absent::EXPECTED))?,
            };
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
                (None, Some(equals)) => Source::Equals {
                    condition,
                    equals,
                    absent,
                },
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
#[derive(Debug, Clone, Copy, PartialEq)]
enum FitError {
    /// The variables are collinear: the information matrix is not positive
    /// definite at the first step, where every unit weighs the same.
    Collinear,
    /// The variables together separate the units completely: coefficients
    /// were found that put every good unit strictly on one side and every
    /// bad unit strictly on the other.
    Separated,
    /// The fit did not converge, and no proof of separation was found.
    NotConverged {
        /// The column whose standardised coefficient was the largest in
        /// size when the fit stopped; `None` when there was none to name.
        column: Option<usize>,
        /// That coefficient, per standard deviation of the column.
        reached: f64,
    },
}

/// The fit that stopped at these standardised coefficients (the constant
/// first) without converging.
fn not_converged(coefficients: &[f64]) -> FitError {
    let largest = coefficients
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(_, coefficient)| coefficient.is_finite())
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    FitError::NotConverged {
        column: largest.map(|(index, _)| index - 1),
        reached: largest.map_or(0.0, |(_, coefficient)| *coefficient),
    }
}

/// Whether the coefficients put every good row strictly on the positive
/// side and every bad row strictly on the negative side: the proof that the
/// rows are completely separated.
fn separates(design: &[Vec<f64>], outcomes: &[f64], coefficients: &[f64]) -> bool {
    design.iter().zip(outcomes).all(|(row, outcome)| {
        let side = dot(row, coefficients);
        if *outcome > 0.5 {
            side > 0.0
        } else {
            side < 0.0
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
/// [`FitError::Separated`] when a step of the fit parts every good row from
/// every bad one; [`FitError::NotConverged`] when the steps do not shrink to
/// nothing (see the module doc), and also when a column has one value or
/// the rows are not all of one length, which the caller rules out.
fn fit(rows: &[Vec<f64>], outcomes: &[f64]) -> Result<Fit, FitError> {
    // Nothing to name: the rows are not ones a fit can start from.
    const NO_START: FitError = FitError::NotConverged {
        column: None,
        reached: 0.0,
    };
    let columns = rows.first().ok_or(NO_START)?.len();
    if columns == 0 || outcomes.len() != rows.len() {
        return Err(NO_START);
    }
    let mut centres = Vec::with_capacity(columns);
    let mut scales = Vec::with_capacity(columns);
    for column in 0..columns {
        let (centre, scale) = standardise(rows, column).ok_or(NO_START)?;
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
    let mut converged = None;
    for iteration in 0..MOST_ITERATIONS {
        let terms = newton_terms(&design, outcomes, &coefficients);
        let (gradient, information) = terms.ok_or_else(|| not_converged(&coefficients))?;
        let factor = match cholesky(&information) {
            Some(factor) => factor,
            // At the first step every coefficient is 0 and every row weighs
            // the same: no curvature there is a column repeating the others.
            None if iteration == 0 => return Err(FitError::Collinear),
            // Later, the curvature was lost as the coefficients grew.
            None => return Err(not_converged(&coefficients)),
        };
        let step = solve(&factor, &gradient).ok_or_else(|| not_converged(&coefficients))?;
        // Converged when the full Newton step would move no coefficient:
        // the gradient is 0 as measured by the curvature. A small gradient
        // alone says nothing, since under separation the curvature is as
        // small; nor does a step that only shrank by halving.
        // The step is measured against the size of the coefficient it
        // moves: a far-out unit stretches the scale of its column, and the
        // coefficient and the rounding of its step grow with that scale.
        // Under separation the step stays a fixed share of a coefficient
        // that grows by it, far above the tolerance.
        if step.iter().any(|change| !change.is_finite()) {
            return Err(not_converged(&coefficients));
        }
        let settled = step
            .iter()
            .zip(&coefficients)
            .all(|(change, coefficient)| change.abs() <= TOLERANCE * (1.0 + coefficient.abs()));
        if settled {
            converged = Some(factor);
            break;
        }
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
        let (next, next_likelihood) = accepted.ok_or_else(|| not_converged(&coefficients))?;
        coefficients = next;
        likelihood = next_likelihood;
        if coefficients
            .iter()
            .any(|coefficient| !coefficient.is_finite())
        {
            return Err(not_converged(&coefficients));
        }
        if separates(&design, outcomes, &coefficients) {
            return Err(FitError::Separated);
        }
    }
    let stopped = not_converged(&coefficients);
    let factor = converged.ok_or(stopped)?;

    let mut original = vec![0.0; columns + 1];
    let mut errors = Vec::with_capacity(columns);
    let mut constant = *coefficients.first().ok_or(stopped)?;
    for column in 0..columns {
        let index = column + 1;
        let mut unit = vec![0.0; columns + 1];
        *unit.get_mut(index).ok_or(stopped)? = 1.0;
        let variance = *solve(&factor, &unit)
            .ok_or(stopped)?
            .get(index)
            .ok_or(stopped)?;
        if variance <= 0.0 || !variance.is_finite() {
            return Err(stopped);
        }
        let scale = *scales.get(column).ok_or(stopped)?;
        let coefficient = *coefficients.get(index).ok_or(stopped)? / scale;
        constant -= coefficient * *centres.get(column).ok_or(stopped)?;
        *original.get_mut(index).ok_or(stopped)? = coefficient;
        errors.push(variance.sqrt() / scale);
    }
    *original.first_mut().ok_or(stopped)? = constant;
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
        // The note on the units an indicator counts as 0 goes with every
        // finding, also one with a reason and no figures: the reason of a
        // separation counts those units among `other than`, and a condition
        // no unit records leaves a variable of one value.
        let mut finding = self.finding(input);
        let fitted = || {
            let has_all = |unit: &&FactorUnit| self.variables.iter().all(|v| v.of(unit).is_some());
            input.units.iter().filter(has_all)
        };
        for variable in &self.variables {
            if let Some(note) = variable.absent_note(fitted()) {
                finding = finding.note(note);
            }
        }
        finding
    }
}

impl Logit {
    /// The finding without the notes on the units that do not record the
    /// condition of an indicator.
    fn finding(&self, input: &FactorInput<'_>) -> Finding {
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
                one_value.push(variable.label());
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
        // A variable that separates the units on its own: told before the
        // fit, from the rows, with the variable and the counts.
        for (column, index) in kept.iter().enumerate() {
            let values: Vec<f64> = design
                .iter()
                .filter_map(|row| row.get(column).copied())
                .collect();
            let separation = self
                .variables
                .get(*index)
                .and_then(|variable| variable.separation(&values, &outcomes));
            if let Some(reason) = separation {
                return Finding::unavailable(NAME, reason);
            }
        }
        let result = match fit(&design, &outcomes) {
            Ok(result) => result,
            Err(FitError::Collinear) => return Finding::unavailable(NAME, COLLINEAR),
            Err(FitError::Separated) => return Finding::unavailable(NAME, SEPARATED),
            Err(FitError::NotConverged { column, reached }) => {
                let named = column
                    .and_then(|column| kept.get(column))
                    .and_then(|index| self.variables.get(*index));
                let largest = named.map_or_else(String::new, |variable| {
                    format!(
                        ": the largest coefficient, of {}, had reached {reached:.1} per standard deviation",
                        variable.label()
                    )
                });
                // With one variable, and no separation by it, the
                // likelihood has its maximum: only the arithmetic can fail.
                let behind = if kept.len() > 1 {
                    "; a combination of the variables may, or the variables are too nearly collinear or too stretched by a few units for the steps to be computed"
                } else {
                    ", so the likelihood has a maximum: the variable is too stretched by a few units for the steps to be computed (a transform of the value may help)"
                };
                let why = format!(
                    "the fit did not converge{largest}. No variable separates the good units from the bad on its own{behind}"
                );
                return Finding::unavailable(NAME, why);
            }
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
            let label = variable.label();
            let (part, excludes_one) = variable_part(&label, slope, z);
            if excludes_one {
                found.push(label);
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

    fn indicator_leaving_out() -> Param {
        table(&[
            ("name", text("integration")),
            ("condition", text("workflow")),
            ("equals", text("integration")),
            ("absent", text("left out")),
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
    fn a_variable_that_separates_the_units_is_named_with_its_bound_and_counts() {
        let reason = |finding: &Finding| match finding.evidence() {
            Evidence::Unavailable(reason) => reason.clone(),
            other => panic!("{other:?}"),
        };
        // Every unit of size 11 or more is good, every other bad.
        let mut units = Vec::new();
        for size in 1..=20 {
            units.push(unit(size, size > 10, None, &[("size", size as f64)]));
        }
        let size = table(&[("name", text("size")), ("value", text("size"))]);
        let finding = run(&analysis(vec![size.clone()], &[]), &units);
        assert_eq!(
            reason(&finding),
            "separation by size: every bad unit has size at most 10 and every good unit at least 11 (10 good and 10 bad units fitted), so the likelihood has no maximum and there is no fit to report"
        );
        assert!(finding.figures().is_empty());
        assert!(finding.parts().is_empty());
        // As a logarithm the bounds are given as sizes, not as logarithms.
        let log = table(&[
            ("name", text("size")),
            ("value", text("size")),
            ("transform", text("log")),
        ]);
        let finding = run(&analysis(vec![log], &[]), &units);
        assert!(
            reason(&finding).starts_with(
                "separation by size (log): every bad unit has size at most 10 and every good unit at least 11 ("
            ),
            "{}",
            reason(&finding)
        );
        // The two kinds meet at one size: still no maximum.
        units.push(unit(21, true, None, &[("size", 10.0)]));
        let finding = run(&analysis(vec![size], &[]), &units);
        assert!(
            reason(&finding).starts_with(
                "separation by size: every bad unit has size at most 10 and every good unit at least 10 (11 good and 10 bad"
            ),
            "{}",
            reason(&finding)
        );
        // A workflow with no bad unit: the level is named with its count,
        // whichever side it is on.
        let no_bad = table_units(30, 0, 20, 25);
        let finding = run(&analysis(vec![indicator()], &[]), &no_bad);
        assert!(
            reason(&finding).starts_with(
                "separation by integration: all 30 units with workflow = integration are good (50 good and 25 bad"
            ),
            "{}",
            reason(&finding)
        );
        let no_good = table_units(30, 10, 0, 25);
        let finding = run(&analysis(vec![indicator()], &[]), &no_good);
        assert!(
            reason(&finding).starts_with(
                "separation by integration: all 25 units with workflow other than integration are bad (30 good and 35 bad"
            ),
            "{}",
            reason(&finding)
        );
        // A condition mapped to numbers names the text of the level.
        let mapped = table(&[
            ("name", text("integration")),
            ("condition", text("workflow")),
            (
                "map",
                table(&[
                    ("unit", Param::Number(0.0)),
                    ("integration", Param::Number(1.0)),
                ]),
            ),
        ]);
        let finding = run(&analysis(vec![mapped.clone()], &[]), &no_bad);
        assert!(
            reason(&finding).starts_with(
                "separation by integration: all 30 units with workflow = integration are good ("
            ),
            "{}",
            reason(&finding)
        );
        let finding = run(&analysis(vec![mapped], &[]), &no_good);
        assert!(
            reason(&finding).starts_with(
                "separation by integration: all 25 units with workflow = unit are bad ("
            ),
            "{}",
            reason(&finding)
        );
        // Both kinds on both sides: no separation, a fit.
        let fitted = run(
            &analysis(vec![indicator()], &[]),
            &table_units(30, 1, 20, 25),
        );
        assert_eq!(fitted.parts().len(), 1);
    }

    /// The rows `(x1, x2)` of a grid from -2 to 2, good when their sum is
    /// above 0 and bad when it is below; the rows whose sum is 0 are given
    /// once good and once bad when `on_the_bound`, and left out otherwise.
    /// Neither column separates the rows; their sum does.
    fn grid(on_the_bound: bool) -> (Vec<Vec<f64>>, Vec<f64>) {
        let mut rows = Vec::new();
        let mut outcomes = Vec::new();
        for x1 in -2..=2 {
            for x2 in -2..=2 {
                let row = vec![f64::from(x1), f64::from(x2)];
                match (x1 + x2).cmp(&0) {
                    std::cmp::Ordering::Greater => {
                        rows.push(row);
                        outcomes.push(1.0);
                    }
                    std::cmp::Ordering::Less => {
                        rows.push(row);
                        outcomes.push(0.0);
                    }
                    std::cmp::Ordering::Equal if on_the_bound => {
                        rows.push(row.clone());
                        outcomes.push(1.0);
                        rows.push(row);
                        outcomes.push(0.0);
                    }
                    std::cmp::Ordering::Equal => {}
                }
            }
        }
        (rows, outcomes)
    }

    #[test]
    fn variables_that_separate_together_are_told_from_a_fit_that_did_not_converge() {
        // Completely: some coefficients part every good row from every bad.
        let (rows, outcomes) = grid(false);
        assert_eq!(fit(&rows, &outcomes), Err(FitError::Separated));
        // With rows of both kinds on the bound there is no such proof, and
        // no maximum either: the steps never shrink, and the fit says that
        // it did not converge, with the column that grew.
        let (rows, outcomes) = grid(true);
        match fit(&rows, &outcomes) {
            Err(FitError::NotConverged {
                column: Some(_),
                reached,
            }) => assert!(reached > 5.0, "{reached}"),
            other => panic!("{other:?}"),
        }
        // Through the method, each has its own reason, and only the first
        // says separation.
        let through = |on_the_bound: bool| {
            let (rows, outcomes) = grid(on_the_bound);
            let units: Vec<FactorUnit> = rows
                .iter()
                .zip(&outcomes)
                .enumerate()
                .map(|(index, (row, outcome))| {
                    let values = [("a", row[0]), ("b", row[1])];
                    unit(index, *outcome > 0.5, None, &values)
                })
                .collect();
            let a = table(&[("name", text("a")), ("value", text("a"))]);
            let b = table(&[("name", text("b")), ("value", text("b"))]);
            match run(&analysis(vec![a, b], &[]), &units).evidence() {
                Evidence::Unavailable(reason) => reason.clone(),
                other => panic!("{other:?}"),
            }
        };
        assert_eq!(through(false), SEPARATED);
        let stopped = through(true);
        assert!(
            stopped.starts_with("the fit did not converge: the largest coefficient, of "),
            "{stopped}"
        );
        assert!(
            stopped.contains("No variable separates the good units from the bad on its own; a combination of the variables may"),
            "{stopped}"
        );
        assert!(!stopped.contains("separation"), "{stopped}");
    }

    #[test]
    fn a_unit_far_out_on_a_long_tail_is_fitted_and_not_called_separation() {
        // Counts 1 to 20, ten units each, more of them good the larger the
        // count, and one good unit at 5000. No count separates the kinds.
        let mut rows = Vec::new();
        let mut outcomes = Vec::new();
        for count in 1..=20 {
            for unit in 0..10 {
                rows.push(vec![f64::from(count)]);
                outcomes.push(if unit < count / 2 { 1.0 } else { 0.0 });
            }
        }
        let without = fit(&rows, &outcomes).unwrap();
        rows.push(vec![5000.0]);
        outcomes.push(1.0);
        let with = fit(&rows, &outcomes).unwrap();
        // Its fitted probability is 1 to within any tolerance, and it moves
        // the slope of the others by next to nothing.
        let far = sigmoid(with.coefficients[0] + with.coefficients[1] * 5000.0);
        assert!(far > 1.0 - 1e-10, "{far}");
        let (slope, before) = (with.coefficients[1], without.coefficients[1]);
        assert!(
            slope > 0.0 && (slope - before).abs() < 1e-6 * before,
            "{slope} {before}"
        );
        // Two hundred times further out, the column is stretched as much
        // again and the fit is the same: the steps are measured against the
        // coefficient they move.
        let mut further = rows.clone();
        let last = further.len() - 1;
        further[last] = vec![1e6];
        let further = fit(&further, &outcomes).unwrap();
        let slope = further.coefficients[1];
        assert!((slope - before).abs() < 1e-6 * before, "{slope} {before}");
        // The logarithm of the count fits too, through the method.
        let units: Vec<FactorUnit> = rows
            .iter()
            .zip(&outcomes)
            .enumerate()
            .map(|(index, (row, outcome))| unit(index, *outcome > 0.5, None, &[("calls", row[0])]))
            .collect();
        let log = table(&[
            ("name", text("calls")),
            ("value", text("calls")),
            ("transform", text("log1p")),
        ]);
        let finding = run(&analysis(vec![log], &[]), &units);
        assert_eq!(finding.evidence(), &Evidence::Enough);
        let ratio = scalar_of(figure(&finding, "calls (log1p)", "odds ratio"));
        assert!(ratio > 1.0, "{ratio}");
    }

    #[test]
    fn a_transform_is_the_logarithm_of_the_value_and_leaves_out_what_has_none() {
        assert_eq!(Transform::Log.of(1.0), Some(0.0));
        assert_eq!(Transform::Log.of(0.0), None);
        assert_eq!(Transform::Log.of(-1.0), None);
        assert_eq!(Transform::Log1p.of(0.0), Some(0.0));
        assert_eq!(Transform::Log1p.of(-1.0), None);
        assert_eq!(Transform::Identity.of(-3.0), Some(-3.0));
        // A unit whose value has no logarithm is counted as left out.
        let mut units = Vec::new();
        for index in 0..40 {
            let calls = if index < 4 { 0.0 } else { index as f64 };
            units.push(unit(
                index,
                index % 3 == 0 || index > 30,
                None,
                &[("calls", calls)],
            ));
        }
        let log = table(&[
            ("name", text("calls")),
            ("value", text("calls")),
            ("transform", text("log")),
        ]);
        let finding = run(&analysis(vec![log], &[]), &units);
        assert_eq!(top(&finding, "units fitted"), Quantity::Count(36));
        let missing = top(&finding, "units left out missing a variable");
        assert_eq!(missing, Quantity::Count(4));
        let headings: Vec<&str> = finding.parts().iter().map(|p| p.heading.as_str()).collect();
        assert_eq!(headings, ["calls (log)"]);
        // The transform is one of the two, and only of a value.
        let odd = table(&[
            ("name", text("x")),
            ("value", text("calls")),
            ("transform", text("sqrt")),
        ]);
        assert!(matches!(
            build_method(NAME, given(vec![odd])),
            Err(ParamError::Invalid { ref key, .. }) if key == "transform"
        ));
        let of_a_condition = table(&[
            ("name", text("x")),
            ("condition", text("workflow")),
            ("equals", text("unit")),
            ("transform", text("log")),
        ]);
        assert!(matches!(
            build_method(NAME, given(vec![of_a_condition])),
            Err(ParamError::Invalid { ref key, .. }) if key == "transform"
        ));
    }

    /// The inverse of a small matrix by Gauss-Jordan elimination with
    /// pivoting: a second way to it, apart from the Cholesky factor the fit
    /// uses.
    fn inverse(matrix: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let size = matrix.len();
        let mut work: Vec<Vec<f64>> = matrix
            .iter()
            .enumerate()
            .map(|(row, cells)| {
                let identity = (0..size).map(|column| if column == row { 1.0 } else { 0.0 });
                cells.iter().copied().chain(identity).collect()
            })
            .collect();
        for column in 0..size {
            let pivot = (column..size)
                .max_by(|a, b| work[*a][column].abs().total_cmp(&work[*b][column].abs()))
                .unwrap();
            work.swap(column, pivot);
            let divisor = work[column][column];
            for cell in &mut work[column] {
                *cell /= divisor;
            }
            let pivot_row = work[column].clone();
            for (row, cells) in work.iter_mut().enumerate() {
                if row != column {
                    let factor = cells[column];
                    for (cell, pivot_cell) in cells.iter_mut().zip(&pivot_row) {
                        *cell -= factor * pivot_cell;
                    }
                }
            }
        }
        work.into_iter()
            .map(|cells| cells[size..].to_vec())
            .collect()
    }

    /// Three hundred rows of three variables of different scales, with
    /// results drawn from a logistic model of them.
    fn drawn() -> (Vec<Vec<f64>>, Vec<f64>) {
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
        (rows, outcomes)
    }

    #[test]
    fn the_standard_errors_are_the_roots_of_the_inverse_information() {
        // On the original scale, at the fit: the information is X'WX with
        // W = p (1 - p), and the variance of a coefficient is the entry of
        // its inverse on the diagonal.
        let (rows, outcomes) = drawn();
        let result = fit(&rows, &outcomes).unwrap();
        let mut information = vec![vec![0.0_f64; 4]; 4];
        for row in &rows {
            let full: Vec<f64> = std::iter::once(1.0).chain(row.iter().copied()).collect();
            let p = sigmoid(dot(&full, &result.coefficients));
            for (r, x_r) in full.iter().enumerate() {
                for (c, x_c) in full.iter().enumerate() {
                    information[r][c] += p * (1.0 - p) * x_r * x_c;
                }
            }
        }
        let covariance = inverse(&information);
        for (column, error) in result.errors.iter().enumerate() {
            let expected = covariance[column + 1][column + 1].sqrt();
            assert!(close(*error, expected), "{column}: {error} {expected}");
        }
    }

    #[test]
    fn the_unit_of_a_variable_changes_its_coefficient_and_nothing_else() {
        // The second variable in a unit a thousand times smaller: its
        // coefficient and its error are a thousandth, so its z, its p value
        // and whether its interval holds 1 are the same; the others and the
        // constant do not move.
        let (rows, outcomes) = drawn();
        let scaled: Vec<Vec<f64>> = rows
            .iter()
            .map(|row| vec![row[0], row[1] * 1000.0, row[2] + 50.0])
            .collect();
        let plain = fit(&rows, &outcomes).unwrap();
        let other = fit(&scaled, &outcomes).unwrap();
        assert!(close(other.coefficients[2] * 1000.0, plain.coefficients[2]));
        assert!(close(other.errors[1] * 1000.0, plain.errors[1]));
        for column in [0, 2] {
            assert!(close(
                other.coefficients[column + 1],
                plain.coefficients[column + 1]
            ));
            assert!(close(other.errors[column], plain.errors[column]));
        }
        // The third variable moved by 50: only the constant takes it up.
        let shifted = plain.coefficients[0] - 50.0 * plain.coefficients[3];
        assert!(
            close(other.coefficients[0], shifted),
            "{}",
            other.coefficients[0]
        );
    }

    #[test]
    fn the_fit_is_at_the_maximum_of_the_likelihood() {
        // No coefficient moved either way by a little gives a likelihood as
        // high: the fit is the maximum, not a point where the steps stopped.
        let (rows, outcomes) = drawn();
        let result = fit(&rows, &outcomes).unwrap();
        let design: Vec<Vec<f64>> = rows
            .iter()
            .map(|row| std::iter::once(1.0).chain(row.iter().copied()).collect())
            .collect();
        let best = log_likelihood(&design, &outcomes, &result.coefficients);
        for index in 0..4 {
            for change in [-1e-3, 1e-3] {
                let mut moved = result.coefficients.clone();
                moved[index] += change;
                let there = log_likelihood(&design, &outcomes, &moved);
                assert!(there < best, "{index} {change}: {there} {best}");
            }
        }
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
        let finding = run(&analysis(vec![indicator_leaving_out(), cost], &[]), &units);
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
    fn an_indicator_is_0_for_a_unit_that_does_not_record_its_condition() {
        // 30 good and 10 bad with the text, 12 good and 15 bad with another
        // text, 4 good and 14 bad that record no workflow.
        let mut units = table_units(30, 10, 12, 15);
        for index in 0..18 {
            units.push(unit(100 + index, index < 4, None, &[]));
        }
        // By default the units without the condition are with those of
        // another text: the table is 30, 10 against 16, 29.
        let finding = run(&analysis(vec![indicator()], &[]), &units);
        assert_eq!(top(&finding, "units fitted"), Quantity::Count(85));
        let missing = top(&finding, "units left out missing a variable");
        assert_eq!(missing, Quantity::Count(0));
        let odds = scalar_of(figure(&finding, "integration", "odds ratio"));
        assert!(close(odds, 30.0 * 29.0 / (10.0 * 16.0)), "{odds}");
        let note = "integration: 18 of the units fitted do not record workflow and count as other than integration; absent = \"left out\" in the variable leaves them out";
        assert!(finding.notes().iter().any(|n| n == note), "{finding:?}");
        // `absent = "other"` is the default written out.
        let other = table(&[
            ("name", text("integration")),
            ("condition", text("workflow")),
            ("equals", text("integration")),
            ("absent", text("other")),
        ]);
        assert_eq!(run(&analysis(vec![other], &[]), &units), finding);
        // Left out, they are counted as missing the variable and the table
        // is 30, 10 against 12, 15, with no note on them.
        let finding = run(&analysis(vec![indicator_leaving_out()], &[]), &units);
        assert_eq!(top(&finding, "units fitted"), Quantity::Count(67));
        let missing = top(&finding, "units left out missing a variable");
        assert_eq!(missing, Quantity::Count(18));
        let odds = scalar_of(figure(&finding, "integration", "odds ratio"));
        assert!(close(odds, 30.0 * 15.0 / (10.0 * 12.0)), "{odds}");
        assert_eq!(finding.notes().len(), 1, "{finding:?}");
        // Every unit records the condition: no note on it.
        let finding = run(
            &analysis(vec![indicator()], &[]),
            &table_units(30, 10, 20, 25),
        );
        assert_eq!(finding.notes().len(), 1, "{finding:?}");
        // A finding with a reason and no figures carries the note too: here
        // the units without the condition are all the units that are not of
        // the text, and all of them are bad.
        let mut separated = table_units(30, 10, 0, 0);
        for index in 0..18 {
            separated.push(unit(100 + index, false, None, &[]));
        }
        let finding = run(&analysis(vec![indicator()], &[]), &separated);
        let reason =
            "separation by integration: all 18 units with workflow other than integration are bad";
        assert!(
            matches!(finding.evidence(), Evidence::Unavailable(why) if why.starts_with(reason)),
            "{finding:?}"
        );
        assert_eq!(finding.notes(), [note.to_owned()], "{finding:?}");
        // A condition no unit records: the variable has one value, and the
        // note says why.
        let misspelt = table(&[
            ("name", text("integration")),
            ("condition", text("workflw")),
            ("equals", text("integration")),
        ]);
        let finding = run(&analysis(vec![misspelt], &[]), &table_units(30, 10, 20, 25));
        assert!(
            matches!(finding.evidence(), Evidence::Unavailable(why) if why.starts_with("no usable variable")),
            "{finding:?}"
        );
        let all = "integration: 85 of the units fitted do not record workflw and count as other than integration; absent = \"left out\" in the variable leaves them out";
        assert_eq!(finding.notes(), [all.to_owned()], "{finding:?}");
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
        // `absent` is one of its two texts, and only of an indicator.
        let absent = |with: &[(&str, Param)], absent: &str| {
            let mut entries = vec![("name", text("x")), ("condition", text("workflow"))];
            entries.extend(with.iter().cloned());
            entries.push(("absent", text(absent)));
            build_method(NAME, given(vec![table(&entries)]))
        };
        let equals = [("equals", text("unit"))];
        assert!(absent(&equals, "left out").is_ok());
        assert!(matches!(
            absent(&equals, "zero"),
            Err(ParamError::Invalid { ref key, .. }) if key == "absent"
        ));
        let map = [("map", table(&[("unit", Param::Number(1.0))]))];
        assert!(matches!(
            absent(&map, "left out"),
            Err(ParamError::Invalid { ref key, .. }) if key == "absent"
        ));
        let of_a_value = table(&[
            ("name", text("x")),
            ("value", text("cost")),
            ("absent", text("left out")),
        ]);
        assert!(matches!(
            build_method(NAME, given(vec![of_a_value])),
            Err(ParamError::UnknownKey { ref key, .. }) if key == "absent"
        ));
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
