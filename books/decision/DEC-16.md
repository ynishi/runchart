---
id: "01a26f10-f757-7176-b714-cc0bc16af602"
key: "DEC-16"
rejected: ["Refusing in the adapter of the file: the rule is about experiments, not about TOML, and a library user builds definitions without the file", "Withholding the verdict when the groups overlap only a little: any threshold of overlap would be arbitrary, and partly overlapping groups can still have been assigned", "Reading the time range from the moment of the verdict: a slice reads a unit at its latest trial, and the two must agree", "A flag beside `assigned` in the analysis groups: two booleans would allow a state that cannot be"]
serves: ["REQ-16"]
title: "Definitions refuse an experiment on a derived key, and an experiment reads the time range of its groups"
---
`Definitions::new` refuses an experiment whose condition is a `DerivedKey` with `DefinitionsError::PeriodCondition`, whose message names `compare --by <key>`. `period::TimeRange` is the span of a set of moments. `Experiment::assignment` takes the time range of each group (the moments of the units' latest trials in the group's slice) and gives `Assignment::ApartInTime` when the two do not overlap at all, `Assigned` otherwise or while a group has no unit.

`compare_experiments` builds the comparison and the two ranges in one place (`compare_slices`); an experiment apart in time becomes `CompareKind::ApartInTime` with both ranges: the view prints the figures, the range of each group and the note `APART_IN_TIME`, and no verdict (JSON assignment `apart_in_time`, state `not_judged`, `time_ranges`). An analysis of such an experiment is run with `assigned = false`, so every group method gives what it gives for groups split after the fact, and the finding carries the note.
