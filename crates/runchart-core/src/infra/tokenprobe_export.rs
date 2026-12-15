//! An export of costs measured call by call: the cost of each run.
//!
//! The form is JSON Lines with a version on every line (`"v":1`). This
//! adapter reads two things from a line and nothing else:
//!
//! - `run`: the key of the run the line belongs to, the same text a trial
//!   carries as its run key;
//! - the cost, under the key the caller names ([`CostExport::new`]).
//!
//! ```text
//! {"v":1,"run":"agent-3f2a","cost_usd":0.0123, ...}
//! ```
//!
//! The costs of the lines of one run are added up. Price tables and the
//! counting of tokens stay with the tool that wrote the export: copying them
//! here would be a second place for both.
//!
//! Invariants:
//!
//! - a line of another version is reported as unread;
//! - a line that names no run carries nothing this adapter reads and is
//!   passed over without a report;
//! - a line that names a run and has no cost under the key (or `null`) is
//!   passed over without a report, as long as some line of the file has a
//!   value under the key; when lines name a run and not one line has a value
//!   under the key, the whole file is refused, because the key is then most
//!   likely wrong and reading on would report no cost at all;
//! - a cost that is not a number at or above 0 makes its line unread.
//!
//! Errors: besides a missing or unreadable file, [`SourceError::Invalid`]
//! when no line has a cost under the key, naming the key. Give the key the
//! export uses for its cost (`--cost-key` on the command line).

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::app::ports::{CostSource, Costs, SourceError, Unread};
use crate::domain::fact::{Amount, RunKey};

/// The version of the form this adapter reads.
pub const VERSION: u64 = 1;

/// An export file and the key its cost is read from.
#[derive(Debug, Clone)]
pub struct CostExport {
    path: PathBuf,
    cost_key: String,
}

impl CostExport {
    /// The file, and the key of a line that holds its cost.
    #[must_use]
    pub fn new(path: PathBuf, cost_key: impl Into<String>) -> Self {
        Self {
            path,
            cost_key: cost_key.into(),
        }
    }
}

impl CostSource for CostExport {
    fn costs(&self) -> Result<Costs, SourceError> {
        let text = super::read(&self.path)?;
        read_text(&self.path.display().to_string(), &text, &self.cost_key)
    }
}

/// What a line of the export holds for this adapter.
enum Line {
    /// It names no run.
    NoRun,
    /// It names a run and has no value under the cost key.
    NoCost,
    /// It names a run and has a value under the cost key: the run and the
    /// cost, or why they cannot be read.
    Cost(Result<(RunKey, Amount), String>),
}

fn read_text(source: &str, text: &str, cost_key: &str) -> Result<Costs, SourceError> {
    let mut costs = Costs::default();
    let mut sums: BTreeMap<RunKey, f64> = BTreeMap::new();
    let mut with_cost = 0_usize;
    let mut without_cost = 0_usize;
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let unread = |reason: String| Unread {
            source: source.to_owned(),
            line: index + 1,
            reason,
            kind: None,
        };
        match read_line(line, cost_key) {
            Ok(Line::Cost(Ok((run, cost)))) => {
                with_cost += 1;
                *sums.entry(run).or_insert(0.0) += cost.get();
                costs.lines_read += 1;
            }
            Ok(Line::Cost(Err(reason))) => {
                with_cost += 1;
                costs.unread.push(unread(reason));
            }
            Ok(Line::NoCost) => without_cost += 1,
            Ok(Line::NoRun) => {}
            Err(reason) => costs.unread.push(unread(reason)),
        }
    }
    if without_cost > 0 && with_cost == 0 {
        return Err(SourceError::Invalid {
            path: source.to_owned(),
            reason: format!(
                "no line has a cost under the key {cost_key:?} ({without_cost} lines name a run); give the key the export uses for its cost"
            ),
        });
    }
    for (run, sum) in sums {
        // A sum of amounts is an amount unless it overflowed.
        match Amount::new(sum) {
            Ok(amount) => {
                costs.by_run.insert(run, amount);
            }
            Err(error) => costs.unread.push(Unread {
                source: source.to_owned(),
                line: 0,
                reason: format!("the costs of the run {run} do not add up: {error}"),
                kind: None,
            }),
        }
    }
    Ok(costs)
}

