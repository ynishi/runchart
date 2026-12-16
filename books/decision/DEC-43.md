---
id: "01a27c4b-bc24-7571-92bd-1e9574f611e7"
key: "DEC-43"
rejected: ["Proportions everywhere: every method that gives a difference of rates would change, and a difference of 0.004 reads less readily than 0.4pt beside rates with three decimals", "The proportion in `compare` with the word `proportion` after it: the two commands would still give two figures for one difference", "Points in the JSON of `compare` too: `value` and `interval` are numbers of version 1, and a reader of them would get a number a hundred times as large under the same key", "Both forms on the line: two figures for one thing, and a longer line, where one unit answers"]
serves: ["REQ-41"]
title: "`compare` prints the difference of two rates in points, as a finding does; its JSON keeps the proportion and names the unit"
---
`infra::view::compare::difference_text` writes the difference of two rates for `compare`: the value and the two ends of its 95% interval, each times 100 and printed as `Unit::Points` is printed by `scalar_text` (signed, one decimal, `pt`): `+2.5pt  95% [-1.0pt, +6.0pt]`. The line of a comparison and the line of a before/after reading both call it. One decimal of a point is the third decimal of a proportion, so no figure is lost.

The rates of the groups stay proportions with three decimals, as `report` prints a rate.

In the JSON of `compare` the `difference` of a row keeps `value` and `interval` as proportions and gains `unit` with `proportion`. The JSON of a finding gives a difference of rates in points and has named `points` as the unit of that figure since it was added. So each document says what its number is, and no number under an existing key changes.

The domain is as it was: `Difference` holds proportions, and the methods make their figures in points (DEC-9 says so of `posterior-difference` and `utility`; the others have done so since they were written).

The margin of the rule of the units left out is not a difference of the two groups' rates but a parameter that bounds one, given as a proportion (`left_out_margin`); the note of `compare` and the figure of `utility` and `bootstrap-change` print it as it is given, and it stays so.

The same figure from both commands needs the same units on each side. A split of `window-compare` places a unit by the moment of its judgement and `compare --split-at` by its latest trial (DEC-30), so on records where a unit is judged after the moment the two can read different rates; then the figures differ because the rates do, not because of the unit.
