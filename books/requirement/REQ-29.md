---
id: "01a27808-2845-70e9-8f17-2970ad5c8652"
key: "REQ-29"
grounds: ["F-29"]
title: "The rate of a metric can be broken down by the ranges of a value between cut points the reader declares"
---
- The reader gives the cut points of a value; the breakdown has a row for each range between them.
- Each row is headed by the bounds of its range, so the units of a row can be selected again as a slice.
- A value at a cut point is in the range above it, as a slice by `>=` keeps it.
- The rows add up to the units: the units without the value are a row of their own.
- Cut points that are not numbers in rising order are refused, not sorted or dropped.
