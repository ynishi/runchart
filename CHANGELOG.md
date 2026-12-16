# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `examples/hooks/record.py`: an example hook of an agent runtime that
  appends records while an agent works (a trial and a judgement for each
  tool call, a trial for each stop of a sub-agent (the agent is the unit)
  with the verdict its last message states, a judgement for an interrupted
  prompt), with sample inputs and a test that reads what it writes.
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
  place (`domain::group`). A metric with no counted unit in any group is
  left out of the text and named in a closing line (below).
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
- A CUSUM of a rate watches the upper side, the lower side or both
  (`side = "upper" | "lower" | "both"`, with `p1` and `p1_lower`), each side
  with its own statistic, signals and restart; a rate to detect left out
  with `side` is the odds of failure doubled (upper) or halved (lower).
  Beside its count of signals a CUSUM gives the count of false signals
  expected at the in-control average run length of each side (computed by
  the Markov chain of the statistic) and whether the count is within the
  99% Poisson quantile of it (`false signals expected`, `false signals at
  most`, `signals against chance`; JSON `false_signals`, `sides`).
- The p chart, for a rate grouped by `@day`, `@week` or `@month`
  (`period = "@week"` in a `[[chart]]`): the centre is the pooled rate of
  the reference periods, each period has its own three-sigma limits from
  its own count, clipped to 0 and 1, and a period with fewer units than
  `min_units` (20) is shown and not judged. A baseline whose units were all
  judged good (or all bad) has no variation and is refused (`cannot be
  charted: the baseline has no variation …`, `ChartError::NoVariation`):
  its limits would be the centre itself, and one unit off it would signal.
- `chart --metric <ID>`: the default chart of one metric without a
  definitions file (the CUSUM of the upper side for a rate, XmR for a
  value), with `--param` for what a definition would set and the baseline
  of `--baseline-until` or `--baseline-first`. By default the baseline is
  a tenth of the series, at least 100 and at most 1000 points of a CUSUM
  and at least 20 and at most 100 of XmR, or the first 12 periods of a p
  chart, or half the series when it holds fewer than twice as many, never
  under what the method needs (20 points for a CUSUM that takes `p0` from
  it, 8 for XmR, one period for a p chart); a shortened baseline says so on
  the line `baseline:` (`shortened from 100 to 37: the series has 74
  points; fix it with --baseline-first or --baseline-until`, JSON
  `baseline.shortened_from`), and a series too short for it says how to
  give one. The same chart in a definitions file prints the same, but for
  the words that name what to change: both are built by one constructor
  (`ChartDefinition::from_keys`), and the keys that exclude each other are
  refused in the same words from both.
- Every chart states its baseline: the points (or periods) of its
  reference, their first and last moment, and the centre they gave (JSON
  `baseline`).
- The reference value of a CUSUM side may be `a/m` (`k used` above 0.5 is
  possible): when `1/round(1/k)` does not lie strictly between the two
  rates of the side (a lower side at a `p0` above about 0.6, or two rates
  close together on one side of 0.5), the smallest grid `m` up to 1000 with
  an `a/m` between them is taken, and a side for which none exists is
  refused (`ChartError::NoReferenceValue`) instead of being designed so that
  it can never detect its shift.
- Dated events: an events file (TOML, version 1: `name`, `at`, an optional
  `note` and an optional `scope` of one condition) given with `--events`.
  `chart` lists the events in each chart's series and those within
  `--event-window` (7 days) before its first signal, and with `--signals`
  before each signal and episode. `compare --around <NAME>` reads the units
  before an event against the units from it on, and `compare --split-at
  <MOMENT|DATE>` the same at a moment given as it is: one reading a
  moment, with the units and the time of each side, figures and no verdict,
  said to be records split after the fact. The split is the one `--until`
  and `--since` make, so both give the figures of the same split by dates.
- `utility` and `bootstrap-change` give, for each group, `units left out
  for the value` and `bad among them`, and take `left_out_margin` (0.05);
  `compare` gives the same counts in its cost lines (JSON
  `cost_units.*.left_out`, `left_out_bad`, `cost_problems`). Each value of
  `beside` of `utility` gives the same counts in its part (`units left out,
  reference`, `bad among them, reference`, and the same for `other`), and a
  problem the rule finds there adds to that part the figure `not
  representative`; the conclusion rests on `value_metric` alone.
