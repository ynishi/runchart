---
id: "01a27c3b-76ce-71fc-baee-117ef53a5541"
key: "DEC-42"
rejected: ["Keeping the refusal and writing the form of the key in its message: the two doors would still ask different things of one method, and the first run would still fail", "A default of the analysis of its own (a fixed count): one method would have two defaults, and the figures of `analyse` and `chart` on the same records would differ", "The default without a note: a baseline that is the first stretch of the series moves as records are added, and a reader who did not choose it has to be told so, as the line of a chart tells it", "A list of the keys of every method in `runchart methods`: the methods hold no such list, and nothing asked for the others; the line of `xmr` says what the issue asks", "The same for `cusum` here: it also needs `p1`, which `chart` supplies by another rule, and its default baseline is read against the rest of the series (a centre far from it), which its finding would have to say too; that is a change of its own"]
serves: ["REQ-40"]
title: "`xmr` without `reference` takes the default baseline of a chart of a value, and its finding carries a note of it"
---
`build_xmr` reads `reference` as before and, when the key is left out, takes `ReferencePeriod::Default(DEFAULT_BASELINE_VALUE)`: the reference `ChartDefinition::default_reference` gives a chart of a value named on the command line (DEC-19, DEC-22), a tenth of the series held between 20 and 100 points, or half a series shorter than twice that. The chart is the one `ValueChart::of` draws for either door.

A chart drawn on a default baseline holds how it was fitted (`ValueChart::default_baseline`). `value_chart_finding` turns that into one note: `no reference was given: the baseline is the first <n> points (<how the count was chosen>); give reference = { first = N } to fix it`; when the count was shortened to half a short series it says from what, and when half the series is under the 8 points XmR needs it says what the method and the series need. A chart with a reference that was given holds no such fitting and has no such note.

`DefaultBaseline::chosen_words` writes how the count was chosen (`a tenth of the series`, with the bound that held it, or `the default`); the line of the baseline of a chart and the note both call it.

The three default counts (`DEFAULT_BASELINE_RATE`, `DEFAULT_BASELINE_VALUE`, `DEFAULT_BASELINE_PERIODS`) are now in `domain::chart`, beside `DefaultCount`, and `domain::definitions` gives them on under the same names: an analysis reads one of them, and `definitions` already reads the analyses, so the constants could not stay above both.

The summary of `xmr`, which `runchart methods` prints, names the key and what stands in for it.

`cusum` is unchanged: it asks for `p1`, and for `reference` when `p0` is not given.
