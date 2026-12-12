---
id: "01a26c13-bb29-75c0-85fe-05b07045ec8d"
key: "REQ-2"
grounds: ["F-2"]
title: "Records in one vocabulary, read from a documented form that carries its version"
---
- The domain holds trials, judgements and units of work, and nothing of any input format. The order in which cells ran is not a type.
- A value with rules is a checked type; only the value of a condition is free text.
- A value that could not be measured is absent with a reason, never 0, and cannot be read as a number without handling the absence.
- There is one documented form for records, and every line carries its version.
- A line that cannot be read is reported with its file, its line number and the reason; a line of another version is not guessed at. A missing file and an unreadable file are told apart.
