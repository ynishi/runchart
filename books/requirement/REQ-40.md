---
id: "01a27c3b-76ce-71fc-baee-117de9681c72"
key: "REQ-40"
grounds: ["F-40"]
title: "`xmr` takes the same baseline from `analyse` as from `chart` when none is given, and says which it took"
---
- `analyse --method xmr` with no `reference` runs, on the baseline `chart --metric` takes for a value.
- The finding says that no reference was given, which baseline was taken and how it was chosen, and what to write to fix it.
- A series too short for the default says what it needs.
- A `reference` that is given is read as before, and its finding is as before.
- `runchart methods` shows the key and its default for `xmr`.
