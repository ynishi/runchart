---
id: "01a26c13-bb29-75c0-85fe-05c12f6e508a"
key: "DEC-6"
rejected: ["Depending on the other tool's crate: the types of its domain would leak in", "Copying price tables: they would have a second place", "A result type of its own for JSON: the two views would drift apart"]
serves: ["REQ-6"]
title: "An adapter that reads a run key and a named cost key from a JSON Lines export, and a JSON view built from the same result as the text"
---
`infra::tokenprobe_export::CostExport` reads lines with `"v":1`, takes `run` and the cost under the key the caller names (`--cost-key`, `cost_usd` unless given), and adds up the costs of one run. A line without a run or without a cost is passed over; a line of another version or with a cost that is not a number at or above 0 is unread. A file in which lines name a run and not one has a cost under the key is refused, so a wrong key is not read as no costs.

`app::usecase::load` joins the costs. The cost of a run is counted once: the earliest trial of the run takes it and the run's other trials are marked as carried by that trial (`Measure::Carried`), which adds nothing and is not absent. When a trial of the run has a cost of its own in the records, the records stand. The rest of the costs are listed as unattributed.

`infra::view` builds the text and the JSON from the same result value. The JSON form is defined by serialisable types in the view, filled from the result; the domain types carry no serialisation. The JSON has `"v":1`, the command, the slice, the account of the input and one row a figure, with each state and verdict as its name.
