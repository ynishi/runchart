---
id: "01a26cfe-7c80-73ff-9d32-657c5f99ef09"
key: "REQ-10"
grounds: ["F-10"]
title: "The cost of a run from its token usage and a price table"
---
- The cost of each run is computed from a usage export (the tokens of each model) and a price table, and joined to trials as a cost read from an export is.
- A run that used a model missing from the table has no cost, and the model is named as the reason; a model whose tokens are all 0 costs nothing and is not named.
- The two files are versioned forms of this project, and the price arithmetic is in one place.
