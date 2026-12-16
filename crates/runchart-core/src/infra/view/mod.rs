//! Views: a result of a use case as text for a person, or as one JSON
//! document for another tool.
//!
//! Both views are built from the same result value, so they carry the same
//! figures. A view decides nothing: every state and verdict it prints was
//! made by the domain, and every `match` on one is exhaustive, so a new
//! variant does not compile until the views print it.
//!
//! The JSON form has a version (`"v"`, [`JSON_VERSION`]): each figure with
//! its counts, each state and verdict as its name, the versions of the
//! definitions used, and the account of the input (lines read, lines unread,
//! costs that reached no trial).
//!
//! ```text
//! result value ──(mapper functions)──► private DTO types ──(serde_json)──► JSON text
//! ```
//!
//! The DTO types of this module, serialised with `serde`, are the one
//! definition of the JSON form: a key or a name of a state is written there
//! and nowhere else. The types of the domain carry no `serde` derive, so a
//! change inside the domain changes the JSON only through a mapper here.
//!
//! Added to version 1, each as keys and lines added to what was there:
//!
//! - a chart that was drawn prints, after its lines as before, one line
//!   `signals: N, latest at point …; at the end: …` and its JSON row gains
//!   `signals` (`count`, `latest`, `at_end`); the state and its first signal
//!   are as before. The end state uses the words of the chart's own state: a
//!   rate chart is `in control, statistic 0.250` or `in a signal at point
//!   …: <rule>` at the end (JSON `at_end.state` `in_control` or `signal`, and
//!   `signals.end_statistic`, the CUSUM statistic at the last point), a value
//!   chart `in control` or `a point to look at at point …: <rule>` (JSON
//!   `in_control` or `look_at`; a value chart never says `signal`);
//! - an XmR chart prints `(held at 0: a value cannot be negative)` after a
//!   lower limit held at 0 and names the log scale with the values of 0 left
//!   out; on the log scale it prints the limit of the range as the factor it
//!   is (`limit of the range ×3.000`). Its JSON row gains `scale`,
//!   `left_out_at_zero`, `limits.lower_held_at_zero` and
//!   `limits.lower_computed`. The one change to a key of version 1: `lower`
//!   is now held at 0 when it was computed below it, and `lower_computed`
//!   carries the value `lower` had before;
//! - a comparison with costs prints, after the line of the ratio of the
//!   median costs, a line `change of the mean cost (<other> against
//!   <reference>): +x.x%`, and its JSON row gains `cost_mean_change` (in
//!   percent);
//! - the summary of a value prints `sum`, `mean` and `p90` after `max`, and
//!   from 10 units `share of the largest tenth`; its JSON row gains `sum`,
//!   `mean`, `p90` and `largest_tenth_share` (null below 10 units);
//! - a comparison with costs reads them over the units with both a verdict
//!   and the cost (a correction: the numbers can change), and prints after
//!   its cost lines `cost over the units with both a verdict and the cost:
//!   <reference> n of j judged and c carrying the cost; <other> …`; its JSON
//!   row gains `cost_units` (`reference` and `other`, each `judged`,
//!   `carrying`, `with_both`; the key is left out without a cost, so the
//!   row without `--cost` is as before);
//! - with `--signals` (only then), each drawn chart prints every signal on
//!   a line and its episodes, and its JSON row gains `signal_list` and
//!   `episodes` (`gap`, `items` of `first`, `last`, `count`); a value chart
//!   says `point to look at` and its row gains `points_to_look_at` instead,
//!   never a key or a word `signal`;
//! - when a trial was left out for its id (a second trial of an id is an
//!   unread line), the line `input:` and the count of unread lines on the
//!   error stream add `(of them r the same trial again, c another trial
//!   under a used id)`, and `input` gains `repeated_trials` and
//!   `conflicting_trials`; both keys are left out when 0, so an input
//!   without such lines prints as before;
//! - each line of `input.unread` gains `kind`, what the notice on the error
//!   stream counts the line by: the reason, or for a trial left out for its
//!   id the fault without the id and the line;
//! - every chart prints a line `baseline: N points, from <first> to <last>;
//!   centre <c>` (the window of its reference and the centre it gave: `p0`
//!   of a CUSUM, the centre line of XmR, the pooled share of a p chart), and
//!   its JSON row gains `baseline` (`points`, `first`, `last`, `centre`). A
//!   default baseline says after its count how the count was chosen (`(a
//!   tenth of the series)`, `(a tenth of the series, at least 100)`, `(a
//!   tenth of the series, at most 1000)`, `(the default)`), and `baseline`
//!   gains `chosen` (`tenth`, `tenth_below_least`, `tenth_above_most`,
//!   `fixed`; left out for a baseline the user gave, whose line says
//!   nothing more). A default baseline shortened to half the series adds to
//!   the line `; shortened from <count> to <N>: the series has <n> points;
//!   fix it with --baseline-first or --baseline-until`, and `baseline` gains
//!   `shortened_from` (left out otherwise); a chart too short for half its
//!   series to reach the floor of its method adds to its state `; the
//!   default baseline is half the series and needs at least <f> points:
//!   give one with --baseline-first or --baseline-until`. A default baseline
//!   of a CUSUM whose centre is far from the rest of the series is followed
//!   by the line `the default baseline is far from the rest of the series:
//!   the <rate> after it, r, lies outside the 99% interval of the
//!   baseline's, [l, u]; give a baseline with --baseline-first or
//!   --baseline-until`, and `baseline` gains `far_from_rest` (`rest`,
//!   `interval`; left out otherwise, and always for XmR and a p chart).
//!   Every way to fix a chart is named where
//!   the chart came from: the options for `chart --metric`, the keys
//!   (`"reference"`, `"period"`, …) for a chart of the definitions file; a
//!   reference too short says `change it with --baseline-first or
//!   --baseline-until` (of a p chart `…, or --param period=`) or `change
//!   "reference" of the chart in the definitions file` where it said
//!   `change the period in the definition`, and a chart that cannot be
//!   drawn for a reason of its baseline or its limits ends its reason (JSON
//!   `reason` too) with the same words;
//! - a rate chart prints, before its line of signals, `false signals
//!   expected by chance at the average run length reached: e in n points
//!   looked at, at most m at 99%; c counted: within what chance gives` (or
//!   `more than chance gives`), and its JSON row gains `false_signals`
//!   (`points`, `expected`, `at_most`, `count`, `reading` `within` or
//!   `above`) and `sides`, one entry a side watched (`design` with its
//!   `side`, `statistic`, `signals`, `end_statistic`, `false_signals`). A
//!   chart of the lower side prints `lower Bernoulli CUSUM (a fall of the
//!   rate of failure, p1 below p0)`, and its signals the rule
//!   `lower_above_limit`; a chart of both sides adds a line for each side
//!   with its own signals. `statistic`, `design` and `signals.end_statistic`
//!   stay those of the first side watched, so a chart of the upper side
//!   reads as before;
//! - a p chart (JSON `kind` `period`, `method` `p_chart`) prints its
//!   period, its limits rule, its baseline and one line a period (`key:
//!   good/units  rate r  limits [l, u]: within`, `SIGNAL above its upper
//!   limit`, `SIGNAL below its lower limit`, `not judged (too few units)` or
//!   `reference`); its points are periods (`period N looked at`). With
//!   Laney's p′ limits the rule reads `Laney's p′ limits of a period of n
//!   units p ± 3 s sqrt(p (1 - p) / n)` and a line follows it, `limits:
//!   laney, scale s <s> from <k> judged reference periods` (with `; chosen
//!   by auto: …` when `limits` was auto); binomial limits chosen by auto
//!   add `limits: binomial, chosen by auto: the reference holds <k> judged
//!   periods, and laney takes 6 or more`, and binomial limits asked for add
//!   `limits: binomial, asked; <k> judged reference periods`, so the count
//!   of judged reference periods is in the text as in the JSON. While the
//!   chart has no centre, no limits were used yet: the rule is that of the
//!   limits asked for, and under auto it says that the limits are chosen
//!   once the reference is drawn. Its JSON row gains `limits_used`
//!   (`limits` `binomial` or `laney`, `chosen_by` `auto` or `asked`,
//!   `judged_periods`, and `scale` for laney; null while the chart has no
//!   centre);
//! - with `--events`, each chart prints `events in the series: …` and, when
//!   it signalled, `events within <distance> before the first signal: …`
//!   (of a value chart: the first point to look at); with `--signals` too,
//!   each signal and episode of the listing is followed by `events within
//!   <distance> before it: …`. Its JSON row gains `events`. Without
//!   `--events` nothing changes;
//! - a comparison with costs prints `units judged left out for want of the
//!   cost: <reference> n units, b of them bad; <other> …` and, for a group
//!   the rule of the units left out finds a problem in, `the change of the
//!   cost does not stand for the group: <reason>`; its JSON row gains
//!   `cost_units.*.left_out`, `cost_units.*.left_out_bad` and
//!   `cost_problems` (left out when there is none);
//! - an experiment whose groups do not overlap in time is printed with its
//!   figures, the time range of each group and a note, and no verdict; its
//!   JSON row has the assignment `apart_in_time`, the state `not_judged` and
//!   `time_ranges`;
//! - a finding whose units leave out units in a way that can change the
//!   answer has the evidence `not representative: <reason>; no conclusion`
//!   (JSON `unrepresentative`, with `reason`);
//! - a value chart on the linear scale whose series reads within chance on
//!   the log scale has, after its points to look at, `note: <n> of the <m> points looked at are
//!   points to look at, more than chance gives … to chart it on the log
//!   scale, give <setting>`, and its JSON row gains `log_scale` (`linear`
//!   and `log`, each `points`, `expected`, `at_most`, `count`, `reading`,
//!   and `left_out_at_zero`), left out when there is no such reading; the
//!   finding of `xmr` has the same words as a note;
//! - `report` and `report --by` print `units of the slice: <n>` before the
//!   figures and their JSON gains `units` beside `slice` (the documents of
//!   the other commands do not have the key); the closing line of the
//!   metrics left out gives the counts of a metric that reads some units;
//! - the `difference` of a row of `compare` gains `unit`, `proportion`: its
//!   `value` and `interval` are proportions, as the rates of the groups.
//!
//! `compare` prints the difference of the two rates in percentage points,
//! with the unit (`difference (b - a): +2.5pt  95% [-1.0pt, +6.0pt]`), as
//! every finding prints a difference of rates (`latest minus before`,
//! `other minus reference`): the same two rates give the same figure in the
//! same unit from either command, where both read the same units (a split
//! of `window-compare` places a unit by the moment of its judgement, and
//! `compare --split-at` by its latest trial, so a unit judged after the
//! moment can be on different sides). The rates themselves are proportions.
//! The margin of the rule of the units left out is a parameter given as a
//! proportion, and is printed as it was given. The
//! JSON of `compare` keeps the difference as a proportion and names the
//! unit; the JSON of a finding gives it in points and names that.
//!
//! `compare --around` and `compare --split-at` print a before/after reading
//! a moment, in the envelope of `compare` with rows of their own form: the
//! moment (`point`, `kind` `event` with the event's `name`, `at`, `note` and
//! `scope`, or `moment`), the assignment `after_the_fact`, and `before` and
//! `after` each with its `estimate` and the `first` and `last` moment of its
//! units, then the difference and the cost as a comparison has them. Its
//! text says on every reading that the records were split after the fact at
//! a moment, not an experiment, and gives no verdict.
//!
//! `agree` prints in the envelope of the other commands (`command`
//! `agree`) one row: the two lenses under `lenses` (`first`, `second`),
//! `counts`, and its finding with the keys of the finding of an `analyse`
//! row (`method`, `evidence`, `figures`, `parts`, `conclusion`, `notes`).
//! Its text is the title `lenses <first> and <second> <method>` and the
//! finding as `analyse` prints one.
//!
//! `report --by` is a document of its own form in the same envelope: under
//! `by` the condition, `min_units`, the assignment (`after_the_fact`) and
//! the groups in their order; a row for each metric and group, with the
//! group (`kind` `value`, `not_recorded` or `folded`, and its heading) and
//! the figure of a row of `report`. Its text says that the groups were split
//! after the fact.
//!
//! A slice that selects by judgement (`judged <lens>=bad`, `reason
//! <lens>=<reason>`) names its conditions in the line `slice:`. In the text
//! of `report` (and `report --by`), each condition the result lists as held
//! by no unit of the slice adds the line `no unit of the slice was judged
//! so: <condition>` after the header.
//!
//! A slice that selects by a value (`value <name>>=<n>`) names its
//! comparisons in the line `slice:` too. In the text of every command, each
//! comparison that some units have no value for adds the line `units with
//! no value <name> to compare, left out by <comparison>: <n>` at the end of
//! the header: those units are not in the slice. The JSON of every command
//! gains `input.units_without_value` (`value`, `comparison`, `units`), left
//! out when there is none.
//!
//! A metric with no counted unit in the whole slice is left out of the text
//! of `report` (of `report --by`: no counted unit in any group), and one
//! closing line names the metrics left out, `metrics left out, no unit of
//! the slice counted: <metric>, … (--json gives them)`. A metric that reads
//! some units of the slice has its counts after its name (`duration v1
//! (units 40: counted 0, no judgement 0, absent value 40)`), which say
//! whether its units lack a judgement or a value; a metric that reads none
//! has its name alone. The JSON keeps their rows. On files of many lines
//! such a metric (a cost or a duration that is not recorded) printed a full
//! line for every group, every time.
//!
//! `report` and `report --by` state the units the slice holds before the
//! figures, `units of the slice: <n>`, whatever the metrics count of them;
//! a slice that holds none reads `units of the slice: 0 (the slice selects
//! no unit)`. So a slice that selects nothing (a cell or a condition no
//! trial has, a judgement or a value asked for that no unit has) is told
//! from one whose units are there and carry no judgement or value for a
//! metric. The JSON of the two has `units` beside `slice`. `report --by` on
//! a slice that holds no unit has no group: it prints the line of the
//! units and its heading, and no row and no closing line.
//!
//! The notice of unread lines on the error stream gives, by default, a line
//! a kind: `<n> lines not read: <kind> (at <source>:<line>, …)`, the
//! first [`UNREAD_SHOWN`] lines of the kind and `and <m> more`, the
//! kinds in the order first met, then the count of every unread line;
//! [`UnreadListing::All`] (`--unread all`) lists every line as
//! `<source>:<line>: not read: <reason>`. A kind is its text word for
//! word, as `input.unread[].kind` of the JSON holds it, so the count of a
//! kind is the count of the JSON lines with that text. A trial left out for
//! its id has a kind that holds neither the id nor a line, and the notice
//! names such a line as `<source>:<line> (<what the line adds>)`: the lines
//! of one fault are one entry however many ids they name. Counted by the
//! reason, each of them was an entry of its own, and the notice was as long
//! as the list of every line. For any other line the kind is the reason, so
//! a reason that names something of its own line (a column of a line that
//! is not JSON) is still a kind of its own.
//!
//! `report --by --compact` is a second text form of a report by a key: the
//! header and the heading of the long form, a table of one row a group with
//! the metrics as columns (a rate: `good/total`, `rate`, `95%`; a value:
//! `n`, `median`, `p90`, `sum`), each figure printed as the long form prints
//! it, then the line `over every group: <metric> units …; …` with the counts
//! of each metric added over its groups. That line has no key in the JSON:
//! it is the sum of the per-group counts the JSON gives in each group's
//! row. The standing against the baseline
//! and the other figures of a value are in the long form and the JSON.
//!
//! `analyse --compact` is a second text form of an analysis, built from the
//! [`Finding`] alone as the first is: the conclusion and the finding's own
//! figures on one line (`label value, label value`), each part on one line
//! (`<heading>: label value, …`), then the notes and the counts.
//!
//! A row of `analyse` on a rate, and the row of `agree`, read the units of
//! every cell of the slice, and a lens is often judged on the units of one
//! cell only. When the units lie in several cells and the lens judges no
//! unit of some of them ([`NeverJudged`]), a line under the counts says so:
//! `of the <n> with no judgement, <m> are units of a cell where the lens of
//! the metric judges no unit: <cell> <units>, …` (for `agree`, `one of the
//! two lenses`), and when those are more than half of the units of the row,
//! `most units of the slice are in such cells: give --cell to read the cell
//! that is judged`. The JSON row gains `never_judged_cells` (`cell`,
//! `units`), left out when there is none. The counts themselves are
//! unchanged, and a slice of one cell prints as before.
//!
//! A value of a metric (the median, the largest, the sum, the mean and the
//! 90th percentile of `report`, the centre and the limits of an XmR chart,
//! and the total of the costs that reached no trial) is printed with three
//! decimals, and a value that rounds to less than 0.1 with as many
//! decimals, up to 12, as show three significant figures (`0.00400`,
//! `0.000400`), so two small values that differ do not both read `0.000`.
//! A value at or above 0.1 and a value of 0 print as before. The JSON
//! holds the number as it is.
//!
//! Wording kept on purpose:
//!
//! - a chart in control says so, and that nothing calls for action;
//! - a signal on a value is "a point to look at", not a call to act;
//! - groups assigned by an experiment and groups split after the fact are
//!   named differently, because only the first supports a claim about cause.
//!
//! An analysis is printed from its [`Finding`] alone, whatever its method:
//! the method's name, the evidence, each figure by its [`Quantity`] and
//! [`Unit`], the parts, the conclusion's code and words, and the notes. No
//! code here names a method. In text:
//!
//! | unit | printed |
//! |---|---|
//! | proportion, number | 3 decimals |
//! | amount | 3 decimals; a value that rounds to less than 0.1 takes as many decimals, up to 12, as show three significant figures; 0 is `0.000` |
//! | ratio | 3 decimals; a ratio that is not 1 and would print `1.000` takes the fewest decimals, up to 12, that show which side of 1 it is on |
//! | probability | 4 decimals; one that would print `0.0000` is `< 0.0001`, one that would print `1.0000` is `> 0.9999` |
//! | points | signed, 1 decimal, `pt` |
//! | percent | signed, 1 decimal, `%` |
//!
//! The decimals of each unit are [`Unit::decimals`], and those of a small
//! amount [`Unit::decimals_of`]: the one place they are written (the more
//! decimals of a ratio near 1 are counted here in the views; the bound of a
//! probability is the domain's, [`probability_text`], which a method that
//! names a probability in its words calls too). The JSON holds every
//! number as it is. An interval is printed as `95% [a, b]`, each end by the same
//! rule. A number is
//! printed by its unit and by nothing else: no figure changes how another is
//! printed. Where a method needs a figure told from the line it is read
//! against, the method says so in a note.
//!
//! In the JSON of `analyse`, a figure of the kind `point` holds the id of its
//! unit of work under `unit_id`; the key `unit` of a figure always means the
//! unit of measure.
//!
//! Every moment a view writes, in the text and in the JSON (a point of a
//! chart, the window of a baseline, an event, the time range of a group, the
//! moment of a before/after reading, the point of a figure of a finding), is
//! RFC 3339 at the offset of the report's slice (`--utc-offset`), with the
//! offset written: `2026-01-02T00:00:00+09:00`. With no offset given the
//! slice is at UTC and a moment ends in `Z`, as before. The offset is taken
//! from the slice once, in the public function of each view, and handed down
//! to every function that writes a moment ([`time::format`]). A p chart reads
//! its periods at the same offset (its `utc_offset`).
//!
//! The runs a source of costs could give no cost for are printed in the
//! header and in `input.unpriced_runs` only when there are some, so a result
//! without them prints as before.
//!
//! Errors: a `*_json` function fails only when `serde_json` cannot write the
//! document; the error is handed back as it is.

