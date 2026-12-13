//! Adapters: the ports of [`crate::app`] implemented with real I/O (files,
//! processes, git, the network, the clock).
//!
//! The outside world's formats and errors are translated here, at the edge,
//! so that nothing past this layer sees them. An adapter that grows large
//! moves to a crate of its own.
//!
//! ```text
//! records file (JSON Lines, v1) ──► facts_jsonl ───────► FactSource
//! export of costs (JSON Lines) ───► tokenprobe_export ─► CostSource
//! usage export + price table ─────► usage_prices ──────► CostSource
//! definitions file (TOML, v1) ────► definitions ───────► DefinitionSource
//! events file (TOML, v1) ─────────► events ────────────► EventSource
//!
//! a result value of a use case ───► view ──► text, or one JSON document
//! ```
//!
//! Each form has one adapter, and each form carries its version: a line or a
//! file of another version is reported as unread, never guessed at.
//!
//! The program is a synchronous batch: it reads files, computes and prints,
//! and holds no async runtime. An entry point that keeps running (one that
//! receives records as they come) is where that is looked at again.

pub mod definitions;
pub mod events;
pub mod facts_jsonl;
pub mod time;
pub mod tokenprobe_export;
pub mod usage_prices;
pub mod view;

use std::path::Path;

use crate::app::ports::SourceError;

/// Reads a whole file as text, telling a missing file from an unreadable one.
fn read(path: &Path) -> Result<String, SourceError> {
    std::fs::read_to_string(path).map_err(|error| {
        let path = path.display().to_string();
        if error.kind() == std::io::ErrorKind::NotFound {
            SourceError::NotFound { path }
        } else {
            SourceError::Unreadable {
                path,
                reason: error.to_string(),
            }
        }
    })
}
