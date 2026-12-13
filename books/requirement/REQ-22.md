---
id: "01a2705c-37aa-7d64-9332-868c0756ad9b"
key: "REQ-22"
grounds: ["F-22"]
title: "The text of a large file stays short: empty metrics named once, unread lines counted by reason, and a table for `report --by`"
---
- A metric with no counted unit in the slice (with `--by`: in any group) is left out of the text and named in one closing line; the JSON keeps its rows.
- The notice of unread lines counts them by reason and names the first few lines of each; every line is listed on asking. The JSON lists every line whatever the notice, and the exit code does not depend on the listing.
- `report --by` has a compact text form: one row a group, the metrics as columns, each figure as the long form prints it.
- Where the grouping by reason falls short, the docs say so.
