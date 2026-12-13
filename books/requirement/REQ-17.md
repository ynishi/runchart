---
id: "01a26f10-f757-7176-b714-cc0e6c6439a7"
key: "REQ-17"
grounds: ["F-17"]
title: "A CUSUM on either side with its count read against chance, a p chart over derived periods, and the chart of a metric named on the command line"
---
- A CUSUM of a rate may watch the upper side, the lower side or both; each side has its own statistic, signals and restart.
- Beside its count of signals, a CUSUM gives the number expected by chance in a series of its length at its in-control run length, computed in the domain by a stated method, and says whether the count is within it.
- A chart of a rate grouped by `@day`, `@week` or `@month`: the centre is the pooled rate of a declared baseline, each period has its own limits from its own count by a stated rule, a period under a declared count is shown and not judged, and signals and episodes are as for the other charts.
- `chart --metric NAME` draws the default chart of a metric without a definitions file, with the baseline from a declared window or a documented default, and `--param` sets what a definition would set. The output states the baseline window and the centre, and the same chart in a definitions file gives the same output, but for the words that name what to change (REQ-19).
- A chart defined in a file, and a chart of one side, read as before.
