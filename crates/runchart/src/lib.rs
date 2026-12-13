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
//! # Glossary
//!
//! - **Trial**: one run of a piece of work, with its cell, its conditions,
//!   its cost, its time and any other named values (a wait in a queue, the
//!   size of a brief).
//! - **Unit of work**: what is counted as one independent observation. A unit
//!   may have several trials (work that was run again); a rate counts units.
//! - **Case**: the piece of work a trial is an instance of, when the same
//!   work is done under two conditions (the same task given to two models);
//!   two groups are paired by it.
//! - **Cell**: the kind of work a trial did. A free label; the order in which
//!   cells ran is held nowhere.
//! - **Condition**: an attribute of a trial, such as the model or the group
//!   of an experiment.
//! - **Lens**: who or what judges: a reviewer, a test run, a merge.
//! - **Judgement**: the verdict (good or bad) of one lens on the output of a
//!   unit or of a trial; a bad verdict may carry its **reason**, a short
//!   label.
//! - **Metric**: a definition, with an id and a version, of what is measured:
//!   a rate (the proportion of units a lens judged good) or a value (a cost,
//!   a time, or any named value).
//! - **Series**: a metric applied to the records: one point a unit, in order
//!   of time, with the counts of what was counted and what was left out.
//! - **Slice**: the whole, or the part of it with a given cell, conditions
//!   and period of time.
//! - **Derived key**: `@day` (`YYYY-MM-DD`), `@week` (the ISO week,
//!   `YYYY-Www`) and `@month` (`YYYY-MM`), read from the time of a unit's
//!   latest trial at an offset from UTC (`--utc-offset`, UTC by default),
//!   and used wherever a condition key is ([`domain::period`]).
//! - **Baseline** and **standing**: the line a rate is read against, and
//!   where the rate's interval lies: at or above, below, or cannot tell.
//! - **Chart**: whether a series is in control or shows a signal, against
//!   limits fixed from a declared reference period.
//! - **Experiment**: a hypothesis declared before the work: two groups, a
//!   metric, and the count each group needs before a verdict.
//! - **Analysis**: a method of the registry run on a metric or an experiment;
//!   it answers with a finding: whether the data was enough, labelled
//!   figures, and a conclusion in words only when it was.
//!
//! # Example
//!
//! A records file is JSON Lines, a trial or a judgement a line
//! ([`infra::facts_jsonl`] has the form, with the optional keys `values`,
//! `reason` and `case`, and states the rules of an id: a trial id is unique
//! over all the files given to one command, the same trial written again is
//! ignored with a notice, and another trial under a used id is not read).
//! `examples/hooks/record.py` in the repository is a small script that writes
//! such a file while an agent works, called as a hook of the agent runtime:
//!
//! ```text
//! {"v":1,"kind":"trial","id":"t-1","unit":"task-1","cell":"implement","at":"2026-12-12T09:00:00Z","cost":0.42}
//! {"v":1,"kind":"judgement","lens":"review","unit":"task-1","verdict":"good","at":"2026-12-12T09:40:00Z"}
//! ```
//!
//! From the command line:
//!
//! ```text
//! $ runchart report records.jsonl
//! slice: whole
//! input: 2 lines read, 0 unread
//! review v1: 1/1  rate 1.000  95% [0.207, 1.000]  baseline 0.800: cannot tell  (units 1: counted 1, no judgement 0, absent value 0)
//! cost v1: n 1  median 0.420  max 0.420  sum 0.420  mean 0.420  p90 0.420  (units 1: counted 1, no judgement 0, absent value 0)
//! duration v1: n 0  median -  max -  sum -  mean -  p90 -  (units 1: counted 0, no judgement 0, absent value 1)
//! ```
//!
//! From a program:
//!
//! ```no_run
//! use runchart::app::usecase;
//! use runchart::domain::slice::Slice;
//! use runchart::infra::{facts_jsonl::JsonlFacts, view};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let facts = JsonlFacts::new(vec!["records.jsonl".into()]);
//! let input = usecase::load(&facts, None)?;
//! let definitions = usecase::definitions(None, &input.records)?;
//! let report = usecase::report(&input, &definitions, &Slice::whole());
//! print!("{}", view::report_text(&report));
//! # Ok(())
//! # }
//! ```
//!
//! # Where things are
//!
//! | topic | module |
//! |---|---|
//! | trials, judgements, absent values | [`domain::fact`] |
//! | the whole and its parts | [`domain::slice`] |
//! | the day, week and month of a trial, offsets from UTC | [`domain::period`] |
//! | the groups of a condition, their order and folding | [`domain::group`] |
//! | metric definitions and series | [`domain::metric`] |
//! | the interval of a rate, the standing against a baseline | [`domain::estimate`] |
//! | control charts and their methods | [`domain::chart`] |
//! | comparing two groups, experiments | [`domain::compare`] |
//! | analyses, their result form and the list of methods | [`domain::analysis`] |
//! | what the user defines | [`domain::definitions`] |
//! | the use cases and their ports | [`app::usecase`], [`app::ports`] |
//! | the records file | [`infra::facts_jsonl`] |
//! | the export of costs | [`infra::tokenprobe_export`] |
//! | the cost from token usage and a price table | [`infra::usage_prices`] |
//! | the definitions file, with `[[analysis]]` | [`infra::definitions`] |
//! | text and JSON output | [`infra::view`] |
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
//!
//! # Command line
//!
//! ```text
//! runchart report  <RECORDS>... [options] [--by <KEY> [--min-units <N>]]
//! runchart chart   <RECORDS>... [options] [--signals [--episode-gap <N>]]
//! runchart compare <RECORDS>... [options] [--experiment <NAME>]
//! runchart compare <RECORDS>... [options] --by <KEY> --reference <VALUE> --other <VALUE> --metric <ID> [--cost <ID>]
//! runchart analyse <RECORDS>... [options] [--compact]
//! runchart analyse <RECORDS>... [options] --method <NAME> --metric <ID> [--param <KEY=VALUE>]...
//!                                         [--by <KEY> --reference <VALUE> --other <VALUE>] [--compact]
//! runchart agree   <RECORDS>... [options] --lens <LENS> --lens <LENS> [--method <NAME>] [--param <KEY=VALUE>]...
//! runchart methods
//!
//! options:
//!   --definitions <FILE>   the definitions file (TOML); without it, a rate for
//!                          each lens in the records, cost, duration, and a
//!                          value for each named value in the records
//!   --costs <FILE>         an export of costs, joined to trials by the run key
//!   --cost-key <KEY>       the key of an export line that holds its cost
//!   --usage <FILE>         a usage export (tokens by run and model), priced
//!   --prices <FILE>        with this price table; both or neither, not with --costs
//!   --cell <CELL>          only trials of this cell
//!   --where <KEY=VALUE>    only trials with this condition (repeatable); a
//!                          derived key (@day, @week, @month) is read at the
//!                          unit's latest trial
//!   --judged <LENS=good|bad>
//!                          only units whose standing judgement of the lens
//!                          (always the latest) has this verdict (repeatable)
//!   --reason <LENS=REASON> only units whose standing judgement of the lens
//!                          (always the latest) is bad with this reason
//!                          (repeatable)
//!   --since <MOMENT|DATE>  only units whose latest trial is at or after this
//!                          RFC 3339 moment, or the start of this date
//!   --until <MOMENT|DATE>  only units whose latest trial is before it
//!   --utc-offset <OFFSET>  the offset (+09:00, -05:00, Z) the derived keys and
//!                          the dates are read at; UTC by default
//!   --json                 one JSON document instead of text
//! ```
//!
//! A unit is in a period whole: its time is that of its latest trial in the
//! slice, so it is in exactly one day, week and month, and `--since` and
//! `--until` keep or leave out all its trials. The keys `@day`, `@week` and
//! `@month` are derived from that time and can be used wherever a condition
//! key is: `--where`, `--by` of `report`, `compare` and `analyse`, the `keys`
//! of `by-factor`, `value-by-factor` and `by-reason`, the condition of an
//! experiment. A
//! record that holds a condition starting with `@` is reported as unread.
//!
//! `--judged` and `--reason` select the units by what a lens judged, so the
//! other metrics of those units can be read: the standing judgement of the
//! lens for a unit is the one a rate of the lens reads by default (the
//! latest of its judgements of the unit and of its trials); the selection
//! always reads the latest, whatever rule a metric gives, and a unit the
//! lens did not judge is left out. Every condition given must hold, and the
//! line `slice:` names them (`judged review=bad`, `reason review=spec`). The
//! units `--reason review=spec` selects are the units the method `by-reason`
//! counts under `spec` for a rate of `review` with the default rule (the
//! latest stands); for a rate whose rule is `first` they can differ. A
//! condition that no unit of
//! the slice holds selects nothing, without an error: `report` then shows
//! units 0 and a line `no unit of the slice was judged so: <condition>`.
//!
//! - `report` prints each metric's figure over the slice: a rate with its
//!   count and interval, a value with its count, median, largest, sum, mean
//!   and 90th percentile, and from 10 units the share of the sum carried by
//!   the largest tenth of the units. With `--by <KEY>` it prints every metric
//!   for each value of the key, one line a metric and value, the values
//!   listed by their count of units, then the units without the key, then
//!   with `--min-units <N>` one row folding the values of fewer units; the
//!   heading says the groups were split after the fact, and for each metric
//!   the rows add up to the units of the slice.
//! - `chart` prints each defined chart's state on a line of its own; a chart
//!   in control says that nothing calls for action, and a chart whose
//!   reference period holds too few points says that the period in the
//!   definition has to change. A chart goes on after a signal: its state
//!   names the first signal, and a line `signals: N, latest at point …; at
//!   the end: …` gives how many there were, the latest one and the state at
//!   the end of the series, in the chart's own words (a rate chart `in
//!   control, statistic …` or `in a signal …`, a value chart `in control` or
//!   `a point to look at …`). The lower limit of
//!   an XmR chart is never below 0 (it says when it was held there), and a
//!   chart with `scale = "log"` is drawn on the logarithm of the values,
//!   with the values of 0 left out and counted. With `--signals` each chart
//!   also lists every signal with its point, unit, time and rule (a value
//!   chart: every point to look at), and the episodes: signals with fewer
//!   than `--episode-gap` points (20 by default) between them are one
//!   episode, given by its first, its last and how many. Without the flag
//!   the output is as before.
//! - `compare` prints the defined experiments (all, or the one named), each
//!   with its figures and, once both groups reached the declared count, its
//!   verdict. With `--by` it compares two groups split after the fact on one
//!   metric, and gives figures and no verdict; `--cost <ID>` (only with
//!   `--by`) names a value metric whose ratio of medians and change of the
//!   mean between the groups are shown beside the difference, each named,
//!   read over the units of each group that have both a verdict and the
//!   cost (as `utility` and `bootstrap-change` read them), and a line says
//!   how many units of each group that is. An experiment names its cost in
//!   the definitions file instead ([`infra::definitions`]). `--by @month
//!   --reference 2026-11 --other 2026-12` compares two periods as two
//!   groups split after the fact.
//! - `analyse` runs the `[[analysis]]` tables of the definitions file, each a
//!   method with its parameters on a metric or an experiment
//!   ([`infra::definitions`] has the form, with one example of each input
//!   shape). With `--method` and `--metric` it runs one method ad hoc instead;
//!   `--param` gives its parameters, each value read as a TOML value when it
//!   parses as one (`n=10`, `rule=none-bad`, `'keys=["model","@week"]'`,
//!   `'reference={first=100}'`) and as text otherwise, by the same
//!   conversion as the definitions file; a method that compares two groups
//!   takes them with `--by`, `--reference` and `--other`: such groups are
//!   split after the fact, and the finding says that they say nothing about
//!   cause. Each analysis prints its method, its figures, and a conclusion
//!   only when the data was enough. `--compact` prints each finding (its
//!   conclusion and figures) and each of its parts on one line, with every
//!   figure of the default text.
//!   Among the methods: `paired` pairs the units of two groups by the case
//!   of their latest trial and reads the difference of the rates over the
//!   pairs, with the Newcombe interval for paired data and the exact sign
//!   test ([`domain::analysis::paired`]); `rounds` counts the units of a
//!   rate by the round of their first good verdict, and `distribution` the
//!   units of a value at each whole value ([`domain::analysis::rounds`]). A
//!   value metric counts the trials of a unit with `of = "@trials"`, and the
//!   judgements of a lens on it with `of = "@judgements"` and `lens`
//!   ([`infra::definitions`]).
//! - `agree` sets two lenses side by side over the units both judged: the
//!   table of their verdicts and the units only one judged, the observed
//!   agreement, Cohen's kappa with its interval, the agreement on good and
//!   on bad apart, and the rate of each lens
//!   ([`domain::analysis::agreement`]). The verdict of a lens for a unit is
//!   its last judgement: the last judgement of each lens stands, the rule
//!   `--judged` and `--reason` use. `--param
//!   min_units=<N>` (20 by default) is the count below which kappa is not
//!   given.
//! - `methods` lists every method: its name, the input it reads and what it
//!   answers. The list is [`domain::analysis::METHODS`], and the keys of
//!   each method are in the doc of its module.
//!
//! ```text
//! $ runchart analyse records.jsonl --method window-rule --metric review --param n=10
//! slice: whole
//! input: 80 lines read, 0 unread
//! review v1 window-rule: the rate of the latest 10 is at or above the baseline (within)
//!     good: 9/10
//!     rate: 0.900
//!     interval: 95% [0.596, 0.982]
//!     baseline: 0.800
//!     (units 40: counted 40, no judgement 0, absent value 0)
//! ```
//!
//! The result goes to the standard output as text, or with `--json` as one
//! JSON document with a version ([`infra::view`]). Lines of the input that
//! were not read are listed on the standard error with their count. A trial
//! whose id was already read is one of them, told as `the same trial again`
//! or `another trial with the id of line N`; the first trial of the id
//! stands, and the line `input:` counts the two kinds apart.
//!
//! Exit codes:
//!
//! | code | promise |
//! |---|---|
//! | 0 | a result was printed and every line of the input was read |
//! | 1 | no result: an input or the definitions could not be used |
//! | 2 | no result: the arguments are not of the form above |
//! | 3 | a result was printed, and some lines of the input were not read |
//!
//! # Security
//!
//! The command reads the files named in its arguments and writes to the
//! standard output and the standard error. It reads nothing from the
//! environment, opens no network connection and starts no process. The
//! contents of the files are data: they are parsed, never executed.
//!
//! # Compatibility
//!
//! Each file form and the JSON output carry a version, and a file or line of
//! another version is refused rather than guessed at. Before 1.0 a minor
//! version may change the library's types and the text output; the versioned
//! forms change only together with their version.
//!
//! # Limitations
//!
//! - A difference between groups split after the fact says nothing about
//!   cause; only groups assigned by an experiment do.
//! - The XmR chart of a cost or a time raises more false signals on skewed
//!   values than its limits suggest, so its signal is a point to look at
//!   ([`domain::chart`]). The log scale makes a skewed value fit better; it
//!   leaves the values of 0 out.
//! - The limit of the Bernoulli CUSUM rarely meets its target exactly,
//!   because the statistic is discrete; the value reached is printed.
//! - After a signal a chart goes on with the same limits; the count of
//!   signals over a long series includes the false signals its limits
//!   allow.
//! - An experiment has two groups.
//! - A breakdown by factor or by reason splits the units after the fact: a
//!   difference between its rows says nothing about cause.
//! - The parameters of an analysis hold no moment: the reference period of an
//!   analysis is a count of points (`{ first = N }`), not a date.
//! - A run that used a model the price table does not hold has no cost at
//!   all, not the cost of its other models; it is listed with the model.
//! - The JSON output of `analyse` is version 1, with rows of their own form;
//!   the rows of `report`, `chart` and `compare` are unchanged.
//! - `report`, `chart` and `compare` keep their version 1 rows and do not
//!   name a method. Only the rows of `analyse` name one. `report --by` has
//!   rows of its own form in the same envelope.
//! - `report` does not show the bad units by reason. `analyse` shows them,
//!   with the method `by-reason`; with its `keys`
//!   (`'keys=["model"]'`) each reason is broken down by the values of a
//!   condition, after the fact.
//! - `--judged` and `--reason` read the standing judgement by the default
//!   rule, the latest stands, even for a metric whose definition says
//!   `first`.
//! - `by-factor` splits each named value at its median. It does not split a
//!   condition that holds numbers: a condition is read as text, one row a
//!   value, listed by their count; `min_units` folds the values with fewer
//!   units into one row.
//! - `bootstrap-change`, `utility` and the cost lines of `compare` read a
//!   rate and a value over the units that have both, and say how many units
//!   of each group were left out.
//! - The period of a unit is the time of its latest trial in the slice, not
//!   the time of its verdict; a unit whose trials span two days is in the
//!   day of its last one. The offset from UTC is fixed for the whole run: no
//!   time zone database is read, so a change of summer time is not followed.
//! - `report --by`, `by-factor` and `value-by-factor` split the units after
//!   the fact; a key holding numbers is read as text, one row a value.
//! - `cusum` and `xmr` list their signals and episodes as parts only with
//!   `list = true`.
//! - `utility` gives no conclusion for groups split after the fact. "Too
//!   few" and "no value" are states of the evidence, not codes of a
//!   conclusion.
//! - The figures of the regression (`logit`) are checked by identities, such
//!   as the odds ratio of a two by two table and the score equations at the
//!   fit. They are not yet checked against another implementation.
//! - `paired` pairs one unit of a case in each group: of several units of a
//!   case in one group, the latest stands and the others are left out (the
//!   finding counts them). It concludes only for groups assigned by an
//!   experiment and from `min_discordant` discordant pairs on.
//! - The interval of kappa rests on the large-sample standard error of
//!   Fleiss, Cohen and Everitt (1969); it is wide and approximate for few
//!   units, it is missing when that variance is not positive (as when the
//!   lenses agree on every unit), and kappa is not given for a lens whose
//!   verdict does not vary on the units both judged. `agree` reads two
//!   lenses over the slice and has no table in the definitions file.
//! - `agree` takes the last judgement of each lens for a unit, as `--judged`
//!   and `--reason` do: a rate metric defined with `standing = "first"` is
//!   not followed by `agree`, which may then read another verdict than that
//!   metric for a unit judged more than once.
//! - `rounds` orders the judgements of a unit by their time, then by their
//!   order in the input, whatever the rule of the metric; a unit that never
//!   passed is counted above every round in the median.
//! - `distribution` counts a value with a fraction at its whole part.
//! - A trial id is read once over all the files of a command: two files that
//!   share ids are not two inputs. The library still refuses a duplicate id
//!   outright with `Records::new`, for a caller that wants that.
#![warn(missing_docs)]

pub use runchart_core::*;
