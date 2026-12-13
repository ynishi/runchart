//! The cost of each run from its token usage and a price table.
//!
//! Two files, both forms of this project with a version (`"v":1`).
//!
//! The usage export is JSON Lines, one line for one model's use within one
//! run:
//!
//! ```text
//! {"v":1,"run":"agent-3f2a","model":"m-large","input":12000,"output":800,
//!  "cache_read":40000,"cache_write":2000}
//! ```
//!
//! (One line in the file; wrapped here to fit.) `run` is the key a trial
//! carries as its run key, and `model` the name the price table uses. The
//! four counts are tokens, whole numbers at or above 0; a count left out is 0.
//! A run may have several lines, of one model or of several.
//!
//! The price table is one JSON document:
//!
//! ```text
//! {"v":1,
//!  "cache_write_multiplier":1.25,
//!  "models":{"m-large":{"input":3.0,"output":15.0,"cache_read":0.3}}}
//! ```
//!
//! The prices are in dollars per million tokens. A token written to the cache
//! costs the input price times `cache_write_multiplier`.
//!
//! ```text
//! usage line ──► run, model, tokens ──► price of the model? ── yes ─► cost_of ─► sum of the run
//!                                             │
//!                                             no: the run has no cost, and why
//! ```
//!
//! Invariants:
//!
//! - the arithmetic of a price is in one place, the function `cost_of`;
//! - a run that used a model the table does not hold has no cost, and is
//!   listed with the models missing as the reason; a model whose tokens are
//!   all 0 costs nothing and is not named;
//! - a line of another version, a line that is not of the form, and a key the
//!   form does not have make the line unread, with the reason.
//!
//! Errors: besides a missing or unreadable file, [`SourceError::Invalid`] when
//! the price table is not of its form (not JSON, another version, a price
//! that is not a number at or above 0); the reason names what to fix.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use serde::Deserialize;

use crate::app::ports::{CostSource, Costs, SourceError, Unpriced, Unread};
use crate::domain::fact::{Amount, RunKey};

/// The version of both forms this adapter reads.
pub const VERSION: u64 = 1;

/// A usage export and the price table its cost is computed with.
#[derive(Debug, Clone)]
pub struct UsagePrices {
    usage: PathBuf,
    prices: PathBuf,
}

impl UsagePrices {
    /// The usage export, and the price table.
    #[must_use]
    pub fn new(usage: PathBuf, prices: PathBuf) -> Self {
        Self { usage, prices }
    }
}

impl CostSource for UsagePrices {
    fn costs(&self) -> Result<Costs, SourceError> {
        let table = super::read(&self.prices)?;
        let prices = read_prices(&table).map_err(|reason| SourceError::Invalid {
            path: self.prices.display().to_string(),
            reason,
        })?;
        let text = super::read(&self.usage)?;
        Ok(read_usage(
            &self.usage.display().to_string(),
            &text,
            &prices,
        ))
    }
}

/// Token counts of one use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Tokens {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
}

impl Tokens {
    fn none(self) -> bool {
        self == Self::default()
    }
}

/// The prices of one model, in dollars per million tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Price {
    input: f64,
    output: f64,
    cache_read: f64,
}

/// The price table.
#[derive(Debug, Clone, PartialEq)]
struct Prices {
    cache_write_multiplier: f64,
    models: BTreeMap<String, Price>,
}

