---
id: "01a27c0f-4c70-720c-9344-a7ff0b9966c9"
key: "REQ-38"
grounds: ["F-38"]
title: "`report` states how many units the slice holds, and what the units of a metric left out lack"
---
- `report` and `report --by` state how many units the slice holds, whatever the metrics count of them, also when no metric counts one.
- A slice that holds no unit says so in words that point at the selection.
- A metric left out of the text says whether its units carry no judgement or no value, with how many.
- The JSON of `report` holds the units of the slice.
- `report --by` on a slice that holds no unit does not say that no metric is defined.
- The other commands and the rows of the figures are as they were.
