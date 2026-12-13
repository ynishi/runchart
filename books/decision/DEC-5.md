---
id: "01a26c13-bb29-75c0-85fe-05bd09a9eb90"
key: "DEC-5"
rejected: ["The interval of Miettinen and Nurminen: it needs an iteration; it stays a later method", "A verdict for groups split after the fact: they say nothing about cause", "A regression of the rate on the conditions: at the counts seen it would give no verdict", "Storing computed figures beside the definitions: a changed definition is applied again to the same records instead"]
serves: ["REQ-5"]
title: "A TOML definitions file, version 1, the Newcombe interval of a difference, and experiments judged at their count"
---
`infra::definitions` reads a TOML file with `v = 1`: `[[metric]]`, `[[chart]]` and `[[experiment]]` tables, with unknown keys refused. `domain::definitions::Definitions::new` checks them against each other: distinct metric ids, a chart and an experiment naming a defined metric, a chart's method fitting its metric, an experiment about a rate and not on a derived period key (DEC-16).

`domain::compare`: `Comparison::new` refuses two series of different keys. The interval of the difference is built from the Wilson interval of each group (Newcombe 1998). `Experiment::judge` gives `Collecting` with the missing counts until both groups reached the count needed, then an effect (the whole interval above 0), the other way (the whole interval below 0), or no effect. An experiment judges a comparison of its own metric only. An experiment has two groups. The comparison also holds the ratio of the median costs of the two groups, for the value metric the experiment names (`cost`) or the command is given (`--cost`); quality and cost are not weighed into one verdict. A slice that already fixes the condition of the split is refused.

`runchart compare` prints the defined experiments, or with `--by` two groups split after the fact, or with `--around` and `--split-at` the units before a moment against those from it on (DEC-20), which get figures and no verdict; an experiment whose groups do not overlap in time gets its figures and no verdict too (DEC-16).
