# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `examples/hooks/record.py`: an example hook of an agent runtime that
  appends records while an agent works (a trial and a judgement for each
  tool call, a trial for each sub-agent with the verdict its last message
  states, a judgement for an interrupted prompt), with sample inputs and a
  test that reads what it writes.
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
- A chart goes on after a signal. Besides its state and first signal, as
  before, a chart now reports how many signals there were over all the
  points looked at, the latest one, and the state at the end of the series,
  in the chart's own words: a rate chart is in control or in a signal, a
  value chart in control or at a point to look at (JSON `at_end.state`
  `look_at`; a value chart never says `signal`). The Bernoulli CUSUM sets
  its statistic back to 0 after each signal, so in a sustained shift it
  keeps signalling; the statistic at the last point is given on its own
  (`in control, statistic 0.250` in the line of the signals,
  `signals.end_statistic`, the figure `statistic at the end` of `cusum`),
  and "in control at the end" means it is not above the limit there. XmR
  counts every point a rule flags, except that a run on one side counts
  once: at the point that makes it 8, and not again while the same run
  goes on; it can count again only after the run is broken (a point on the
  other side or on the centre line) and a new run reaches 8. A move above
  the limit of the range from a point beyond the limits is the same event
  as that spike and is not counted. At the end an XmR chart is at a point to
  look at when its last point raised one, or is part of a run of 8 or more
  on one side. `chart` prints a line `signals: N, latest at point …; at the
  end: …` and its JSON rows gain `signals`; `cusum` and `xmr` give the
  figures `signals`, `latest signal` and `at the end`.
- XmR on the logarithmic scale: `scale = "log"` on a `[[chart]]` of a value
  and on the method `xmr` (default `"linear"`). Values of 0 are left out and
  counted (`left out at 0`, `left_out_at_zero`), the limits are given back
  on the values' own scale, and the output names the scale (`scale`). On
  that scale the mean range and the limit of the range are factors between
  two values that follow each other: `chart` prints `limit of the range
  ×3.000`, and `xmr` names them `mean range (factor)` and `limit of the
  range (factor)`.
- `compare` gives the change of the mean cost (a line `change of the mean
  cost (<other> against <reference>): +x.x%`, the JSON key
  `cost_mean_change`) beside the ratio of the median costs, which is
  unchanged. `bootstrap-change` and `utility` (for `value_metric` and each
  `beside`) give both too, named `ratio of medians` and `change of the
  mean`.
- `by-factor` takes `min_units`: the values of a key with fewer units are
  folded into one part `<key>: other (<k> values)`.
- `report --by <KEY>` gives every metric for each value of a condition, one
  line a metric and value (JSON: one document with a row for each pair, the
  key under `by`); the values are listed by their count of units, then the
  units without the key, then with `--min-units <N>` one row folding the
  values of fewer units. The heading says the groups were split after the
  fact. The order and the folding are those of `by-factor`, decided in one
  place (`domain::group`).
- `value-by-factor`, a method for a value metric: the summary of the value
  for each value of each condition, and the highest median over the lowest.
- `--since` and `--until` (an RFC 3339 moment, or a date: the start of that
  day) select the units by the time of their latest trial, on every command.
- The keys `@day`, `@week` (ISO, `YYYY-Www`) and `@month` are derived from
  the time of a unit's latest trial and can be used wherever a condition key
  is (`--where`, `--by`, the `keys` of `by-factor`, the condition of a
  comparison); `--utc-offset +09:00` gives the offset they and the dates are
  read at (UTC by default). `compare --by @month --reference 2026-11 --other
  2026-12` compares two periods as two groups split after the fact.
- The summary of a value gives its sum, its mean and its 90th percentile,
  and from 10 units the share of the sum carried by the largest tenth of the
  units: in `report` (after `max` on the line; JSON keys `sum`, `mean`,
  `p90`, `largest_tenth_share` added to version 1) and in the method
  `summary`. Nothing counted gives no figure, not 0.
- `analyse --compact`: a finding's conclusion and figures on one line, and
  each part on one line with its figures, from the finding alone.
- `chart --signals` lists every signal of a chart with its point, unit, time
  and rule (a value chart: every point to look at), and the episodes of
  signals fewer than `--episode-gap` points apart (20 by default); the JSON
  rows gain `signal_list` (a value chart: `points_to_look_at`) and
  `episodes`. `cusum` and `xmr` give the same as parts with `list = true`
  (and `episode_gap`).
- `--param` reads its value as a TOML value when it parses as one, so a
  list (`'keys=["model","@week"]'`) or a table (`'reference={first=100}'`) can
  be given on the command line, by the same conversion as the definitions
  file; a value that is not TOML is the text it was. A quoted value loses
  its quotes (`k="x"` gives the text `x`), a date (`1979-05-27`) is refused,
  and `nan` and `inf` read as numbers that are not finite, which a method
  refuses as a number.
- `--judged <lens>=good|bad` and `--reason <lens>=<reason>`, on every
  command and repeatable (all must hold), select the units by the standing
  judgement of a lens, read by the same rule as a rate of the lens with the
  default `last`; the line `slice:` names them. The units of `--reason`
  are the units `by-reason` counts under that reason for a rate metric
  with the default rule. A condition no unit
  of the slice holds selects nothing without an error, and `report` says so
  on a line.
