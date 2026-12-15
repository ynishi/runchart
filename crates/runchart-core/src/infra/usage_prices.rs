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
//! A line may leave `model` out when it holds no tokens. Such a line makes
//! the run known and adds nothing to its cost, so a run with no other line
//! costs 0: this is how the export states that a run used nothing.
//!
//! ```text
//! {"v":1,"run":"agent-idle"}
//! ```
//!
//! A run with no line at all has no cost: nothing is known of what it used,
//! and a trial of that run carries an absent cost, not a cost of 0.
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
//! costs the input price times `cache_write_multiplier`. A model may leave a
//! price out (`input`, `output`, `cache_read`); it is needed only by a run
//! that used tokens of that kind (`cache_write` needs `input`).
//!
//! ```text
//! usage line ──► run, model, tokens ──► price of the model and of each kind used? ── yes ─► cost_of ─► sum of the run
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
//! - a run that used tokens of a kind its model has no price for has no cost
//!   either, and is listed with the kind, the model and the first line of
//!   the usage that needs the price;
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

/// The prices of one model, in dollars per million tokens; `None` for a
/// price the table does not name.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Price {
    input: Option<f64>,
    output: Option<f64>,
    cache_read: Option<f64>,
}

/// The price table.
#[derive(Debug, Clone, PartialEq)]
struct Prices {
    cache_write_multiplier: f64,
    models: BTreeMap<String, Price>,
}

/// What tokens cost at a price, in dollars. A token written to the cache
/// costs the input price times the multiplier. A price is needed only for a
/// kind of token that was used; the error is the keys of every price that
/// is needed and not named, each once.
fn cost_of(
    tokens: Tokens,
    price: Price,
    cache_write_multiplier: f64,
) -> Result<f64, BTreeSet<&'static str>> {
    let mut unnamed = BTreeSet::new();
    let mut part = |count: u64, price: Option<f64>, key: &'static str| match (count, price) {
        (0, _) => 0.0,
        (count, Some(price)) => count as f64 * price,
        (_, None) => {
            unnamed.insert(key);
            0.0
        }
    };
    let dollars = part(tokens.input, price.input, "input")
        + part(tokens.output, price.output, "output")
        + part(tokens.cache_read, price.cache_read, "cache_read")
        + part(tokens.cache_write, price.input, "input") * cache_write_multiplier;
    if unnamed.is_empty() {
        Ok(dollars / 1_000_000.0)
    } else {
        Err(unnamed)
    }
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
    #[serde(default)]
    input: Option<f64>,
    #[serde(default)]
    output: Option<f64>,
    #[serde(default)]
    cache_read: Option<f64>,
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
        let of = |key: &str, value: Option<f64>| {
            value
                .map(|value| checked(format!("the price {key:?} of the model {model:?}"), value))
                .transpose()
        };
        let price = Price {
            input: of("input", price.input)?,
            output: of("output", price.output)?,
            cache_read: of("cache_read", price.cache_read)?,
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
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    input: u64,
    #[serde(default)]
    output: u64,
    #[serde(default)]
    cache_read: u64,
    #[serde(default)]
    cache_write: u64,
}

/// One line of the usage export: the run, the model, and the tokens. The
/// model is `None` on a line that states a run which used nothing; tokens
/// with no model to price them are refused.
fn read_line(line: &str) -> Result<(RunKey, Option<String>, Tokens), String> {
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
    if dto.model.is_none() && !tokens.none() {
        return Err(
            "tokens with no \"model\" to price them; a line without a model states a run that used nothing"
                .to_owned(),
        );
    }
    Ok((run, dto.model, tokens))
}

