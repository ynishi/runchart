---
id: "01a27c5d-24f0-7687-acb7-a04bf0986b04"
key: "DEC-44"
rejected: ["`NAME<OP>N` or `NAME OP N` as the name: the first holds the brackets again, and the second shows spaces the option does not take", "A name without the brackets of the help (the usage written by hand): every other option would still be shown by the library, and the usage would have to be kept in step by hand", "Four options, one for each comparison: the form `NAME>=N` is what the output already writes for the slice (`value cost>=3`), and one option reads it"]
serves: ["REQ-42"]
title: "The value of `--where-value` is named `BOUND`, and the text of the option spells out a bound"
---
The option keeps its name and what it reads (`ValueBound::read`). Its value is named `BOUND` in the definition of the command line, so the help shows `--where-value <BOUND>`. The text of the option, which the help prints under it, says that a bound is a name, a comparison and a number, gives the four forms (`NAME>=N`, `NAME>N`, `NAME<=N`, `NAME<N`) and an example in quotes (`'cost>=10'`), and goes on as before with the names it takes.

The option is defined once for every command that takes a slice, so `report`, `chart`, `compare`, `analyse` and `agree` show it the same way. The usage in the doc of the crate is written to match.
