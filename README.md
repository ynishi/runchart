# runchart

Statistical process control for agent work: rates with intervals, control charts and group comparisons, computed from trials and judgements

## Crates

| crate | role |
|---|---|
| `runchart` | Umbrella: the name users depend on and the `runchart` command (`cargo install runchart`). Re-exports the core; the command and what only it needs are behind the default `cli` feature, so a library user writes `default-features = false`. |
| `runchart-core` | Core (SDK): `domain` (pure rules and types), `app` (use cases and their ports), `infra` (adapters with real I/O). |

A server that someone hosts for others becomes a crate of its own,
`runchart-server`, with its own binary, when it is needed.

The layer rules are in `arch-lint.toml` and run with `cargo test`. A crate or layer
that does not fit the project is deleted, together with its `arch-lint.toml` scope.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.
