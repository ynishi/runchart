---
id: "01a26c13-bb29-75c0-85fe-05b544328225"
key: "DEC-3"
rejected: ["Counting the trials or the items inside a unit as observations: they are not independent, and the interval comes out too narrow", "The Wald interval: it cannot be trusted at small counts (Brown, Cai and DasGupta 2001)", "A Bayesian estimate of the rate: it needs the quantiles of the beta distribution, which means a dependency or an implementation of the incomplete beta function", "A code path of its own for a named cell or condition: the part and the whole would drift apart"]
serves: ["REQ-3"]
title: "Series of units from a metric definition, the Wilson interval at 95%, the standing by the interval, and the report command"
---
`domain::metric`: a `Metric` has an id, a version, a selection and a kind (a rate of a lens, or a value: cost or duration). `Metric::series` groups the selected trials by unit and gives one point a unit in order of time, with `Counts` (selected, counted, no judgement, absent value). For a rate the standing judgement is the last of the lens by default, or the first when the definition says so. The value of a unit is the sum over its trials.

`domain::estimate`: the Wilson score interval at 95%, a closed formula. The standing against a baseline (0.8 unless defined) is at or above when the lower end is at or above it, below when the upper end is below it, and cannot tell otherwise. A value is summarised by its count, median and largest value.

`domain::slice`: a slice is a filter on the cell and the conditions of a trial and an argument of every use case.

The baseline is part of the definition of a rate. `Metric::figure` makes the figure of a metric over a slice, so the estimate and its standing are made in the domain and a use case only collects them. A judgement of a trial counts for the trial's unit whether or not the metric selects that trial.

`app::usecase::report` gives one row a metric; without a definitions file the metrics are a rate for each lens in the records, and cost and duration. `infra::view` prints the result, and the `runchart report` command builds the adapters and calls the use case. Exit code 3 says a result was printed and some lines of the input were not read.