/// What one run used: the cost of its priced models, the models the table
/// does not hold, and the prices its models do not name, each with the
/// first line of the usage that needs it.
#[derive(Default)]
struct RunUse {
    dollars: f64,
    missing: BTreeSet<String>,
    unnamed: BTreeMap<(String, &'static str), usize>,
}

impl RunUse {
    /// Why the run has no cost; `None` when every model and price it needs
    /// is in the table.
    fn unpriced(&self) -> Option<String> {
        let mut reasons = Vec::new();
        if !self.missing.is_empty() {
            let models: Vec<&str> = self.missing.iter().map(String::as_str).collect();
            reasons.push(format!(
                "the price table holds no price for the model {}",
                models.join(", ")
            ));
        }
        for ((model, key), line) in &self.unnamed {
            reasons.push(format!(
                "the price table names no {key:?} for the model {model}, first needed at line {line} of the usage"
            ));
        }
        (!reasons.is_empty()).then(|| reasons.join("; "))
    }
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
                // A line without a model states a run that used nothing.
                let Some(model) = model else {
                    continue;
                };
                match prices.models.get(&model) {
                    Some(price) => match cost_of(tokens, *price, prices.cache_write_multiplier) {
                        Ok(dollars) => used.dollars += dollars,
                        Err(keys) => {
                            for key in keys {
                                used.unnamed
                                    .entry((model.clone(), key))
                                    .or_insert(index + 1);
                            }
                        }
                    },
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
                kind: None,
            }),
        }
    }
    for (run, used) in runs {
        if let Some(reason) = used.unpriced() {
            costs.unpriced.push(Unpriced { run, reason });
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
                kind: None,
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
            input: Some(3.0),
            output: Some(15.0),
            cache_read: Some(0.3),
        };
        let free = Price {
            input: Some(0.0),
            output: Some(0.0),
            cache_read: Some(0.0),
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
            let cost = cost_of(used, price, multiplier).unwrap();
            assert!((cost - dollars).abs() < 1e-12, "{used:?}: {cost}");
        }
    }

    #[test]
    fn a_price_is_needed_only_for_a_kind_of_token_that_was_used() {
        let no_cache = Price {
            input: Some(3.0),
            output: Some(15.0),
            cache_read: None,
        };
        let output_only = Price {
            input: None,
            output: Some(15.0),
            cache_read: None,
        };
        // No token of the kind: the price is not asked for.
        let cost = cost_of(tokens(1_000_000, 1_000_000, 0, 0), no_cache, 1.25).unwrap();
        assert!((cost - 18.0).abs() < 1e-12, "{cost}");
        assert_eq!(
            cost_of(tokens(0, 0, 1, 0), no_cache, 1.25),
            Err(BTreeSet::from(["cache_read"]))
        );
        // A token written to the cache is priced by the input price.
        assert_eq!(
            cost_of(tokens(0, 5, 0, 1), output_only, 1.25),
            Err(BTreeSet::from(["input"]))
        );
        // Every price a line needs is named, each once.
        assert_eq!(
            cost_of(tokens(1, 5, 7, 1), output_only, 1.25),
            Err(BTreeSet::from(["cache_read", "input"]))
        );

        // Each price is listed with the first line that needs it, also when
        // that line needs another price too.
        let prices =
            read_prices(r#"{"v":1,"cache_write_multiplier":1.25,"models":{"m":{"output":5.0}}}"#)
                .unwrap();
        let text = [
            r#"{"v":1,"run":"r","model":"m","input":1,"cache_read":1}"#,
            r#"{"v":1,"run":"r","model":"m","cache_read":1}"#,
        ]
        .join("\n");
        let costs = read_usage("usage.jsonl", &text, &prices);
        assert_eq!(
            costs.unpriced[0].reason,
            "the price table names no \"cache_read\" for the model m, first needed at line 1 of the usage; the price table names no \"input\" for the model m, first needed at line 1 of the usage"
        );

        // A table that leaves a price out reads, and the run that needs it
        // has no cost, with the key, the model and the first line named.
        let prices = read_prices(
            r#"{"v":1,"cache_write_multiplier":1.25,"models":{"m":{"input":1.0,"output":5.0}}}"#,
        )
        .unwrap();
        let text = [
            r#"{"v":1,"run":"r1","model":"m","input":1000000,"output":1000000}"#,
            r#"{"v":1,"run":"r2","model":"m","input":1000000}"#,
            r#"{"v":1,"run":"r2","model":"m","cache_read":10}"#,
            r#"{"v":1,"run":"r2","model":"m","cache_read":20}"#,
        ]
        .join("\n");
        let costs = read_usage("usage.jsonl", &text, &prices);
        assert_eq!((costs.lines_read, costs.unread.len()), (4, 0));
        let r1 = costs.by_run.get(&RunKey::new("r1").unwrap()).unwrap();
        assert!((r1.get() - 6.0).abs() < 1e-12);
        assert_eq!(costs.by_run.len(), 1);
        assert_eq!(costs.unpriced.len(), 1);
        assert_eq!(
            costs.unpriced[0].reason,
            "the price table names no \"cache_read\" for the model m, first needed at line 3 of the usage"
        );
    }

    #[test]
    fn a_line_without_a_model_states_a_run_that_used_nothing() {
        let prices = read_prices(PRICES).unwrap();
        let text = [
            r#"{"v":1,"run":"idle"}"#,
            r#"{"v":1,"run":"busy"}"#,
            r#"{"v":1,"run":"busy","model":"m-small","input":1000000}"#,
            // Tokens with no model cannot be priced: the line is not read.
            r#"{"v":1,"run":"odd","input":5}"#,
        ]
        .join("\n");
        let costs = read_usage("usage.jsonl", &text, &prices);
        let of = |run: &str| {
            costs
                .by_run
                .get(&RunKey::new(run).unwrap())
                .map(|a| a.get())
        };
        assert_eq!(of("idle"), Some(0.0));
        assert!((of("busy").unwrap() - 1.0).abs() < 1e-12);
        // A run with no line that was read has no cost: nothing is known.
        assert_eq!(of("odd"), None);
        assert_eq!(costs.lines_read, 3);
        assert_eq!(costs.unread.len(), 1);
        assert_eq!(costs.unread[0].line, 4);
        assert!(costs.unread[0].reason.contains("no \"model\""));
        assert!(costs.unpriced.is_empty());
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
            // No run: the key every line needs.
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
