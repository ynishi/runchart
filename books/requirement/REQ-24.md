---
id: "01a273e9-9fa5-7549-8da1-4b80e50965a0"
key: "REQ-24"
grounds: ["F-24"]
title: "A price is needed only where it is used, a small value keeps its figures, and a run can be stated to have used nothing"
---
- A price table that leaves a price out is read. The price is needed only by a run that used tokens of that kind; then the run has no cost, and the reason names the kind, the model and the first line of the usage that needs the price.
- A value of a metric is printed so that two small values that differ do not read alike; the rule is stated in the docs, and a value that printed well before prints as before.
- The usage export can state that a run used nothing, which gives it a cost of 0; the docs say what a run with no line means.
