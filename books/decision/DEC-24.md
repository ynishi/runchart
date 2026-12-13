---
id: "01a2705c-37ad-79cf-a981-8e95cb6f3a23"
key: "DEC-24"
rejected: ["Leaving a metric with no counted unit out of the JSON too: a reader of the JSON would lose the counts that say why it is empty", "Grouping reasons by a pattern with the trial id or the column taken out: a reason would no longer be the text the JSON holds, and the count of a reason could not be checked against the JSON", "Giving only the count of each reason: the reader could not open one line to see what is wrong with it", "Another exit code when the notice is cut short: the exit code says whether every line was read, not how the notice lists them", "A compact form in the JSON, or a key there for the counts over every group: the JSON already holds a row for each group and metric, and those counts are their sum"]
serves: ["REQ-22"]
title: "Metrics with no counted unit named in one closing line, unread lines counted by their reason word for word, and a table for `report --by`"
---
`infra::view` leaves out of the text of `report`, `report --by` and its compact form every metric with no counted unit in the slice (with `--by`: in any group) and closes with `metrics left out, no unit of the slice counted: <metric>, … (--json gives them)`; the JSON is unchanged.

`unread_text` takes an `UnreadListing`. `First`, the default, gives a line a reason in the order first met, `<n> lines not read: <reason> (at <source>:<line>, …)`, naming the first `UNREAD_SHOWN` (3) lines and `and <m> more`; the closing count adds `; --unread all lists every line` when lines were left out. `All` lists every line as before. A reason is its text word for word, as `input.unread[].reason` holds it; a reason that names something of its own line (the id and line of a trial seen before, a column) stays one a line, a known limit stated in the module doc. `--unread first|all` is an option of every command that reads records, and `finish` picks the exit code whatever the listing.

`report --by --compact` (`report_by_compact_text`; it needs `--by` and conflicts with `--json`) prints the header and heading of the long form, a table of one row a group with the metrics as columns (a rate: `good/total`, `rate`, `95%`; a value: `n`, `median`, `p90`, `sum`, each printed as the long form prints it), and `over every group: …` with the counts of each metric added over its groups (`Counts` adds).
