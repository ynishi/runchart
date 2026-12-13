//! The use cases: read what they need, decide with [`crate::domain`], record
//! the outcome.
//!
//! What a use case needs from the outside world is a port: a trait declared
//! here, by its consumer, and implemented in [`crate::infra`]. Code here calls
//! ports, never the file system, a process or the environment directly.
//!
//! ```text
//! ports::FactSource ───────┐
//! ports::CostSource ───────┼─► usecase::load ──► Input ─┐
//!                          │                           ├─► report / chart / compare / analyse
//! ports::DefinitionSource ─┴─► usecase::definitions ───┘         │
//! ports::EventSource ──────────► Events ──► chart (with_events), compare (around)
//!                                                                ▼
//!                                              a result value, for a view to print
//! ```
//!
//! A use case computes and judges nothing itself: every figure, state and
//! verdict in its result was made by a type of the domain.

pub mod ports;
pub mod usecase;
