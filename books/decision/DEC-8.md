---
id: "01a26cfe-7c80-73ff-9d32-65752417f74f"
key: "DEC-8"
rejected: ["A new version of the records form: both keys are optional additions and a version 1 file reads as before", "A reason as a third verdict: the rate would stop being good over total", "Splitting a condition that holds numbers at its median: only named values are numbers by their type", "Deciding the window rule from an interval: the question it answers is about the point rate of the window; the interval is the method wilson"]
serves: ["REQ-8"]
title: "Named values and reasons as optional keys of the records form, and breakdowns and windows as methods"
---
`domain::fact` holds `ValueName` and `Reason` as checked texts; a `Trial` has `values` and a `Judgement` an optional `reason`. `infra::facts_jsonl` reads `"values": {"name": number | {"absent": "reason"}}` on a trial and `"reason"` on a judgement; a value named `cost` or `duration`, a value that is neither a number nor an absence, and a reason on a good verdict make the line unread with why. `ValueOf::Named` reads a named value and `ValueOf::from_name` is the one place that knows the names `cost` and `duration`. With no definitions file, a value metric is listed for each value name found.

`Metric::factor_units` gives one unit for each counted unit of a rate: the verdict and the reason of the standing judgement, the conditions of the unit's latest trial, and each value summed over its trials (a value absent in a trial is left out).

The methods: `by-factor` (parameters `keys`, `split`: the rows of a key add up to the units, the spread leaves out `not recorded` and is not given for one value, and a named value can be split at its median), `by-reason` (parameter `latest`: the rows add up to the bad units), `window-compare` and `window-rule` for a rate (parameters `n`, `rule`: `baseline` compares the point rate of the window with the baseline, `none-bad` asks that none of the latest N is bad), `value-window-compare` and `value-window-rule` for a value (parameters `n`, `limit`). The two comparisons take `split`, a moment, in place of `n` (DEC-30). `by-factor` takes `bins`, the cut points of a named value, beside `split` (DEC-31). The windows follow the order of the series, and the median of an even count is the mean of the two in the middle.

The bad units by reason are shown by `analyse`, not by `report`.