/// Reads a line. An error is a line that is not of the form at all: not a
/// JSON object, or of another version.
fn read_line(line: &str, cost_key: &str) -> Result<Line, String> {
    let value: serde_json::Value =
        serde_json::from_str(line).map_err(|error| format!("not JSON: {error}"))?;
    let Some(fields) = value.as_object() else {
        return Err("not a JSON object".to_owned());
    };
    match fields.get("v").and_then(serde_json::Value::as_u64) {
        Some(VERSION) => {}
        Some(other) => return Err(format!("version {other}; this reads version {VERSION}")),
        None => return Err("no version (\"v\")".to_owned()),
    }
    let Some(run) = fields.get("run") else {
        return Ok(Line::NoRun);
    };
    let cost = match fields.get(cost_key) {
        None | Some(serde_json::Value::Null) => return Ok(Line::NoCost),
        Some(cost) => cost,
    };
    Ok(Line::Cost(read_cost(run, cost, cost_key)))
}

fn read_cost(
    run: &serde_json::Value,
    cost: &serde_json::Value,
    cost_key: &str,
) -> Result<(RunKey, Amount), String> {
    let run = run
        .as_str()
        .ok_or_else(|| "\"run\" is not text".to_owned())
        .and_then(|run| RunKey::new(run).map_err(|error| error.to_string()))?;
    let cost = cost
        .as_f64()
        .ok_or_else(|| format!("{cost_key:?} is not a number"))
        .and_then(|cost| Amount::new(cost).map_err(|error| error.to_string()))?;
    Ok((run, cost))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn the_costs_of_a_run_are_added_up() {
        let text = [
            r#"{"v":1,"run":"r1","cost_usd":0.5,"model":"m"}"#,
            r#"{"v":1,"run":"r1","cost_usd":0.25}"#,
            r#"{"v":1,"run":"r2","cost_usd":1.0}"#,
            r#"{"v":1,"run":"r2"}"#,
            r#"{"v":1,"cost_usd":3.0}"#,
        ]
        .join("\n");
        let costs = read_text("export.jsonl", &text, "cost_usd").unwrap();
        assert_eq!((costs.lines_read, costs.unread.len()), (3, 0));
        let of = |run: &str| costs.by_run[&RunKey::new(run).unwrap()].get();
        assert!((of("r1") - 0.75).abs() < 1e-12);
        assert!((of("r2") - 1.0).abs() < 1e-12);
    }

    #[test]
    fn another_version_and_a_bad_cost_are_unread() {
        let text = [
            r#"{"v":2,"run":"r1","cost_usd":0.5}"#,
            r#"{"v":1,"run":"r1","cost_usd":"free"}"#,
            r#"{"v":1,"run":"r1","cost_usd":-1}"#,
        ]
        .join("\n");
        let costs = read_text("export.jsonl", &text, "cost_usd").unwrap();
        assert_eq!(costs.lines_read, 0);
        assert_eq!(costs.unread.len(), 3);
        assert!(costs.by_run.is_empty());
    }

    #[test]
    fn a_key_no_line_has_a_cost_under_is_refused_and_named() {
        let text = [
            r#"{"v":1,"run":"r1","cost_usd":0.5}"#,
            r#"{"v":1,"run":"r2","cost_usd":1.0}"#,
            r#"{"v":1,"cost":3.0}"#,
        ]
        .join("\n");
        let Err(SourceError::Invalid { path, reason }) = read_text("export.jsonl", &text, "cost")
        else {
            panic!("a wrong key is refused");
        };
        assert_eq!(path, "export.jsonl");
        assert!(
            reason.contains("no line has a cost under the key \"cost\""),
            "{reason}"
        );
        // Lines that name no run are still passed over.
        let no_run = r#"{"v":1,"cost_usd":3.0}"#;
        let costs = read_text("export.jsonl", no_run, "cost").unwrap();
        assert_eq!((costs.lines_read, costs.unread.len()), (0, 0));
    }
}
