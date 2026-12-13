---
id: "01a2705c-37a8-7e1c-99a0-089e83a4662e"
key: "REQ-20"
grounds: ["F-20"]
title: "A default baseline that grows with the series up to a bound, says how it was chosen, and says when its centre is far from the rest"
---
- The default baseline of a chart of points is a share of the series held between a least and a most count of its method; that of a p chart a fixed count of periods. A series shorter than twice the count still takes half of it, never under the floor of the method, as before.
- The output says how the count of a default baseline was chosen, in the text and in the JSON.
- When the rate after the default baseline of a CUSUM lies outside a stated interval of the baseline's rate, the output says that the baseline is far from the rest of the series and how to give one.
- A baseline the user gave, by an option or in the definitions file, is never changed by these rules and carries none of their words.
- A chart that gets no reading of its centre against the rest says so in the docs, with the reason.
