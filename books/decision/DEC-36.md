---
id: "01a27a84-2d13-7338-8985-5896b5d64ef6"
key: "DEC-36"
rejected: ["Changing the doc to say such a unit is left out: the indicator would go on losing the units it is most often written to compare with, and whoever wants them as 0 would have to write the condition on every unit", "Leaving such units out by default and taking `absent = \"other\"` to count them: the plain form of the variable would not mean what `equals` says, 1 for the text and 0 otherwise", "A third level of the variable for such units: one variable would become two, against the limit on the variables and the size rule, without being asked for", "The same key for a `map` variable: a map names the texts it gives a number, and a unit without the condition has no text to look up; a number for it is not asked for", "Counting such units as 0 without saying so: a reader could not tell a fit over units of two kinds from one where most units record nothing"]
serves: ["REQ-34"]
title: "`logit`: an `equals` variable is 0 for a unit that does not record its condition, `absent = \"left out\"` leaves such units out, and a note counts them"
---
`Source::Equals` holds `absent` (`Absent::Other` or `Absent::LeftOut`), read from the key `absent` of the variable: `"other"`, the default, or `"left out"`. `Variable::of` gives a unit whose condition is the text 1, a unit whose condition is another text 0, and a unit that does not record the condition 0 under `Other` and no number under `LeftOut`, so that it is left out and counted with the units missing a variable as DEC-9 says. The key is refused with a `map` and is unknown for a value; another text for it is refused with the two it takes.

Under `Other` the finding carries one note for each such variable when some units fitted do not record its condition (`Variable::absent_note`): the name of the variable, how many of the units fitted they are, the condition and the text, and the key that leaves them out. With no such unit there is no note. `Logit::analyse` adds the notes to whatever `Logit::finding` answers, so a finding with a reason and no figures carries them too: the reason of a separation counts these units among `other than`, and a condition that no unit records, a misspelt key among them, leaves a variable of one value. The words of a level in the reason of a separation (`<condition> other than <text>`) hold for these units as they are.

A key derived from the time is on every unit, so the choice changes nothing for it.

The figures of a `logit` with an `equals` variable change on records where some units do not record its condition: the units once left out are now fitted.