use super::time;
use crate::app::ports::Unread;
use crate::app::usecase::{
    AgreementReport, AnalysisReport, AnalysisRow, BeforeAfterReport, BeforeAfterRow, ByReport,
    ByRow, ChartReport, CompareKind, CompareReport, CompareRow, Episodes, InputSummary, Report,
    RowEvents, SplitPoint,
};
use crate::domain::analysis::classic::chance_words;
use crate::domain::analysis::{
    Evidence, Finding, Labelled, Method, Quantity, Unit, probability_text,
};
use crate::domain::chart::{
    AtEnd, Chart, ChartOrigin, Chosen, CusumDesign, DefaultBaseline, Episode, FalseSignals,
    LANEY_AUTO_PERIODS, LimitsChoice, LimitsUsed, LogScaleReading, PChart,
    PERIOD_REFERENCE_SETTINGS, PeriodRow, PeriodStanding, REFERENCE_SETTINGS, Raised, RateChart,
    RateRule, RateState, Scale, Setting, Side, SideChart, SignalPoint, Signals, Spread, ValueChart,
    ValueRule, ValueState, Watch, XmrLimits,
};
use crate::domain::compare::{
    APART_IN_TIME, Comparison, CostUnits, Difference, ExperimentState, LeftOutProblem, Outcome,
};
use crate::domain::definitions::{Drawn, Target};
use crate::domain::estimate::{Interval, RateEstimate, Standing};
use crate::domain::event::{Distance, Event};
use crate::domain::group::Group;
use crate::domain::metric::{Counts, Figure, Measurement, NeverJudged, SeriesKey};
use crate::domain::period::{TimeRange, UtcOffset};
use crate::domain::slice::{Judged, ValueBound};
use serde::Serialize;
use std::collections::HashMap;

mod agree;
mod analyse;
mod chart;
mod compare;
mod finding;
mod report;
mod shared;

pub use agree::*;
pub use analyse::*;
pub use chart::*;
pub use compare::*;
use finding::*;
pub use report::*;
pub use shared::*;

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests;
