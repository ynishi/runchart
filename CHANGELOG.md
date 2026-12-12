# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- The records of the domain: trials, judgements, units of work and
  conditions, with absent values kept apart from 0.
- The records file, version 1 (JSON Lines), and the adapter that reads it.
- Metric definitions with an id and a version, and the series a definition
  gives from the records, with the counts it rests on.
- A rate with its Wilson interval and its standing against a baseline; the
  summary of a value.
- Slices: every computation over the whole or over a part.
- Control charts: the Bernoulli CUSUM for a rate, XmR for a value, with "in
  control" said in words.
- Comparing two groups with the Newcombe interval of the difference, and
  experiments judged once the declared count is reached.
- The ratio of the median costs of two groups, for the value metric an
  experiment names (`cost`) or `compare --by` is given (`--cost`).
- The definitions file, version 1 (TOML).
- An adapter for an export of costs, joined to trials by the run key; a cost
  key under which no line has a cost is refused.
- The `runchart` command: `report`, `chart` and `compare`, as text or JSON.