- Laney's p′ limits for the p chart (Laney 2002): the binomial limits
  widened by the variation between the reference periods, so that periods
  of thousands of units do not all signal. The key `limits` (`"auto"`, the
  default, `"binomial"` or `"laney"`; `--param limits=laney`) chooses; auto
  takes Laney's from 6 judged reference periods (of at least `min_units`
  units) and the binomial below. Laney's limits asked of fewer than 2
  judged reference periods are refused (`ChartError::TooFewForLaney`), and
  so is a scale of 0 (`ChartError::NoScale`). The chart states the limits
  it took (`limits: laney, scale s 8.920 from 8 judged reference periods;
  chosen by auto: …`, `limits: binomial, …`; JSON `limits_used`).
- The default baseline of `chart --metric` grows with the series: a tenth
  of it, held between 100 and 1000 points for a CUSUM and between 20 and
  100 for XmR, and 12 periods for a p chart (it was 100 points, 20 and 4
  periods whatever the series, a sliver of a long one). The line `baseline:`
  says how the count was chosen
  (`(a tenth of the series)`, `(a tenth of the series, at least 100)`,
  `(a tenth of the series, at most 1000)`, `(the default)`; JSON
  `baseline.chosen`). When the rate of failure after the default baseline
  of a CUSUM lies outside the 99% Wilson interval of the baseline's, a line
  says that the baseline is far from the rest of the series and how to give
  one (JSON `baseline.far_from_rest`). XmR and the p chart get no such line
  (known limits, stated in the docs). A baseline given by an option or in
  the definitions file is never changed by these rules.
- `--unread first|all`, on every command that reads records: by default the
  notice of unread lines gives a line a reason, with its count, its first 3
  lines and how many more (`5 lines not read: <reason> (at <file>:7,
  <file>:9, <file>:11 and 2 more)`), and the closing count adds `; --unread
  all lists every line` when lines were left out; `--unread all` lists every
  line as before. The exit code and the JSON `input.unread` do not change.
  A reason is its text word for word, so reasons that carry a trial id or
  a column stay one a line.
- Two derived keys: `@hour`, the hour of the day (`00` to `23`), and
  `@weekday`, the day of the week (`Monday` to `Sunday`), read at
  `--utc-offset` like `@day`, `@week` and `@month` and used wherever a
  condition key is (`--where`, `--by`, the `keys` of a breakdown, a factor
  of `logit`). A breakdown shows their values in clock and week order,
  whatever the counts; the values of every other key stay ordered by their
  count. They recur, so they are no period: the `period` of a p chart
  takes `@day`, `@week` or `@month` only, and an experiment refuses them
  as its condition as it refuses a period.
- `report --by <KEY> --compact`: one row a group with the metrics as
  columns (a rate: good/total, rate and 95% interval; a value: n, median,
  p90 and sum, each as the long form prints it), then the line `over every
  group: …` with the counts of each metric added over its groups. It needs
  `--by` and is text only.
- `--where-value NAME>=N` (and `>`, `<=`, `<`) on every command that reads
  records: only the units whose value is on that side of the bound, with
  `cost`, `duration`, `@trials` or the name of a value. The value of a
  unit is the one a metric of that name reads, the sum over the unit's
  trials (`@trials` is their count). Every comparison given must hold, and
  the line `slice:` names them (`value cost>=10`). A unit with no such
  value is left out, and every command says how many under its line
  `input:`, `units with no value cost to compare, left out by value
  cost>=10: 3`; the JSON gains `input.units_without_value` (`value`,
  `comparison`, `units`), left out when there is none.
- `window-compare` and `value-window-compare` take `split` in place of `n`:
  the units from a moment on against the units before it, for a
  before/after question that has a date and not a count. `split` is a date
  (`split = 2026-12-01`, the start of that day at `--utc-offset`) or a date
  and time with an offset, written without quotes; on the command line,
  `--param split=2026-12-01`. The parts are headed `from` and `before` with
  the moment in UTC, the two sides need not be as large as each other, and a
  split with no unit on one side gives no figure of the difference and says
  which side is empty. A point at the moment is on the side from it on. A
  unit is placed by the moment of its point, the one the windows are
  ordered by: for a rate that is the standing judgement, not the trial
  `--since` and `--until` select by. `n` beside `split` is refused.
