---
id: "01a27a1e-12cd-7662-a347-a96e8ccccb63"
key: "DEC-34"
rejected: ["Taking the id and the line out of the reason itself: `--unread all` and the JSON would no longer say which trial stands, and a reader of one line needs that", "Grouping in the view by a pattern over the text of the reason: the view would have to know the wording of every adapter and use case, and a count could not be checked against the JSON (the ground DEC-24 gave)", "A kind for every reason of every adapter, such as a line that is not JSON with its column taken out: those faults were not seen in bulk, and each needs its own decision on what the line adds", "Another exit code or a shorter closing line when the lines are of one kind: the exit code says whether every line was read"]
serves: ["REQ-32"]
title: "An unread line may carry a kind apart from its reason; a trial left out for its id has one, and the notice and the JSON use it"
---
`app::ports::Unread` gains `kind: Option<UnreadKind>`: `name`, the fault in words that hold nothing of one line, and `detail`, what this line adds. `Unread::group` is the name of the kind, or the reason when there is none; it is what a listing counts by.

`usecase::rejected_line` gives the two unread lines of a trial left out for its id a kind: `SAME_TRIAL_AGAIN` with the detail `the trial <id> of line N`, and `OTHER_TRIAL_UNDER_THE_ID` with the detail `the id <id> of line N` (with the file of the first trial when it is another). Their reasons are word for word as before. Every other unread line has no kind.

`infra::view::unread_text` with `UnreadListing::First` groups by `Unread::group` and names a line that has a kind as `<source>:<line> (<detail>)`. `UnreadListing::All` prints the reason of every line as before. Each line of the JSON `input.unread` gains `kind`, the text of `Unread::group`, so the count of an entry of the notice is the count of the JSON lines with that `kind`: the ground on which DEC-24 kept the reason word for word is kept, on another key.
