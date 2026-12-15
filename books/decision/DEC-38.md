---
id: "01a27b14-9ada-7725-af5c-cfc241914e13"
key: "DEC-38"
rejected: ["Writing only the moments that were given as a date at the offset, and the rest in UTC: one output would hold moments at two offsets, and a span beside a heading could not be compared with it at a glance", "Keeping UTC and adding the local date beside it: every line with a moment would grow, and the JSON would need two fields for one moment", "A JSON that stays in UTC while the text follows the offset: the two forms of one report would name one moment in two ways; a reader of the JSON parses RFC 3339, which carries the offset", "Writing the local time with no offset in it: the text would no longer name a moment, and could not be told from one in UTC", "A field of the offset on every type that holds a moment: the offset belongs to the reading of the whole command, which the slice already holds"]
serves: ["REQ-36"]
title: "`Timestamp::at_offset` writes a moment at an offset, and the views write every moment at the offset of the slice"
---
`domain::fact::Timestamp::at_offset` gives the text of a moment at a `UtcOffset`: RFC 3339, the date and the time of day at the offset, milliseconds only when the moment has any, then `Z` for UTC and `+hh:mm` or `-hh:mm` otherwise. RFC 3339 has the years 0000 to 9999, so a moment whose date at the offset is in another year, or cannot be worked out, is written in UTC: every moment the records can hold is written as text that reads back. It is the one place a moment is written as text; `Timestamp`'s `Display` is the same at UTC.

The offset is the one of the slice (DEC-12), the offset `--utc-offset` gives:

- `Slice`'s text writes `since` and `until` at it, and `PeriodError` holds it and writes its two moments at it.
- The window methods write the moment of `split` at it in their headings and notes (DEC-30 wrote it in UTC).
- `infra::time::format` takes the offset. Each public function of `infra::view` takes it from the slice of its report and hands it down to every function that writes a moment, for the text and for the JSON: the points, baselines, signals, episodes and events of a chart, the spans of the groups of a comparison, the moment and the two spans of a before/after reading, and a figure of a finding that is a moment. A p chart reads its periods at the same offset.

With no offset the slice is at UTC and every text is as it was. Under an offset the moments of the JSON end in the offset where they ended in `Z`.
