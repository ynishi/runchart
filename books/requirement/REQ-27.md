---
id: "01a2750a-bf50-70fd-b892-3d017af4779e"
key: "REQ-27"
grounds: ["F-27"]
title: "A slice can select the units by a comparison of a value, and says how many it left out for want of the value"
---
- A slice takes comparisons of a value of the unit with a bound (`>=`, `>`, `<=`, `<`); every one given must hold.
- The value of a unit is read by the rule a metric of that value reads it by, over the trials the slice selects: for a metric with no selection of its own, the units a comparison keeps are those the metric shows on that side of the bound.
- A unit with no such value is left out, and the output of every command says how many were.
- The line of the slice names the comparisons.
