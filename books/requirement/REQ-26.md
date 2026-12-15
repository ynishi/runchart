---
id: "01a274e7-b275-7147-8eee-3083aabb8bad"
key: "REQ-26"
grounds: ["F-26"]
title: "The hour of the day and the day of the week are derived keys, shown in clock and week order"
---
- `@hour` (`00` to `23`) and `@weekday` (`Monday` to `Sunday`) are derived from the time of a unit's latest trial at the declared offset, and are used wherever a derived key is: a slice, a breakdown, a factor of a method.
- A breakdown shows their values in clock and week order, whatever the counts. The values of every other key keep their order (REQ-35 asks for the periods in the order of the dates).
- Where a period is asked for (a chart of a rate over periods), they are refused: their values recur and do not follow each other in time.
- An experiment refuses them as its condition, as it refuses a period: the time a unit was worked at was not assigned.