- A parameter of a method may be a moment: a TOML date, or a date and time
  with an offset. Before, every date or time was refused as a parameter; a
  time alone and a date and time with no offset still are.
- `analyse` on a rate and `agree` name the units of a cell the lens never
  judges. When the units of the slice lie in several cells and the lens
  judges no unit of some of them, a line under the counts says how many of
  the units with no judgement those are, cell by cell (`of the 5 with no
  judgement, 4 are units of a cell where the lens of the metric judges no
  unit: call 4`), and, when they are more than half of the units, that
  `--cell` reads the cell that is judged. The JSON row gains
  `never_judged_cells` (`cell`, `units`). The counts are unchanged, and a
  slice of one cell prints as before.
- A variable of `logit` that is a value takes `transform = "log"` or
  `transform = "log1p"`: the variable is the logarithm of the value (of the
  value plus 1), for a long-tailed value. Its part is headed `<name> (log)`
  or `<name> (log1p)`, and a unit whose value has no logarithm is left out
  and counted with the units missing a variable.
- `by-factor` takes `bins`, the cut points of a value
  (`bins = { cost = [1, 4, 10] }`; on the command line,
  `--param 'bins={cost=[1,4,10]}'`): the rate for the units in each range
  between them, headed by its bounds (`cost < 1`, `cost >= 1 and < 4`,
  `cost >= 10`), lowest first, then the units without the value, and the
  highest rate minus the lowest over the ranges. A value at a cut point is
  in the range above it, as `--where-value NAME>=N` keeps it. A range with
  no unit has no row. The cut points are numbers, each above the one
  before; a value named in `split` (the split at the median) or in `keys`
  too, and a count such as `@trials`, are refused. The ranges are rows of `by-factor` only: `--by` and the other
  breakdowns do not take them.
- The usage export may state a run that used nothing: a line with the run
  and no `model` (`{"v":1,"run":"…"}`) makes the run known and adds
  nothing to its cost, so a run with no other line costs 0. A run with no
  line still has no cost. Tokens on a line with no model are not read.
- A price table may leave out a price of a model (`input`, `output`,
  `cache_read`). The price is needed only by a run that used tokens of
  that kind; such a run has no cost and is listed with the key, the model
  and the first line of the usage that needs it.

### Changed

- `domain::slice` gained `ValueBound`, `Relation`, `ValueBoundError`,
  `Slice::with_value` and `Slice::without_value`; `InputSummary` gained
  the field `without_value`, and a use case takes the account of its
  result from `Input::account`.
- The refusal of an unknown key that starts with `@`, and of a recorded
  condition that starts with it, lists the five derived keys (`@day,
  @week, @month, @hour and @weekday`) where it listed three.
- `domain::group::grouping` takes a `GroupOrder`; `DerivedKey` gained
  `Hour`, `Weekday`, `PERIODS`, `is_period`, `period_from_name`, `turn`
  and `listed`, and `DerivedKey::ALL` holds five keys; `ChartError` gained
  `NotAPeriod`.
- `infra::view` and `app::usecase` are each a directory with one file a
  command (`report`, `chart`, `compare`, `analyse`, `agree`), one for what
  the commands share, and one for the tests. No item, output or public path
  changed: the module root gives every name out as before.
- A value of a metric below 0.1 is printed with three significant figures
  (`0.00400`, `0.000400`) where it had three decimals (`0.004`, `0.000`):
  the median, the largest, the sum, the mean and the 90th percentile of
  `report`, the centre and the limits of an XmR chart, and the total of the
  costs that reached no trial. A value at or above 0.1 and a value of 0
  print as before, and the JSON is unchanged.
  The figures of an analysis kept the decimals of their unit then; the next
  entry changes that.
- A value of a metric in a finding is printed as `report` prints it: below
  0.1 with three significant figures (`0.000400` and `0.00400` where both
  read `0.000`). These are the figures of `summary` and of the parts of
  `value-by-factor`, the medians of `value-window-compare`, the median and
  the limit of `value-window-rule`, the median of a value split by
  `by-factor`, the median of `distribution`, the mean of the value in the
  parts of `bootstrap-change` and `utility`, and the centre, the limits and (on the linear scale) the
  ranges of `xmr`. In the JSON of `analyse` their `unit` is `amount` where
  it was `number`; the numbers are unchanged. A statistic of a method (a
  CUSUM statistic, a kappa, a utility) keeps `number` and its three
  decimals. The note of `value-window-rule` on a median and a limit that
  print alike follows the same rule. `domain::analysis::Unit` gained the
  variant `Amount` and `Unit::decimals_of`, and the module the constants
  `AMOUNT_FIGURES` and `MAX_AMOUNT_DECIMALS`; a `match` on every unit needs
  the new variant.
