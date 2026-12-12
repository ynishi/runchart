---
id: "01a26c13-bb29-75c0-85fe-05c01a4e542b"
key: "REQ-6"
grounds: ["F-6"]
title: "Costs come in from another tool's export without its rules, and results go out in a form a tool can read"
---
- The cost of each run is read from an export and joined to trials by the run key. The two tools share the file form and nothing else.
- A cost that reaches no trial is reported as unattributed; a trial no cost reaches has an absent cost with a reason, not 0.
- Every command can print one JSON document with a version, carrying the same values as the text.
