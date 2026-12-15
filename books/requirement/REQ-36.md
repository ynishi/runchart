---
id: "01a27b14-9ada-7725-af5c-cfc1195d2c42"
key: "REQ-36"
grounds: ["F-36"]
title: "A moment in the output is written at the offset the command was given, with the offset"
---
- Every moment a command prints, in the text and in the JSON, is written at the offset of the command, with the offset in the text of the moment, so a date given at the offset is read back as that date.
- With no offset given the output is as it was: in UTC, ending in `Z`.
- The text of a moment names the same moment whatever the offset: it can be read back as RFC 3339.
- A refusal that names the period of the slice writes its moments the same way.
