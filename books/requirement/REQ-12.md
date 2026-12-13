---
id: "01a26dd1-2906-734a-bb8a-f5a3174f9dec"
key: "REQ-12"
grounds: ["F-12"]
title: "Every metric by a condition, periods from the time of a trial, totals, a compact form, the signals of a chart, and selection by a judgement"
---
- One command gives every metric for each value of a condition; the values with few units can be folded, and for each metric the rows add up to the whole.
- A period is read from the time of a trial: a slice by time, and the day, the week and the month as keys wherever a condition key is taken, at an offset from UTC that is given. A unit is in exactly one period and one group, the same for every metric.
- The summary of a value gives its sum, its mean and its 90th percentile beside the median.
- An analysis can be printed one line a part, from the finding alone.
- A chart can list its signals and the episodes they gather in.
- A list and a table can be given as a parameter on the command line.
- `compare` and `utility` read a cost over the same units.
- The units a lens judged in a given way, or with a given reason, can be selected on every command, and a reason can be broken down by a condition.
- A key that is misspelt is refused, not read as nothing.
- Without the new options the output keeps what it had, except the added figures of a summary and the corrected cost of `compare`.