- `domain::metric` gained `NeverJudged`, `Metric::never_judged` and
  `never_judged_by_either`; `AnalysisRow` and `AgreementReport` gained the
  field `never_judged`.

- The output of every existing chart: its text gains a line `baseline: N
  points, from <first> to <last>; centre <c>` (of a p chart, periods), and
  every CUSUM gains the line `false signals expected by chance at the
  average run length reached: …` before its line of signals. Its JSON row
  gains `baseline` (`points`, `first`, `last`, `centre`, and
  `shortened_from` for a shortened default) and, for a CUSUM, `sides` (one
  entry a side) and `false_signals`; the finding of the `cusum` analysis
  gains the figure `sides` and the figures `false signals expected`, `false
  signals at most` and `signals against chance`. A reader that matches
  whole lines or whole documents of `chart` has to allow for them.
- A baseline until a moment (`reference = { until = … }`,
  `--baseline-until`) is the units strictly before the moment, as `--until`
  reads it, for every chart: a unit at the moment is looked at (it was in
  the baseline of a CUSUM and of XmR), and a p chart takes the periods that
  end at or before the moment.
- The error texts of a chart's keys are those of `chart --metric --param`
  in the definitions file too: a period, side or scale of another name
  reads `the method chart takes … under "<key>"`, and `"p0" and "arl0"
  need "p1" or "side"`.
- For library users: `Coverage` has private fields with accessors and a
  checked `Coverage::new`; `FalseSignals`, `RateChart` and `PeriodLimits`
  have private fields with accessors of the same names; `PChart::of`
  returns a `Result`; `ReferencePeriod` gained `Default` (of a
  `DefaultCount`), `ValueChart` and
  `PChart` gained `default_baseline`; `ChartError` gained `NoReferenceValue`
  and `NoVariation`; `ChartParamsError` gained `Keys`; `CusumSpec`,
  `PeriodSpec` and `Scale` gained `from_params`, and `DerivedKey` gained
  `from_name`; `Params` gained `has`.

- For library users: `RateChart` holds its sides
  (`sides: Option<Watch<Box<SideChart>>>`, each with its design, statistic,
  signals, statistic at the end and `FalseSignals`), with `design()` and `side()` in place of the fields
  `design`, `statistic` and `end_statistic`; `CusumSpec` holds a
  `Watch<Shift>` (`CusumSpec::new` and `from_definition` still build the
  upper side); `CusumDesign` gained `side`; `RateRule` gained
  `LowerAboveLimit`, `PeriodAbove` and `PeriodBelow`; `Chart` gained
  `Period(PChart)` and `ChartMethod` gained `PChart`; `ValueChart` and
  `RateChart` gained `reference_range`; `Drawn` gained `range`;
  `ChartReport` gained `events`; `Evidence` gained `Unrepresentative`;
  `CostUnits` gained `left_out` and `left_out_bad`; `CompareKind` gained
  `ApartInTime`; `DefinitionsError` gained `PeriodCondition`;
  `UseCaseError` gained `Chart`, `UnknownEvent` and `SplitOutside`.
- `compare --metric` and `--cost` no longer need `--by` at parse time:
  they name what `--by`, `--around` or `--split-at` compare, and are refused
  with a message without one of them.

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
- A metric with no counted unit in the slice (with `--by`: in any group),
  such as a cost or a duration the records do not hold, is left out of the
  text of `report` and named in one closing line, `metrics left out, no
  unit of the slice counted: duration v1 (--json gives them)`; the JSON
  keeps its rows. A reader that matched its line has to read the closing
  line.
