---
id: "01a27b00-b1ba-7484-8ff0-c2659775f787"
key: "DEC-37"
rejected: ["Keeping the order by count for the periods, as DEC-28 chose: its reason was that a long span is read for its largest groups, but the count is in every row and the order of the dates is in none, so the order by count hides what cannot be read another way", "An option of the breakdown that chooses the order: every breakdown would take one more parameter for a choice a reader of dates makes the same way each time; nothing asked for the periods by count", "Ordering the values of a period as texts: it holds for years of four digits only, and a year before 0 or after 9999 would stand in the wrong place", "Showing the periods with no unit as empty rows, so that the rows are a full calendar: a breakdown shows the values the units have (DEC-28), and a chart over periods is where a gap in time is read"]
serves: ["REQ-35"]
title: "`DerivedKey::turn` gives a period its place in time, and a breakdown shows every derived key in turn"
---
This overturns one alternative DEC-28 rejected (every derived key in the order of its values) and keeps the rest of DEC-28.

`DerivedKey::turn` returns `Option<i64>` and gives a place to a value of every derived key: for `@day` the day count of the date, for `@week` the year times 100 plus the week, for `@month` the year times 12 plus the month, for `@hour` and `@weekday` what it gave before. Two values of one key compare by it and the number means nothing more. A text that is not a value as `DerivedKey::value` writes it has none: a month or a day outside the calendar, a week outside 1 to 53, parts not written with their digits, a year of fewer than four characters or more than nine digits. The year is read with its sign, so a year before 0 and a year of five digits stand where they belong.

`GroupOrder::of` gives `InTurn` for every derived key and `MostUnitsFirst` for every other key; it stays the one place the order of a key is decided, and the four breakdowns ask it as before. `grouping` is unchanged: a value with no turn comes after those that have one, the folded values and the group of units without the key are as they were.

`DerivedKey::is_period` and what rests on it (a chart over periods, the condition of an experiment) are unchanged.
