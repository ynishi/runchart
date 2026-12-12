---
id: "01a26c13-bb29-75c0-85fe-05bc56c330bb"
key: "REQ-5"
grounds: ["F-5"]
title: "The definitions are the user's file, and two groups are compared under one definition and judged only at a count declared beforehand"
---
- One file holds the metrics, baselines, charts and experiments. A definition without a version is refused, and a key the program does not read is reported.
- The difference of two rates is given with an interval.
- Two series are compared only when they are of the same metric, version and lens.
- An experiment declares its groups, its metric and the count each group needs. The figures are printed at any time; a verdict only once every group reached its count.
- Groups assigned by an experiment and groups split after the fact are worded differently.