- For library users: `ChartDefinition` and `Drawn` gained `origin`
  (`ChartOrigin`) and `ChartDefinition::from_keys` takes it;
  `DefinitionsError::ReferenceTooShort` gained `origin`; `ChartError`
  gained `TooFewForLaney` and `NoScale`, and `words` and `settings`;
  `ChartKeysError::MinUnitsWithoutPeriod` became `PeriodKeyWithoutPeriod {
  key }`; `DEFAULT_BASELINE_RATE`, `DEFAULT_BASELINE_VALUE` and
  `DEFAULT_BASELINE_PERIODS` are `DefaultCount`s; `DefaultBaseline` gained
  `chosen` and `far`; `PeriodSpec` gained `limits` and `with_limits`,
  `PChart` gained `limits_used`, and `PeriodLimits` gained `spread`;
  `estimate` gained `wilson_at` and `Z_99`; `Counts` adds; `unread_text`
  takes an `UnreadListing`, and `report_by_compact_text` is new.

### Fixed

- A chart that is refused or shortened names what to change where it came
  from. A chart of `chart --metric` said `change the period in the
  definition` with no definitions file in use; it now says `change it with
  --baseline-first or --baseline-until` (of a p chart `…, or --param
  period=`), and a chart of the definitions file `change "reference" of
  the chart in the definitions file` (of a p chart `"reference", or
  "period"`). A chart that cannot be drawn for a reason of its baseline or
  its limits ends its reason (JSON `reason` too) with the same words. The
  note of the `cusum` and `xmr` analyses on a reference too short names
  the parameter, `reference = { first = N }`.
- `utility` no longer concludes over a reading that left out every bad unit
  of a group for want of the value: when the units judged that carry no
  value are every bad unit of a group, or move a group's rate by more than
  `left_out_margin`, the evidence is `unrepresentative` (text `not
  representative: <reason>; no conclusion`), the figures are given, and
  there is no conclusion. `bootstrap-change` and the cost lines of
  `compare` apply the same rule (`LeftOutRule`, one place). A value missing
  evenly over good and bad units changes nothing. "More than the margin"
  is decided on the counts in whole numbers, the margin read to a
  millionth, so a shift of exactly the margin (0.75 against 0.7 at 0.05) is
  not a problem.
- An experiment whose condition is a key derived from the time (`@day`,
  `@week`, `@month`) is refused at reading the definitions, with the reason
  and the way to compare the periods (`compare --by @week`). An experiment
  whose two groups do not overlap in time at all is reported with the time
  of each group, a note, and no verdict (JSON assignment `apart_in_time`),
  and an analysis of it reads its groups as not assigned.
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
- `logit` no longer calls a fit separated because a fitted probability is
  next to 0 or 1 or a coefficient is large: a unit far out on a long-tailed
  variable did that, though the likelihood had its maximum, and the fit was
  withheld as `a sign of complete separation`. A fit is now given whenever
  the Newton steps shrink to nothing, which they do at a maximum and do not
  under separation. Separation is told from its definition: a variable that
  separates the good units from the bad on its own is found before the fit
  and named with its bound and the counts (`separation by integration: all
  30 units with workflow = integration are good (50 good and 25 bad units
  fitted)`), and variables that separate the units completely together are
  told by the coefficients that do so. A fit that did not converge with
  neither proof says that, and names the variable whose coefficient grew
  largest. The reason `the fit does not converge: a sign of complete
  separation` is gone.
- The notice of unread lines gave an entry of its own to every line that
  reused the id of an earlier trial, because its reason names the id and
  the line of the first trial: on records with many such lines the default
  notice was as long as `--unread all`. Such lines are now one entry for
  each of the two kinds (`4 lines not read: another trial with the id of an
  earlier one; … (at <file>:9 (the id t0 of line 1), … and 1 more)`), each
  line named with its id and the line of the trial that stands. A line of
  the JSON `input.unread` gains `kind`, the text the notice counts it by;
  its `reason` is as before, and so are `--unread all` and the exit code.
  `Unread` gained `kind` (`UnreadKind`) and `group`, and the names of the
  two kinds are `SAME_TRIAL_AGAIN` and `OTHER_TRIAL_UNDER_THE_ID`.
