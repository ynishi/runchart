---
id: "01a26c13-bb29-75c0-85fe-05b18a8debe1"
key: "DEC-2"
rejected: ["A form without a version: a changed form would be read wrongly in silence", "Ignoring keys the form does not have: a misspelt key would lose a value without a report", "Taking the OpenTelemetry GenAI conventions as the core contract: they are in development and have no release; an adapter can read them when they settle", "Failing the whole file on one bad line: one writer's mistake would hide every other record"]
serves: ["REQ-2"]
title: "Trials and judgements as checked types, and a JSON Lines form, version 1, with one adapter"
---
`domain::fact` holds `Trial`, `Judgement`, `Records` and the checked texts (ids, cell, lens, run key, condition key). A measured value is `Measure::Present` or `Measure::Absent` with a reason. A judgement is of a unit of work or of one trial, and a judgement of a trial counts for the trial's unit. A moment is milliseconds since the epoch; the domain reads no clock. The ids of the trials of `Records` are distinct.

`infra::facts_jsonl` reads the form: one JSON object a line, with `"v":1` and a `kind` of `trial` or `judgement`. The line goes through a DTO and a mapper. A value left out of a trial is absent with the reason "not recorded". A key the form does not have makes its line unread. `infra::time` reads and writes RFC 3339.

The program is a synchronous batch.
