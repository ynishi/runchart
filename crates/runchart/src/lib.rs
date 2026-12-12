//! Statistical process control for agent work: rates with intervals, control charts and group comparisons, computed from trials and judgements
//!
//! The umbrella crate: the one name users depend on, and the
//! `runchart` command (`src/main.rs`, behind the default `cli`
//! feature). The code lives in `runchart-core`; this crate re-exports
//! it. A library user writes `default-features = false` to leave out what only
//! the command needs. Its doc is the front page of the project's
//! documentation.
//!
//! runchart reads records of work handed to coding agents (each run of a piece
//! of work, and each verdict on what a run made) and answers with statistics
//! whether the process is stable and whether a change to it had an effect. A
//! figure is given with the count it rests on, a chart says in words when
//! nothing calls for action, and two groups are compared only once the count
//! declared beforehand is reached. The records come in through adapters, so
//! the statistics know nothing of the tool that wrote them.
//!
//! # Layers
//!
//! ```text
//! runchart (lib, and the command with `cli`) ──> runchart-core
//!
//! runchart-core:   infra ──> app ──> domain
//! ```
//!
//! - `runchart`: the name users depend on, and the command. It holds no rule of
//!   its own.
//! - [`domain`]: the records in the project's own words, the definitions of
//!   what is measured, and the statistics computed from them. Pure.
//! - [`app`]: the use cases, and the ports that hand them records and
//!   definitions.
//! - [`infra`]: the adapters, where a format of the outside world becomes the
//!   records of the domain, and a result becomes what is printed.
#![warn(missing_docs)]

pub use runchart_core::*;