/// What tokens cost at a price, in dollars. A token written to the cache
/// costs the input price times the multiplier.
fn cost_of(tokens: Tokens, price: Price, cache_write_multiplier: f64) -> f64 {
    let dollars = tokens.input as f64 * price.input
        + tokens.output as f64 * price.output
        + tokens.cache_read as f64 * price.cache_read
        + tokens.cache_write as f64 * price.input * cache_write_multiplier;
    dollars / 1_000_000.0
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PricesDto {
    v: u64,
    cache_write_multiplier: f64,
    models: BTreeMap<String, PriceDto>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PriceDto {
    input: f64,
    output: f64,
    cache_read: f64,
}

fn read_prices(text: &str) -> Result<Prices, String> {
    let dto: PricesDto = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if dto.v != VERSION {
        return Err(format!("version {}; this reads version {VERSION}", dto.v));
    }
    let checked = |what: String, value: f64| {
        if value.is_finite() && value >= 0.0 {
            Ok(value)
        } else {
            Err(format!("{what} is {value}; give a number at or above 0"))
        }
    };
    let cache_write_multiplier = checked(
        "\"cache_write_multiplier\"".to_owned(),
        dto.cache_write_multiplier,
    )?;
    let mut models = BTreeMap::new();
    for (model, price) in dto.models {
        let of = |key: &str| format!("the price {key:?} of the model {model:?}");
        let price = Price {
            input: checked(of("input"), price.input)?,
            output: checked(of("output"), price.output)?,
            cache_read: checked(of("cache_read"), price.cache_read)?,
        };
        models.insert(model, price);
    }
    Ok(Prices {
        cache_write_multiplier,
        models,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UsageDto {
    run: String,
    model: String,
    #[serde(default)]
    input: u64,
    #[serde(default)]
    output: u64,
    #[serde(default)]
    cache_read: u64,
    #[serde(default)]
    cache_write: u64,
}

/// One line of the usage export.
fn read_line(line: &str) -> Result<(RunKey, String, Tokens), String> {
    let value: serde_json::Value =
        serde_json::from_str(line).map_err(|error| format!("not JSON: {error}"))?;
    let serde_json::Value::Object(mut fields) = value else {
        return Err("not a JSON object".to_owned());
    };
    match fields
        .remove("v")
        .as_ref()
        .and_then(serde_json::Value::as_u64)
    {
        Some(VERSION) => {}
        Some(other) => return Err(format!("version {other}; this reads version {VERSION}")),
        None => return Err("no version (\"v\")".to_owned()),
    }
    let dto: UsageDto = serde_json::from_value(serde_json::Value::Object(fields))
        .map_err(|error| error.to_string())?;
    let run = RunKey::new(dto.run).map_err(|error| error.to_string())?;
    let tokens = Tokens {
        input: dto.input,
        output: dto.output,
        cache_read: dto.cache_read,
        cache_write: dto.cache_write,
    };
    Ok((run, dto.model, tokens))
}

/// What one run used: the cost of its priced models, and the models the
/// table does not hold.
#[derive(Default)]
struct RunUse {
    dollars: f64,
    missing: BTreeSet<String>,
}

fn read_usage(source: &str, text: &str, prices: &Prices) -> Costs {
    let mut costs = Costs::default();
    let mut runs: BTreeMap<RunKey, RunUse> = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        match read_line(line) {
            Ok((run, model, tokens)) => {
                costs.lines_read += 1;
                let used = runs.entry(run).or_default();
                match prices.models.get(&model) {
                    Some(price) => {
                        used.dollars += cost_of(tokens, *price, prices.cache_write_multiplier);
                    }
                    None if tokens.none() => {}
                    None => {
                        used.missing.insert(model);
                    }
                }
            }
            Err(reason) => costs.unread.push(Unread {
                source: source.to_owned(),
                line: index + 1,
                reason,
            }),
        }
    }
    for (run, used) in runs {
        if !used.missing.is_empty() {
            let models: Vec<&str> = used.missing.iter().map(String::as_str).collect();
            costs.unpriced.push(Unpriced {
                run,
                reason: format!(
                    "the price table holds no price for the model {}",
                    models.join(", ")
                ),
            });
            continue;
        }
        // A sum of amounts is an amount unless it overflowed.
        match Amount::new(used.dollars) {
            Ok(amount) => {
                costs.by_run.insert(run, amount);
            }
            Err(error) => costs.unread.push(Unread {
                source: source.to_owned(),
                line: 0,
                reason: format!("the costs of the run {run} do not add up: {error}"),
            }),
        }
    }
    costs
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const PRICES: &str = r#"{"v":1,"cache_write_multiplier":1.25,"models":{"m-large":{"input":3.0,"output":15.0,"cache_read":0.3},"m-small":{"input":1.0,"output":5.0,"cache_read":0.1}}}"#;

    fn tokens(input: u64, output: u64, cache_read: u64, cache_write: u64) -> Tokens {
        Tokens {
            input,
            output,
            cache_read,
            cache_write,
        }
    }

    #[test]
    fn the_price_of_tokens_follows_the_table() {
        let large = Price {
            input: 3.0,
            output: 15.0,
            cache_read: 0.3,
        };
        let free = Price {
            input: 0.0,
            output: 0.0,
            cache_read: 0.0,
        };
        for (used, price, multiplier, dollars) in [
            (tokens(0, 0, 0, 0), large, 1.25, 0.0),
            (tokens(1_000_000, 0, 0, 0), large, 1.25, 3.0),
            (tokens(0, 1_000_000, 0, 0), large, 1.25, 15.0),
            (tokens(0, 0, 1_000_000, 0), large, 1.25, 0.3),
            // A cache write costs the input price times the multiplier.
            (tokens(0, 0, 0, 1_000_000), large, 1.25, 3.75),
            (tokens(0, 0, 0, 1_000_000), large, 2.0, 6.0),
            // 36000 + 12000 + 12000 + 7500 dollars a million tokens.
            (tokens(12_000, 800, 40_000, 2_000), large, 1.25, 0.0675),
            (tokens(5, 5, 5, 5), free, 1.25, 0.0),
        ] {
            let cost = cost_of(used, price, multiplier);
            assert!((cost - dollars).abs() < 1e-12, "{used:?}: {cost}");
        }
    }

    #[test]
    fn the_cost_of_a_run_adds_its_models_and_a_missing_model_is_named() {
        let prices = read_prices(PRICES).unwrap();
        let text = [
            r#"{"v":1,"run":"r1","model":"m-large","input":1000000}"#,
            r#"{"v":1,"run":"r1","model":"m-small","output":1000000}"#,
            r#"{"v":1,"run":"r2","model":"m-large","input":1000000}"#,
            r#"{"v":1,"run":"r2","model":"m-other","output":10}"#,
            // A model with no tokens costs nothing and is not named.
            r#"{"v":1,"run":"r3","model":"m-small","input":1000000}"#,
            r#"{"v":1,"run":"r3","model":"m-unused"}"#,
        ]
        .join("\n");
        let costs = read_usage("usage.jsonl", &text, &prices);
        assert_eq!((costs.lines_read, costs.unread.len()), (6, 0));
        let of = |run: &str| {
            costs
                .by_run
                .get(&RunKey::new(run).unwrap())
                .map(|a| a.get())
        };
        assert!((of("r1").unwrap() - 8.0).abs() < 1e-12);
        assert_eq!(of("r2"), None);
        assert!((of("r3").unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(costs.unpriced.len(), 1);
        assert_eq!(costs.unpriced[0].run, RunKey::new("r2").unwrap());
        assert!(costs.unpriced[0].reason.contains("m-other"));
    }

    #[test]
    fn lines_and_tables_not_of_the_form_are_refused_with_why() {
        let prices = read_prices(PRICES).unwrap();
        let text = [
            r#"{"v":2,"run":"r1","model":"m-large"}"#,
            r#"{"v":1,"run":"r1","model":"m-large","input":-5}"#,
            r#"{"v":1,"run":"r1","model":"m-large","extra":1}"#,
            r#"{"v":1,"model":"m-large"}"#,
        ]
        .join("\n");
        let costs = read_usage("usage.jsonl", &text, &prices);
        let lines: Vec<usize> = costs.unread.iter().map(|unread| unread.line).collect();
        assert_eq!(lines, [1, 2, 3, 4]);
        assert!(costs.unread[0].reason.contains("version 2"));
        for (table, part) in [
            (
                r#"{"v":2,"cache_write_multiplier":1,"models":{}}"#,
                "version 2",
            ),
            (
                r#"{"v":1,"cache_write_multiplier":1,"models":{"m":{"input":-1,"output":0,"cache_read":0}}}"#,
                "\"input\" of the model \"m\"",
            ),
            (r#"{"v":1,"models":{}}"#, "cache_write_multiplier"),
        ] {
            let error = read_prices(table).unwrap_err();
            assert!(error.contains(part), "{table}: {error}");
        }
    }
}
