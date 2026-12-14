---
id: "01a26cfe-7c80-73ff-9d32-657d8fbe566a"
key: "DEC-10"
rejected: ["Prices in the domain: a price table is a file of the outside world that changes without the code", "A part of the cost for a run with an unpriced model: a cost that leaves out a model reads as the whole cost", "Dropping an unpriced run in silence: the absence would have no reason"]
serves: ["REQ-10"]
title: "An adapter of the cost port that reads a usage export and a price table"
---
`infra::usage_prices::UsagePrices` implements `CostSource`. The usage export is JSON Lines with `"v":1` and, a line, `run`, `model` and the token counts `input`, `output`, `cache_read`, `cache_write` (a count left out is 0). The price table is JSON with `"v":1`, the prices of each model in dollars for a million tokens (`input`, `output`, `cache_read`) and `cache_write_multiplier`: a cache write is priced at the input price times the multiplier. One function holds the arithmetic. DEC-26 makes each price of a model optional and lets a line that holds no tokens leave `model` out.

A run with a model the table lacks has no cost at all; it is listed in `Costs::unpriced` with the model, `app::usecase::load` gives its trials that reason for their absent cost, and the views print the runs without a price. The command takes `--usage` and `--prices` together, and not with `--costs`.
