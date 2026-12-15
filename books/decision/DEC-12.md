---
id: "01a26dd1-2906-734a-bb8a-f5a404212b0c"
key: "DEC-12"
rejected: ["The time of the series point as the time of a unit: a unit would fall into different periods for different metrics", "A period column written by the tool that makes the records: every such tool would repeat the calendar", "Splitting the slice into parts now: one selection function holds, and the split is due before the next filter", "Listing a chart's signals by default: the default output would change", "Reading every --param as text: a table could not be given", "A selection by judgement that follows each metric's own rule: one slice would mean different units for different metrics"]
serves: ["REQ-12"]
title: "The slice selects units once at their latest trial; one grouping, one period rule, and the new forms as options"
---
`domain::period` decides a period in one place: `DerivedKey` gives the value of `@day`, `@week` (ISO) and `@month` for a moment at a `UtcOffset`, which is a value passed in; the calendar functions live there and the domain reads no clock. DEC-28 adds `@hour` and `@weekday`, which recur and are shown in their own order, and DEC-37 shows the periods from the earliest. `Trial::condition` is the one lookup of a condition by key. The records reader refuses a condition key that starts with `@`, and a key `@...` that is not one of the derived keys is refused on the command line, in the definitions file and in the parameters of a method.

`domain::slice::Slice` holds, beside the cell and the recorded conditions, the offset, the bounds `since` (inclusive) and `until` (exclusive), a group and the conditions on a judgement. `Slice::units` selects units: the latest trial of a unit among the trials the slice selects is found by one function and decides the unit's period, its derived keys and its group, before the selection of a metric narrows the trials; recorded conditions are matched trial by trial as before. The offset is how a time is read, not a filter. `Judged` selects by the standing judgement of a lens, read through the same function as a rate with the default rule (the last judgement stands), whatever rule a metric has; `--reason` needs a bad verdict with that reason. A condition no unit of the slice holds selects nothing and the report says so.

`domain::group::grouping` orders the values of a key by their count, then `not recorded`, then the values folded for having fewer units than `min_units`; `by-factor`, `value-by-factor`, `by-reason` with `keys` and `report --by` all call it. `app::usecase::report_by` gives every metric for each group.

`ValueSummary` gains the sum, the mean, the 90th percentile (linear interpolation at (n-1)p, the one quantile function, shared with the resampling) and the share of the largest tenth from 10 units.

A chart keeps the list of its signals; `episodes` gathers signals with fewer than a gap of points between them (20 unless given). `chart --signals` and the parameter `list` of `cusum` and `xmr` print them; a value chart lists points to look at, never signals.

`infra::view` has a compact text of a finding, one line a part. `--param` reads its value as a TOML value, then as a number, then as text, through the conversion the definitions file uses; a date, or a date and time with an offset, is a moment (DEC-30), and a time alone or a date and time with no offset is refused.

`Comparison::with_costs` takes the rate series and the cost series of both groups and reads the cost over the units with both, by the matching `utility` uses, and reports the counts.
