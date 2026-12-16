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
//!   `YYYY-Www`) and `@month` (`YYYY-MM`), which are periods, and `@hour`
//!   (the hour of the day, `00` to `23`) and `@weekday` (`Monday` to
//!   `Sunday`), which recur. Each is read from the time of a unit's latest
//!   trial at an offset from UTC (`--utc-offset`, UTC by default), and used
//!   wherever a condition key is ([`domain::period`]).
//! - **Baseline** and **standing**: the line a rate is read against, and
//!   where the rate's interval lies: at or above, below, or cannot tell.
//! - **Chart**: whether a series is in control or shows a signal, against
//!   limits fixed from a declared reference period (the **baseline**).
//! - **Experiment**: a hypothesis declared before the work: two groups, a
//!   metric, and the count each group needs before a verdict.
//! - **Event**: a dated change the user names (a rule added, a template
//!   changed), read from an events file: listed beside the signals of a
//!   chart, and a moment a before/after reading splits the units at
//!   ([`domain::event`]).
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
//! units of the slice: 1
//! review v1: 1/1  rate 1.000  95% [0.207, 1.000]  baseline 0.800: cannot tell  (units 1: counted 1, no judgement 0, absent value 0)
//! cost v1: n 1  median 0.420  max 0.420  sum 0.420  mean 0.420  p90 0.420  (units 1: counted 1, no judgement 0, absent value 0)
//! metrics left out, no unit of the slice counted: duration v1 (units 1: counted 0, no judgement 0, absent value 1) (--json gives them)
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
//! | the day, week and month of a trial, its hour and weekday, offsets from UTC | [`domain::period`] |
//! | the groups of a condition, their order and folding | [`domain::group`] |
//! | metric definitions and series | [`domain::metric`] |
//! | the interval of a rate, the standing against a baseline | [`domain::estimate`] |
//! | control charts and their methods | [`domain::chart`] |
//! | comparing two groups, experiments, the units left out for want of a value | [`domain::compare`] |
//! | analyses, their result form and the list of methods | [`domain::analysis`] |
//! | what the user defines | [`domain::definitions`] |
//! | dated events | [`domain::event`] |
//! | the use cases and their ports | [`app::usecase`], [`app::ports`] |
//! | the records file | [`infra::facts_jsonl`] |
//! | the events file | [`infra::events`] |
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
//! runchart report  <RECORDS>... [options] [--by <KEY> [--min-units <N>] [--compact]]
//! runchart chart   <RECORDS>... [options] [--signals [--episode-gap <N>]]
//!                                         [--events <FILE> [--event-window <SPAN>]]
//! runchart chart   <RECORDS>... [options] --metric <ID> [--param <KEY=VALUE>]...
//!                                         [--baseline-until <MOMENT|DATE> | --baseline-first <N>]
//!                                         [--signals ...] [--events <FILE> ...]
//! runchart compare <RECORDS>... [options] [--experiment <NAME>]
//! runchart compare <RECORDS>... [options] --by <KEY> --reference <VALUE> --other <VALUE> --metric <ID> [--cost <ID>]
//! runchart compare <RECORDS>... [options] --metric <ID> [--cost <ID>]
//!                                         (--around <NAME> --events <FILE> | --split-at <MOMENT|DATE>)...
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
//!                          derived key (@day, @week, @month, @hour,
//!                          @weekday) is read at the unit's latest trial
//!   --judged <LENS=good|bad>
//!                          only units whose standing judgement of the lens
//!                          (always the latest) has this verdict (repeatable)
//!   --reason <LENS=REASON> only units whose standing judgement of the lens
//!                          (always the latest) is bad with this reason
//!                          (repeatable)
//!   --where-value <NAME>=N>
//!                          only units whose value is on this side of a
//!                          bound: NAME>=N, NAME>N, NAME<=N or NAME<N, with
//!                          cost, duration, @trials or a named value
//!                          (repeatable)
//!   --since <MOMENT|DATE>  only units whose latest trial is at or after this
//!                          RFC 3339 moment, or the start of this date
//!   --until <MOMENT|DATE>  only units whose latest trial is before it
//!   --utc-offset <OFFSET>  the offset (+09:00, -05:00, Z) the derived keys and
//!                          the dates are read at, and every moment of the
//!                          output is written at; UTC by default
//!   --json                 one JSON document instead of text
//!   --unread <first|all>   the lines not read, on the error stream: for each
//!                          kind of fault its count and first 3 lines
//!                          (first, the default), or every line (all)
//! ```
//!
//! A unit is in a period whole: its time is that of its latest trial in the
//! slice, so it is in exactly one day, week and month, and `--since` and
//! `--until` keep or leave out all its trials. The keys `@day`, `@week`,
//! `@month`, `@hour` and `@weekday` are derived from that time and can be
//! used wherever a condition key is: `--where`, `--by` of `report`,
//! `compare` and `analyse`, the `keys` of `by-factor`, `value-by-factor` and
//! `by-reason`. The `period` of a p chart takes one of the first three, the
//! periods; the hour and the weekday recur and are no period to chart over.
//! A breakdown shows the values of all five in the order of time, whatever
//! their counts (the days, the weeks and the months from the earliest, the
//! hours by the clock, the weekdays from Monday), and the values of every
//! other key by their count.
//! They are not the condition of an experiment: groups that are
//! periods came one after the other and were not assigned, so the
//! definitions are refused with the reason; compare two periods with
//! `compare --by @month`, as groups split after the fact. A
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
//! the slice holds selects nothing, without an error: `report` then prints
//! a line `no unit of the slice was judged so: <condition>`, and every
//! metric, counted over no unit, is left out of the text and named in its
//! closing line (`--json` gives the rows with units 0).
//!
//! `--where-value` selects the units by a value: `--where-value 'cost>=10'`
//! keeps the units that cost 10 or more (quote it, a shell reads `>` and
//! `<`). The name is `cost`, `duration`, `@trials` or the name of a value,
//! and the value of a unit is the one a metric of that name reads: the sum
//! over the unit's trials the slice selects, absent when one of them does
//! not hold it; `@trials` is their count, a number for every unit. Every
//! comparison given must hold, and the line `slice:` names them (`value
//! cost>=10`). A unit with no such value is neither above nor below a
//! bound and is left out; every command prints, under its line `input:`,
//! `units with no value <name> to compare, left out by <comparison>: <n>`
//! when there are some, and the JSON gives them as
//! `input.units_without_value` (`value`, `comparison`, `units`).
//!
//! - `report` prints each metric's figure over the slice: a rate with its
//!   count and interval, a value with its count, median, largest, sum, mean
//!   and 90th percentile, and from 10 units the share of the sum carried by
//!   the largest tenth of the units. With `--by <KEY>` it prints every metric
//!   for each value of the key, one line a metric and value, the values
//!   listed by their count of units (those of a key derived from the time
//!   in the order of time), then the units without the key, then
//!   with `--min-units <N>` one row folding the values of fewer units; the
//!   heading says the groups were split after the fact, and for each metric
//!   the rows add up to the units of the slice. `--compact` (with `--by`)
//!   prints one row a group with the metrics as columns (a rate: good/total,
//!   rate and interval; a value: n, median, 90th percentile and sum), the
//!   same figures as the long form, and the counts of units of each metric
//!   in a closing line. A metric with no counted unit in the slice (with
//!   `--by`: in any group), such as a cost that is not recorded, is left out
//!   of the text, and a closing line names it with its counts, which say
//!   whether its units lack a judgement or a value; `--json` keeps its
//!   rows. Before the figures a line states the units the slice holds
//!   (`units of the slice: <n>`), also when no metric counts one: a slice
//!   that selects nothing reads `units of the slice: 0 (the slice selects
//!   no unit)`.
//! - `chart` prints each defined chart's state on a line of its own; a chart
//!   in control says that nothing calls for action, and a chart whose
//!   reference period holds too few points says what to change where the
//!   chart came from: `--baseline-first` or `--baseline-until` (of a p
//!   chart also `--param period=`) for `chart --metric`, the key
//!   `reference` (of a p chart also `period`) of the definitions file. A
//!   chart that cannot be drawn for a reason of its baseline or its limits
//!   names the same way what to change. A chart goes on after a signal: its state
//!   names the first signal, and a line `signals: N, latest at point …; at
//!   the end: …` gives how many there were, the latest one and the state at
//!   the end of the series, in the chart's own words (a rate chart `in
//!   control, statistic …` or `in a signal …`, a value chart `in control` or
//!   `a point to look at …`). The lower limit of
//!   an XmR chart is never below 0 (it says when it was held there), and a
//!   chart with `scale = "log"` is drawn on the logarithm of the values,
//!   with the values of 0 left out and counted. A chart on the linear scale
//!   with more points to look at than chance gives, whose series has no
//!   more than that on the log scale, says so in a note and names the log
//!   scale (`--param scale=log`, or `scale = "log"` in the definitions
//!   file); its limits stay as they are. With `--signals` each chart
//!   also lists every signal with its point, unit, time and rule (a value
//!   chart: every point to look at), and the episodes: signals with fewer
//!   than `--episode-gap` points (20 by default) between them are one
//!   episode, given by its first, its last and how many. Without the flag
//!   the output is as before. Every chart states its baseline (`baseline:
//!   N points, from … to …; centre …`), and a CUSUM gives beside its count
//!   of signals the count of false signals expected at its average run
//!   length and whether the count is within it. A CUSUM of a rate watches
//!   a rise of the rate of failure, a fall (`side = "lower"`), or both
//!   (`side = "both"`), each side with its own statistic and signals; a
//!   rate over periods of unequal size is charted with `period = "@day"`
//!   (`@week`, `@month`), a p chart whose limits are each period's own
//!   ([`domain::chart`]); a p chart whose baseline holds only good units (or
//!   only bad ones) has no variation and cannot be charted, and says that a
//!   longer baseline is needed. Its limits are the binomial ones or Laney's
//!   p′ (`limits = "binomial"`, `"laney"`, or `"auto"`, the default, which
//!   takes Laney's from 6 judged reference periods): Laney's widen the
//!   binomial limits by the variation between the reference periods, so
//!   that periods of thousands of units do not all signal, and the chart
//!   states the limits it took, the scale found and, under auto, why.
//!   `chart --metric <ID>` draws the default chart of
//!   one metric without a definitions file (the CUSUM of the upper side for
//!   a rate, XmR for a value): `--param` sets what a definition would set
//!   (`p1=0.4`, `side=both`, `period=@week`, `limits=laney`, `scale=log`), and the baseline
//!   is `--baseline-first <N>` (the first N points, of a p chart periods) or
//!   `--baseline-until <MOMENT|DATE>`: the units strictly before the moment,
//!   as `--until` reads it (a unit at the moment is looked at; of a p chart,
//!   the periods that end at or before the moment), the one reading of a
//!   moment that a `reference = { until = … }` of the definitions file has
//!   too. By default the baseline is the first tenth of the series, at
//!   least 100 and at most 1000 points of a CUSUM, at least 20 and at most
//!   100 of XmR, or the first 12 periods of a p chart, or half the series
//!   when it holds fewer than twice as many, never under what the method
//!   needs (20 points for a CUSUM that takes `p0` from the baseline, 8 for
//!   XmR, one period for a p chart); the line `baseline:` says how the count
//!   was chosen (`37 points (a tenth of the series, at least 100)`) and adds
//!   `shortened from 100 to 37: the series has 74 points; fix it with
//!   --baseline-first or --baseline-until` when it took half, because such a
//!   baseline moves as records are added, and a series too short for half of
//!   it to reach that floor is too short to chart, with a line naming
//!   `--baseline-first` and `--baseline-until` ([`domain::chart`]). When the
//!   rate after a default baseline lies outside the 99% interval of the
//!   baseline's rate, a line says that the baseline is far from the rest of
//!   the series and how to give one (a CUSUM only: XmR and a p chart give
//!   no such line). A baseline
//!   given by an option, and a chart of the definitions file, which always
//!   declares its baseline, are never changed by these rules. The same chart
//!   written in a definitions file prints the same, but for the words that
//!   name what to change. `--events <FILE>`
//!   lists the events of an events file ([`infra::events`]) in each chart's
//!   series and, for its first signal (and with `--signals` each signal and
//!   episode), those within `--event-window` (7 days by default) before it.
//! - `compare` prints the defined experiments (all, or the one named), each
//!   with its figures and, once both groups reached the declared count, its
//!   verdict. The difference of the two rates is in percentage points
//!   with its unit (`+2.5pt  95% [-1.0pt, +6.0pt]`), as the methods of
//!   `analyse` print one; the rates are proportions. An experiment whose
//!   two groups do not overlap in time at all
//!   is printed with the time of each group, a note, and no verdict: one
//!   group came after the other. With `--by` it compares two groups split after the fact on one
//!   metric, and gives figures and no verdict; `--cost <ID>` (with `--by`,
//!   `--around` or `--split-at`) names a value metric whose ratio of medians and change of the
//!   mean between the groups are shown beside the difference, each named,
//!   read over the units of each group that have both a verdict and the
//!   cost (as `utility` and `bootstrap-change` read them), and a line says
//!   how many units of each group that is. An experiment names its cost in
//!   the definitions file instead ([`infra::definitions`]). `--by @month
//!   --reference 2026-11 --other 2026-12` compares two periods as two
//!   groups split after the fact. A line says how many units of each group
//!   were judged and carry no cost, and how many of those were bad; when
//!   they are every bad unit of a group, or move its rate by more than 5
//!   points, a line says the change of the cost does not stand for the
//!   group. `--around <NAME>` (with `--events`) reads the units before an
//!   event against the units from it on, and `--split-at <MOMENT|DATE>` the
//!   same at a moment given as it is: one reading a moment, each with the
//!   units and the time of each side, figures and no verdict. The split is
//!   the one `--until` and `--since` of the moment make, so `--around` gives
//!   the figures of the same split written with dates; it is a before/after
//!   reading of records split after the fact, not an experiment, and the
//!   output says so.
//! - `analyse` runs the `[[analysis]]` tables of the definitions file, each a
//!   method with its parameters on a metric or an experiment
//!   ([`infra::definitions`] has the form, with one example of each input
//!   shape). With `--method` and `--metric` it runs one method ad hoc instead;
//!   `--param` gives its parameters, each value read as a TOML value when it
//!   parses as one (`n=10`, `rule=none-bad`, `'keys=["model","@week"]'`,
//!   `'reference={first=100}'`, the date `split=2026-12-01`) and as text
//!   otherwise, by the same conversion as the definitions file. The window
//!   methods that compare (`window-compare`, `value-window-compare`) take
//!   `split` in place of `n`: the units from that moment on against the
//!   units before it, the date read at `--utc-offset`. A unit is placed by
//!   the moment of its point, which for a rate is the standing judgement
//!   and not the trial `--since` and `--until` select by
//!   ([`domain::analysis::window`]). `by-factor` takes `bins`, the cut
//!   points of a value (`'bins={cost=[1,4,10]}'`): the rate for the units
//!   in each range, headed by its bounds (`cost >= 1 and < 4`), a value at
//!   a cut point in the range above it
//!   ([`domain::analysis::breakdown`]). A method that compares two groups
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
//! were not read are reported on the standard error with their count, after
//! every command that reads records: by default a line for each kind of
//! fault, with how many lines it holds, the first 3 of them and how many
//! more; `--unread all` lists every line. The listing does not change the
//! exit code. A trial
//! whose id was already read is one of them, told as `the same trial again`
//! or `another trial with the id of an earlier one`; the first trial of the
//! id stands, and the line `input:` counts the two kinds apart. All the
//! lines of one of the two are one entry of the notice, and each line named
//! there carries its id and the line of the trial that stands.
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
//!   leaves the values of 0 out. The note that names the log scale is made
//!   only when the linear chart has more points to look at than chance
//!   gives and the log scale has not: a long-tailed value on a short series
//!   or a short baseline can go without it, a series whose level moved or
//!   whose value fell to 0 has none, and now and then values that vary
//!   evenly get it by chance. It is a pointer to the other scale, not a
//!   finding about the value.
//! - The limit of the Bernoulli CUSUM rarely meets its target exactly,
//!   because the statistic is discrete; the value reached is printed.
//! - After a signal a chart goes on with the same limits; the count of
//!   signals over a long series includes the false signals its limits
//!   allow, and the output gives the count expected by chance beside it.
//! - An experiment has two groups.
//! - A breakdown by factor or by reason splits the units after the fact: a
//!   difference between its rows says nothing about cause.
//! - The parameters of an analysis hold no moment: the reference period of an
//!   analysis is a count of points (`{ first = N }`), not a date.
//! - A run that used a model the price table does not hold has no cost at
//!   all, not the cost of its other models; it is listed with the model. The
//!   same holds for a run that used tokens of a kind its model has no price
//!   for; a price is not needed for a kind no run used.
//! - A run with no line in the usage export has no cost, which is not a cost
//!   of 0. A line with the run and no model makes the run known and adds
//!   nothing, so a run with only such lines costs 0.
//! - `analyse` and `agree` read the units of every cell of the slice. Where
//!   a lens judges no unit of a cell, the units of that cell are named in a
//!   line under the counts; they still count as `no judgement`, and `--cell`
//!   is what leaves them out.
//! - A value of a metric below 0.1 is printed with three significant
//!   figures, in `report`, in a chart and in a finding (a median, a mean, a
//!   sum, a limit: the figures whose unit is `amount` in the JSON). A
//!   statistic of a method keeps the decimals of its unit, and so do a
//!   utility and the ranges of an XmR chart on the log scale, which are not
//!   values of the metric.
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
//! - `--where-value` reads the value of a unit over the trials the slice
//!   selects, before the selection of a metric (its `where`) narrows them,
//!   so for a metric defined on a part of the trials the value compared and
//!   the value the metric reports can differ. `@judgements` cannot be
//!   compared: it needs a lens.
//! - `by-factor` splits each named value at its median, or cuts it into the
//!   ranges between the cut points of `bins`. It does not split a
//!   condition that holds numbers: a condition is read as text, one row a
//!   value, listed by their count; `min_units` folds the values with fewer
//!   units into one row.
//! - The ranges of a value are rows of `by-factor` only: a range is no
//!   condition, so `report --by`, `compare --by`, `value-by-factor`,
//!   `by-reason` and `logit` do not take one. The units of one range are a
//!   slice (`--where-value` with its two bounds). The value a range reads
//!   is the sum over the trials the metric selects, and `--where-value`
//!   reads the trials of the slice before that selection, so for a metric
//!   defined on a part of the trials the two can place a unit differently.
//! - `bootstrap-change`, `utility` and the cost lines of `compare` read a
//!   rate and a value over the units that have both, and say how many units
//!   of each group were left out and how many of those were bad. When the
//!   units left out are every bad unit of a group, or move its rate by more
//!   than the margin (`left_out_margin`, 0.05 by default; `compare` reads
//!   its cost with the default), the evidence is not representative and
//!   there is no conclusion ([`domain::compare`]).
//! - The expected count of false signals of a CUSUM is the points looked
//!   at over its average run length (exact for a long series, at most about
//!   one signal over for a short one), read against a Poisson quantile at
//!   99%; signals that follow one shift closely are not independent, which
//!   the reading does not model.
//! - A p chart uses the normal approximation of the binomial (three-sigma
//!   limits clipped to 0 and 1); for a period of few units it is rough, and
//!   `min_units` (20 by default) leaves such a period unjudged. Laney's p′
//!   limits rest on the moving ranges of the judged reference periods: with
//!   few of them the scale is rough, which is why auto takes them only from
//!   6.
//! - The centre of a default baseline of XmR is not read against the rest
//!   of the series; only that of a rate is.
//! - An events file is read whole: one event not of the form refuses it.
//!   An event's scope narrows a before/after reading to the units of its
//!   condition; a chart lists the event with its scope and does not narrow
//!   its units.
//! - Two groups of an experiment that overlap in time by a single unit are
//!   read as assigned; only groups that do not overlap at all lose the
//!   verdict.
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
//! - The figures of the regression (`logit`) are checked by what makes them
//!   right: the closed form of a two by two table, the score equations and
//!   the maximum of the likelihood at the fit, the standard errors against
//!   the inverse of the information computed a second way, and the same
//!   answer whatever the unit of a variable. They are not compared with
//!   another implementation.
//! - `logit` says `separation` only with its proof: one variable with its
//!   bound, or coefficients that part every good unit from every bad one. A
//!   combination of variables that separates the units except for some on
//!   its bound is not proved: the fit then says that it did not converge,
//!   and names the variable whose coefficient grew largest. The same reason
//!   is given when the steps of the fit cannot be computed to its
//!   tolerance, as for columns that are nearly collinear; the reason does
//!   not tell the two apart ([`domain::analysis::logit`]).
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
