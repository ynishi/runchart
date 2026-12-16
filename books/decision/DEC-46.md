---
id: "01a27c9d-bdaa-711b-8307-5900ef1b37f9"
key: "DEC-46"
rejected: ["A label of the first words with paths and numbers taken out: what is a path or a name is not known to the hook, and whatever the rule misses is in the records", "One reason, `error`, for every failure: nothing of the text would be written, and `by-reason` would have one row", "The name of the tool as the reason: the tool is already a condition of the trial, and it does not say how the call failed", "The kind decided over the whole error text: the rest of an error is often the output of the tool, with words of every kind, and the kind would follow what the tool printed", "A hash of the text as the label: two errors that differ by a path or a number would be two reasons, and a reader could not tell what either is"]
serves: ["REQ-44"]
title: "The example hook gives a failed tool call one of nine kinds from the first line of its error, and writes no word of the text"
---
`kind_of` in `examples/hooks/record.py` reads the first line of the error text of a failed tool call, at most 400 characters of it in lower case, and returns the first kind of `KINDS`, in their order, whose words that line holds: `timeout`, `rate-limit`, `network`, `denied`, `too-large`, `not-found`, `invalid-input`, `exit-code`; or `error` when none does or there is no text. The words of each kind are a pattern beside its name, each a whole word of the line (the codes of a network error also inside a longer word), so that a word inside another (`quota` in `quotation`) does not decide. The function returns a word of the list and no part of the text.

The judgement of `tool-ok` on a failed call has `interrupted` as its reason when the call was interrupted, as before, and otherwise the kind. The judgement of `uninterrupted` on an interrupted prompt has `interrupted`, whatever reason the runtime gives. The judgement of `review` has `reject`, as before. So every reason the hook writes is a word the hook holds.

The order of the kinds decides between two that both fit a line; the more particular causes come first and the exit code of a command last. Only the first line is read, so the output of a command after `Exit code …` does not decide.

The doc of the hook lists the kinds with the words of each, says why the text is not written, and that the list is a start to change to the failures of the reader's own tools.

Records written before hold the labels they have, and are read as any reason is: a reason is a text of the records form. The hook cannot write them again, the inputs being gone; the changelog tells a reader to put `error` in place of the reason of the old bad judgements of `tool-ok` and `uninterrupted`, or to leave those lines out, before a report of them is shared.
