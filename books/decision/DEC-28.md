---
id: "01a274e7-b275-7147-8eee-308412547b3e"
key: "DEC-28"
rejected: ["A type of its own for the keys that recur, apart from `DerivedKey`: every place that reads a condition by its key would have to know two types, and only the chart over periods and the order of a breakdown tell them apart", "The weekday as a number (`1` to `7`): it would sort by itself, but a reader would have to know which day is 1", "Every derived key in the order of its values: a breakdown by `@day` or `@week` over a long span is read for its largest groups, and the order by count is what shows them", "Hours and weekdays with no unit shown as empty groups: a breakdown shows the values the units have, and an empty group would need a rule for every other key too", "The hour with its minutes or as a range (`09:00-10:00`): the value is a key of a group and is typed after `--where`, so it is kept short"]
serves: ["REQ-26"]
title: "`@hour` and `@weekday` are derived keys that are no period; a breakdown shows them in turn"
---
`domain::period::DerivedKey` gains `Hour` (`@hour`, the hour of the local time as two digits) and `Weekday` (`@weekday`, the English name of the day, Monday first as ISO 8601 counts them). `DerivedKey::value` gives them from the moment and the offset, as it gives the periods. `DerivedKey::is_period` tells the three periods from the two keys that recur, `PERIODS` lists the periods, and `period_from_name` reads a period by its name.

A p chart groups by a period: `PeriodSpec::from_params` reads `period` by `period_from_name`, so `@hour` and `@weekday` are refused with the keys it takes, and `PeriodSpec::new` refuses them with `ChartError::NotAPeriod`. An experiment refuses every derived key as its condition (`DefinitionsError::PeriodCondition`); its words say a period for a period, and for the two others that the time a unit was worked at was not assigned.

`domain::group::grouping` takes a `GroupOrder`: `MostUnitsFirst`, the order it had, or `InTurn(key)`, the order of `DerivedKey::turn` (the hour as a number, the place of the weekday in the week), a value with no turn after the others. `GroupOrder::of` gives `InTurn` for `@hour` and `@weekday` and `MostUnitsFirst` for every other key (DEC-37 gives the three periods their turn as well, against the third alternative rejected here), and the four breakdowns (`report --by`, `by-factor`, `value-by-factor`, `by-reason` with `keys`) ask it. Folding by `min_units` and the group of units without the key are as they were.

The refusals that list the derived keys build the list from `DerivedKey::ALL` (`DerivedKey::listed`), so it is written once.
