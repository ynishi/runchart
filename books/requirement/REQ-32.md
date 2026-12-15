---
id: "01a27a1e-12cd-7662-a347-a96da056ef12"
key: "REQ-32"
grounds: ["F-32"]
title: "The notice of unread lines counts the lines of one fault together, whatever each line names"
---
- Lines not read for the same fault are one entry of the default notice, with their count and the first of them, also when the reason of each names something of its own line.
- What a line names of its own (the id, the line of the trial that stands) is still read in the notice, with that line.
- The count of an entry can be checked against the JSON.
- `--unread all`, the reason of a line in the JSON, and the exit code do not change.
