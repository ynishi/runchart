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
- An extension point for analyses: one trait for each input shape (a rate, a
  value, two groups, units with their factors), one result form (a finding
  with its evidence, labelled figures, parts, a conclusion and notes) and one
  list of methods. The Wilson interval, the summary of a value, the Bernoulli
  CUSUM, XmR and the Newcombe difference are methods with the same figures.
- `[[analysis]]` in the definitions file (version 1, optional): a method with
  its parameters on a metric or an experiment; an unknown method or key is
  refused with its name.
- `runchart analyse`, the analyses of the definitions or one method ad hoc
  (`--method`, `--metric`, `--param`, `--by`), and `runchart methods`.
- Named values on a trial (`"values"` in the records file, version 1,
  optional), value metrics over any of them (`of = "<name>"`), and a default
  value metric for each name found.
- The reason of a bad verdict (`"reason"` on a judgement, optional), and the
  breakdown of the bad units by reason (`by-reason`).
- The rate for each value of each condition, and of a value split at its
  median (`by-factor`).
- Windows: the latest N against the N before (`window-compare`,
  `value-window-compare`) and a rule on the latest N (`window-rule`,
  `value-window-rule`).
- The cost of each run from a usage export and a price table (`--usage`,
  `--prices`); a run that used a model the table does not hold has no cost
  and is listed with the model.
- A Bayesian estimate of a rate (`bayes`): the probability it is at or above
  the baseline and its 95% credible interval, under the uniform prior and an
  optional declared one.
- The difference of two rates drawn from their posteriors
  (`posterior-difference`) and the bootstrap change of the mean of a value
  between two groups (`bootstrap-change`, `value_metric = "<id>"`).
- A decision that weighs the rate against a value (`utility`): the
  probability that the rate difference less lambda times the value change is
  above 0, and a conclusion for groups assigned by an experiment.
- Logistic regression of a rate on a few declared variables (`logit`): odds
  ratios per raw unit and per standard deviation, their intervals and p
  values, with no conclusion while the data is too small.
- A seeded generator of random numbers for the methods that draw: the same
  seed and records give the same figures, and the seed is printed.