- `by-reason` takes `keys` (derived keys allowed) and `min_units`: under
  each reason, a part for each value of each key with the count of its
  units, ordered and folded as in `by-factor`; the parts of a key add up to
  the units of the reason.
- A trial may name its case (`"case"`, an optional key of the records file,
  version 1). The method `paired` pairs the units of two groups by the case
  of their latest trial (of several units of a case in a group, the latest
  stands, and the rule is printed): the counts of the pairs, the difference
  of the two rates over the pairs with the Newcombe interval for paired
  proportions, the exact sign test on the discordant pairs, and with
  `value_metric` the median of the per-case ratio and its bootstrap
  interval. For groups assigned by an experiment and from `min_discordant`
  (10) discordant pairs on, it concludes `better`, `worse` or
  `no_difference_shown`. A records file without `case` reads as before, and
  `paired` says that no case is recorded.
- `runchart agree --lens A --lens B` and the method `agreement`, of a fifth
  input shape (two lenses over the units both judged): the table of the
  verdicts and the units one lens only judged, the observed agreement with
  its Wilson interval, Cohen's kappa with its large-sample interval, the
  agreement on good and on bad apart, and the rate of each lens. Below
  `min_units` (20) units judged by both, or with a lens whose verdict does
  not vary, kappa is missing with the reason.
- `rounds`, a method for a rate metric: the units by the round of their
  first good verdict (up to `max`, then later, never, and no judgement; the
  rows add up to the units), the median round, and the share passed by
  round `by` with its interval. `distribution`, a method for a value metric:
  the units at each whole value, folded above `max`, with the cumulative
  share.
- A value metric counts the trials of a unit (`of = "@trials"`) or the
  judgements of a lens on it (`of = "@judgements"` with `lens`); a count is
  never absent. A trial whose `values` holds `@trials` or `@judgements` is
  unread: the two names are kept for these counts. Any other name, one
  starting with `@` too, is a named value as before.

### Changed

- For library users: `Trial` gained `case`; `Facts.trials` holds each trial
  with where it was read (`ReadTrial`); `InputSummary` gained
  `repeated_trials` and `conflicting_trials`; `ValueOf::from_name` takes the
  lens (`Option<Lens>`) and fails with `ValueOfError`; `ValueOf` gained
  `Trials` and `Judgements`, `Shape` gained `Lenses` and `Analysis` gained
  `Lenses`; `RateInput` gained `rounds` and `ComparedGroup` gained `latest`.
- `by-factor` lists the values of a key by their count, most units first,
  with `not recorded` and the folded part last; the spread of a key is taken
  over the values shown, without those two.
- `bootstrap-change` and `utility` read the rate and each value over the
  units of a group that have both; each group's part gives `units judged`,
  `units carrying the value` and `units with both`, and the rate counts, the
  means, the draws and the count compared with `needed` rest on the units
  with both. When the value is given and a group has no unit with both,
  `utility` draws no rate: the difference, the utility and the
  probabilities are missing with the reason.
- A record that holds a condition whose key starts with `@` is unread: the
  mark is kept for the derived keys.
- A unit is selected by the period and the group of a slice as a whole, at
  its latest trial, so it is in exactly one period and one group.

### Fixed

- A trial id seen twice no longer stops every command. The first trial of
  an id stands; a later line with the same id is an unread line, reported
  with its file and line, `the same trial again` when it repeats the first
  exactly or `another trial with the id of line N` when it does not, and
  the command exits with 3. It is left out before costs are joined by run
  key, so it moves no cost. The line `input:` and the count on the error
  stream add how many of the unread lines are each kind, and the JSON
  `input` gains `repeated_trials` and `conflicting_trials` (left out when
  0). The rules of an id are stated once, in the doc of the records file.
  The library keeps `Records::new`, which refuses a duplicate id outright,
  beside `Records::keeping_first`.
- `compare` reads the cost over the units of each group that have both a
  verdict and the cost, as `utility` and `bootstrap-change` do; the same two
  groups now give the same ratio of medians and change of the mean in all
  three. A line (and the JSON key `cost_units`) says how many units of each
  group that is. Before, a unit with a cost and no verdict entered the cost
  lines of `compare`.
- A number is printed by its unit alone. Two figures that would print alike
  were printed in full (such as `-2.913828495128412pt`) even when they had
  nothing to do with each other. `value-window-rule` now says in a note when
  its median and its limit print alike and differ, with the digits that tell
  them apart.
- The lower limit of an XmR chart is never below 0, where no value can go:
  it is held at 0, and the chart says so (`lower_held_at_zero`, a note of
  `xmr`). The JSON key `limits.lower` is now held at 0; the new key
  `limits.lower_computed` carries the limit as computed, the value `lower`
  had before.
- A ratio that is not 1 and would print as `1.000` (an odds ratio per second,
  for one) is printed with the fewest decimals, up to 12, that show which
  side of 1 it is on.
