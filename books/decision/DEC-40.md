---
id: "01a27c0f-4c70-720c-9344-a80039ba6117"
key: "DEC-40"
rejected: ["The line of the units only when no metric counted one: a line that comes and goes has to be explained, and the count is as much use beside figures (a metric with a selection of its own reads fewer units than the slice holds)", "Printing the row of a metric left out again, with its counts: DEC-24 took those rows out because a metric that is not recorded filled the output; the counts fit in the closing line", "Words for each cause in place of the counts (`no judgement`, `no value`): a metric can lack both on different units, and the counts are the form every row of a figure already has", "The units in the header of every command: `chart`, `compare` and `analyse` state the units of what they read in their own places, and nothing asked for the line there", "A count made by the view from the rows: every metric may have a selection of its own, so no row holds the units of the slice"]
serves: ["REQ-38"]
title: "`report` prints the units of the slice before the figures, and the counts of a metric left out after its name"
---
`Slice::unit_count` gives the units a slice holds: those `Slice::units` selects before a metric narrows them. `usecase::report` and `usecase::report_by` put it in `Report::units` and `ByReport::units`.

`infra::view` prints it after the header and the judgement conditions no unit holds, before the figures: `units of the slice: <n>`, and for none `units of the slice: 0 (the slice selects no unit)`. `report`, `report --by` and its compact form print the line always. A slice holds no unit when its cell, a condition or its period has no trial, and also when a judgement or a value it asks for is on no unit; the lines of the header before it name those two where they are the cause.

The closing line of DEC-24 names each metric left out; a metric that reads some units of the slice now has its counts after its name, in the words of a row of a figure (`review v1 (units 2: counted 0, no judgement 2, absent value 0)`), for `report --by` added over the groups. A metric that reads no unit of the slice has its name alone, as before: either the slice holds no unit, which the line of the units says, or the metric has a selection of its own that takes none of them, which is in its definition and not in the text.

The JSON of `report` and of `report --by` gains `units` beside `slice`; the documents of the other commands do not have the key.

`report --by` says `no metric is defined` only when it has groups and no row. A slice that holds no unit has no group, so `report --by` prints the line of the units and its heading and then no row and no closing line: it names no metric there, where `report` on the same slice names each. The line of the units says what is the matter.
