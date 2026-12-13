---
id: "01a26cfe-7c80-73ff-9d32-6571bfa7d840"
key: "DEC-7"
rejected: ["One closed enum of methods matched in the use cases and the views: every new method would touch three layers", "A result type for each method: the views would have to know every method", "Parameters read by serialisation in the domain: the domain would depend on a file format", "Reading unknown parameters as ignored: a mistyped key would change nothing and say nothing", "Rewriting report, chart and compare over the new form now: their version 1 output would change"]
serves: ["REQ-7"]
title: "Four traits by input shape, one Finding, parameters taken key by key, and one list of methods"
---
`domain::analysis` holds the extension point. An analysis implements the trait of the input it reads: `RateAnalysis` (a series of verdicts with the baseline), `ValueAnalysis` (a series of values), `GroupAnalysis` (two groups of one rate, with the value metrics it asks for, and whether an experiment assigned the groups) or `FactorAnalysis` (the units of a rate with their conditions, values and reasons). Each returns a `Finding`: the method, the `Evidence` (enough, too few with the counts, or unavailable with why), labelled `Quantity` figures with a unit of measure, parts, notes, and a `Conclusion` that `Finding::with_conclusion` refuses unless the evidence is enough.

`METHODS` is the only list of the methods. `analysis::build` finds a method by name, lets its constructor take the keys it reads from `Params`, and refuses any key left; the constructor of a `Method` is not public, so `build` is the public route. `Shape::fits` is the one place that pairs an input shape with the kind of a metric; `Definitions::new` and the use case both call it. The definitions file reserves `metric`, `experiment` and `method` in an `[[analysis]]` table; every other key is a parameter.

The computations of the first version are also methods (`wilson`, `summary`, `cusum`, `xmr`, `newcombe`) that call the same code as before; the set-up of a CUSUM from its parameters is one function (`CusumSpec::from_definition`) used by `[[chart]]` and by the method. `app::usecase::analyse` runs what the definitions hold and `analyse_one` runs one method named on the command line; `infra::view` prints a `Finding` as text and as JSON without naming a method. The commands are `runchart analyse` and `runchart methods`.

`report`, `chart` and `compare` keep their version 1 rows, which do not name a method; only the rows of `analyse` do.