- `examples/hooks/record.py` wrote the trial of a sub-agent under the
  agent's id each time the agent stopped. An agent that is sent a further
  message stops again, so the later lines were other trials under a used
  id: not read, and every command on such records exited with 3. The agent
  is now the unit, and each stop is a trial of it with an id of its own
  (the agent's id, `@`, the time to the microsecond); a judgement of
  `review` names that trial.
- A variable of `logit` given as a condition with `equals` left out every
  unit that does not record the condition, where the doc said such a
  variable is 1 for the text and 0 otherwise: a variable meant as "of this
  kind or not" lost the units it was to be compared with. Such a unit now
  counts as 0, as the doc said, and a note of the finding says how many of
  the units fitted do not record the condition. `absent = "left out"` in
  the variable leaves them out as before, counted with the units missing a
  variable, for records where a unit without the condition is one whose
  kind is not known. The figures of a `logit` with such a variable change
  on records where some units do not record its condition.
- A breakdown by `@day`, `@week` or `@month` (`report --by`, `by-factor`,
  `value-by-factor`, `by-reason` with `keys`) showed its rows most units
  first, so the dates were out of order and the figure could not be
  followed from one period to the next. The rows of every key derived from
  the time are now in the order of time: the periods from the earliest, as
  the hours and the weekdays already were in theirs. A recorded condition
  keeps its order, most units first, and so do `min_units` and the row of
  the units without the key. `DerivedKey::turn` now gives a period its
  place too and returns `Option<i64>`, and `GroupOrder::of` gives `InTurn`
  for all five derived keys.
- A date given at `--utc-offset` (`--since`, `--until`, `--split-at`, the
  `split` of a window method, a date of the events file) was printed back
  in UTC: a date at `+09:00` read as 15:00 of the day before, with `Z`, and
  nothing in the line said it was the same moment. Every moment of the
  output, in the text and in the JSON, is now written at the offset of the
  command with the offset in it (`2026-01-02T00:00:00+09:00`): the line of
  the slice, the heading and the two spans of a before/after reading, the
  headings and notes of the window methods, the points, baselines, signals
  and events of a chart, and the refusal of a period whose start is not
  before its end. With no offset the output is as it was, in UTC with `Z`.
  A reader of the JSON that took the moments to end in `Z` under an offset
  finds the offset there instead. `Timestamp::at_offset` is the one place a
  moment is written as text, `infra::time::format` takes the offset, and
  `PeriodError` gained `offset`.
- A probability too small for its four decimals was printed `0.0000`, as
  if it were none, and one too near 1 as `1.0000`, as if it were certain:
  the p value of a `logit` coefficient far from zero read so. A probability
  that would print `0.0000` is now `< 0.0001`, and one that would print
  `1.0000` is `> 0.9999`, in every figure that is a probability and in the
  ends of an interval of one. A number worked out as exactly 0 or 1 is
  printed as the bound as well, since a tail too small for a number is
  worked out as 0: a p value that is 1 because nothing differs now reads
  `> 0.9999`. The words of the conclusion of `decision` name their
  probability the same way, with four decimals where they had three. Every
  other probability is printed as before, and the JSON holds the number as
  it did. `domain::analysis::probability_text` is the one place a
  probability is written as text.
- When no metric counted a unit of the slice, `report` printed the names
  of the metrics left out and nothing more: a slice whose units carry no
  judgement and no value printed the same as a slice that holds no trial,
  so a wrong name after `--cell` or `--where` could not be told from
  records written without a verdict. `report` and `report --by` now state
  the units the slice holds before the figures (`units of the slice: 2`;
  `units of the slice: 0 (the slice selects no unit)` when it holds
  none), and the closing line gives the counts of each metric left out
  that reads some units (`review v1 (units 2: counted 0, no judgement 2,
  absent value 0)`), which say what its units lack. The JSON of the two
  gains `units` beside `slice`. `report --by` on a slice that holds no
  unit no longer says `no metric is defined`. `Report` and `ByReport`
  gained `units`, and `Slice::unit_count` counts them.
- A value chart on the linear scale, the default, found points to look at
  all along ordinary records of a value with a long right tail (a
  duration, a cost), and did not name the log scale, which is made for
  that shape: the limits of the linear scale sit close to the centre
  against the tail. A chart on the linear scale now reads its count of
  points to look at against what chance gives (0.016 a point, the three
  rules on independent normal values, at the 99% quantile of the count);
  when it is above, it draws the same series and baseline on the log scale
  and reads that count the same way. Above on the linear scale and within
  on the log scale, the chart has a note of the two counts after its
  points to look at, which names the log scale (`--param scale=log`, or
  `scale = "log"` in the definitions file); the finding of `xmr` has the
  same note, and the JSON row of the chart gains `log_scale`. The limits
  and the points to look at are not changed. A count above chance on both
  scales (a short baseline, a level that moved) has no note, and neither
  has a chart whose points to look at are values of 0, which the log scale
  leaves out. The note is a pointer: a long-tailed value on a short series
  can go without it, and now and then values that vary evenly get it by
  chance. `ValueChart` gained `log_scale` (`LogScaleReading`), and
  `XMR_CHANCE_RATE` is the rate.
- `analyse --method xmr` stopped with `the method xmr needs the key
  "reference"` where `chart --metric` drew the same chart with a default
  baseline, and the message did not say what a value of the key looks
  like. `xmr` now takes the default baseline of a chart of a value when
  `reference` is left out (the first tenth of the series, at least 20 and
  at most 100 points, or half a series shorter than twice that), and its
  finding says so in a note with the count it took and the key that fixes
  it (`reference = { first = N }`). `runchart methods` names the key and
  the default in the line of `xmr`. A `reference` that is given is read as
  before. `cusum` still asks for `p1` and for a `reference` or `p0`.
  `DefaultBaseline::chosen_words` writes how the count of a default
  baseline was chosen, for the line of a chart and the note. The three
  default counts (`DEFAULT_BASELINE_RATE`, `DEFAULT_BASELINE_VALUE`,
  `DEFAULT_BASELINE_PERIODS`) moved to `domain::chart`;
  `domain::definitions` still gives them under the same names.
- `compare` printed the difference of two rates as a proportion with no
  unit (`+0.333`), where the methods of `analyse` print the same
  difference in percentage points (`+33.3pt`): side by side the two
  figures read a hundred times apart. `compare`, with `--by`, `--around`
  and `--split-at` too, now prints the difference and the ends of its
  interval in points with the unit (`difference (b - a): +2.5pt  95%
  [-1.0pt, +6.0pt]`). The rates stay proportions. In the JSON the
  `difference` of a row keeps its `value` and `interval` as proportions
  and gains `unit` (`proportion`), so both documents name the unit of the
  figure they give. A reader of the text that took the difference as a
  proportion has to take it in points.
- The help showed the value of `--where-value` as `<NAME>=N>`: the name of
  the value was `NAME>=N`, and the help puts a name between angle
  brackets, so it read as `<NAME>` followed by `=N>`, a form the option
  does not take. The value is now named `BOUND`, and the text of the
  option says what a bound is (`NAME>=N`, `NAME>N`, `NAME<=N` or
  `NAME<N`) and that it goes in quotes for the shell (`'cost>=10'`). The
  option reads what it read.
- The trial `examples/hooks/record.py` writes for a sub-agent carried no
  duration, and a judgement only when the agent's last message holds a
  line of one fixed form, so the cell of the sub-agents held trials that no metric
  counted. The hook now takes the event `SubagentStart` as well: it writes
  no record for it and notes the time of the start beside the records, in
  `<records file>.starts` (the agent's id and a time). The trial of the
  stop that follows carries the seconds since that start as its duration,
  or `duration_ms` of the stop when the runtime gives one. A stop that
  follows a stop with no start between them has no duration. The doc of
  the hook says what a stop tells of the outcome, which is nothing, and
  what the one verdict it writes for a sub-agent means; no new verdict is
  made from the stop. Register `SubagentStart` to get the durations;
  records written without it are read as before.
- `examples/hooks/record.py` made the reason of a bad judgement from the
  first words of a text of the runtime: of the error of a tool call, and
  of the reason of an interrupt. Texts that begin alike got one label
  whatever they meant, a text that begins with a word of no meaning got
  that word, and an error that begins with a path, a host or an address
  of the machine it ran on put that into the records, to go wherever a
  report of them goes. The reason is now a word of a fixed list: for a
  tool call that failed, `interrupted` or the kind of the failure
  (`timeout`, `rate-limit`, `network`, `denied`, `too-large`,
  `not-found`, `invalid-input`, `exit-code`, or `error` for none of
  these), decided from the first line of the error and holding no part of
  it; for an interrupted prompt, `interrupted`. The doc of the hook lists
  the kinds and the words that decide each. Records written before keep
  the labels they have. Their bad judgements of `tool-ok` and
  `uninterrupted` may hold a part of an error or of a reason, a path
  among them: put `error` in place of their `reason`, or leave those lines
  out, before a report of them is shared.
