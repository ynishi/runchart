---
id: "01a26c13-bb29-75c0-85fe-05ad6b4371d3"
key: "DEC-1"
rejected: ["A statistics crate in the domain from the start: the first methods need only arithmetic, square roots and logarithms, which the standard library has", "An async runtime: the program reads files, computes once and prints; it is looked at again when an entry point keeps running", "Serialisation derives on the domain types: a file form would then fix the shape of the domain", "One package without a feature for the command: a library user would build the argument parser"]
serves: ["REQ-1"]
title: "Three layers in runchart-core, a domain without external crates, and an umbrella crate with the command behind a feature"
---
`runchart-core` has three layers, `infra -> app -> domain`. `domain` is pure and uses no external crate; its errors are written by hand. `app` holds the use cases and the ports they need (`FactSource`, `CostSource`, `DefinitionSource`), declared by their consumer. `infra` implements the ports and holds the views.

`runchart` is the umbrella: it re-exports the core and holds the command behind the default `cli` feature.

The guard is `arch-lint.toml`, run by `crates/runchart-core/tests/architecture.rs`: the layering, and the list of what `domain` and `app` may not use, which for `domain` includes every external crate of the package. Production code does not unwrap: `clippy::unwrap_used` and `clippy::expect_used` are denied for the workspace.
