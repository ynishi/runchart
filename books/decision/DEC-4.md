---
id: "01a26c13-bb29-75c0-85fe-05b987e22838"
key: "DEC-4"
rejected: ["A p chart over subgroups: the results arrive one at a time and have no natural subgroup (over derived periods it is DEC-18)", "Limits computed again with every new point: a drifting process would move its own limits", "Printing signals only: the absence of a signal would look like nothing was checked", "Wording a signal on a cost or a time like one on a rate: XmR raises more false signals on skewed values (Khakifirooz, Tercero-Gomez and Woodall 2021)", "An approximation of the limit: on the grid the average run length is computed exactly"]
serves: ["REQ-4"]
title: "The Bernoulli CUSUM on a grid for a rate, XmR for a value with a weaker signal, and a state that is always printed"
---
`domain::chart`.

A rate: the Bernoulli CUSUM after Reynolds and Stoumbos (1999). A failure counts as 1; `C_t = max(0, C_{t-1} + x_t - k)` with `k = ln((1-p0)/(1-p1)) / ln(p1(1-p0)/(p0(1-p1)))`, and a signal when `C_t > h`. `k` is replaced by a reference value `a/m` strictly between `p0` and `p1`, with `m` at most `MAX_GRID` (DEC-17), which puts the statistic on a grid. A chart may also watch the lower side, a fall of the rate of failure, with a design of its own (DEC-17). On the grid the average number of observations to a false signal is the sum over `t` of the probability that no signal came in the first `t` observations, computed from the distribution of the statistic. `h` is the smallest limit whose average reaches the target (370 unless defined), and the value reached is printed. `p0` is declared, or taken from a reference period of at least 20 points.

A value: XmR with the constants of the NIST handbook for a moving range of two (2.66 and 3.267), from a reference period of at least 8 points. The rules are a value outside the limits, a move above the limit of the range, and 8 values in a row on one side of the centre line. Its signal is the state `LookAt`, a variant of its own, worded as a point to look at.

The reference period is the first N points or every point strictly before a moment (DEC-19). A definition whose period declares fewer points than its method needs is refused, and a period up to a moment that holds too few points is a state of its own, which says the definition has to change. The target is at most 10000, so that the average a limit gives is summed to the end. Whether a method fits a metric is decided in `domain::definitions` alone: `ChartDefinition::draw` pairs the method with the series. The first signal is reported, and the chart goes on after it (DEC-11). The views match every state, and `runchart chart` prints each chart's state on its own line.
