//! A slice: the whole, or a part of it.
//!
//! A slice is a filter on the cell and the conditions of a trial. It holds no
//! rule of its own. Every computation takes the sliced records and runs the
//! same functions as over the whole, so no computation has a variant for a
//! named cell or condition.

use std::fmt;

use super::fact::{Cell, ConditionKey, Conditions, Trial};

/// A filter on trials. The empty slice selects every trial.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Slice {
    cell: Option<Cell>,
    conditions: Conditions,
}

impl Slice {
    /// The slice that selects every trial.
    #[must_use]
    pub fn whole() -> Self {
        Self::default()
    }

    /// This slice, narrowed to one cell.
    #[must_use]
    pub fn with_cell(mut self, cell: Cell) -> Self {
        self.cell = Some(cell);
        self
    }

    /// This slice, narrowed to the trials whose condition `key` is `value`.
    /// A value given before for the same key is replaced.
    #[must_use]
    pub fn with_condition(mut self, key: ConditionKey, value: impl Into<String>) -> Self {
        self.conditions.insert(key, value.into());
        self
    }

    /// Whether the slice selects the trial.
    #[must_use]
    pub fn matches(&self, trial: &Trial) -> bool {
        self.cell.as_ref().is_none_or(|cell| *cell == trial.cell)
            && self
                .conditions
                .iter()
                .all(|(key, value)| trial.conditions.get(key) == Some(value))
    }

    /// Whether the slice already fixes a value of the condition `key`.
    #[must_use]
    pub fn fixes(&self, key: &ConditionKey) -> bool {
        self.conditions.contains_key(key)
    }

    /// Whether this is the whole.
    #[must_use]
    pub fn is_whole(&self) -> bool {
        self.cell.is_none() && self.conditions.is_empty()
    }
}

impl fmt::Display for Slice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_whole() {
            return f.write_str("whole");
        }
        let mut parts = Vec::new();
        if let Some(cell) = &self.cell {
            parts.push(format!("cell={cell}"));
        }
        for (key, value) in &self.conditions {
            parts.push(format!("{key}={value}"));
        }
        f.write_str(&parts.join(", "))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::domain::fact::tests::trial;

    #[test]
    fn the_whole_selects_every_trial() {
        assert!(Slice::whole().matches(&trial("t1", "u1", "implement", 1)));
        assert_eq!(Slice::whole().to_string(), "whole");
    }

    #[test]
    fn a_slice_selects_by_cell_and_condition() {
        let key = ConditionKey::new("model").unwrap();
        let mut with_model = trial("t1", "u1", "implement", 1);
        with_model.conditions.insert(key.clone(), "x".to_owned());
        let slice = Slice::whole()
            .with_cell(Cell::new("implement").unwrap())
            .with_condition(key, "x");
        assert!(slice.matches(&with_model));
        assert!(!slice.matches(&trial("t2", "u2", "implement", 1)));
        assert!(
            !Slice::whole()
                .with_cell(Cell::new("review").unwrap())
                .matches(&with_model)
        );
        assert_eq!(slice.to_string(), "cell=implement, model=x");
    }
}
