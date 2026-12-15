---
id: "01a27a1f-b20b-72ac-a167-8a24fb5dd92f"
key: "DEC-35"
rejected: ["Writing only the first stop of an agent: the hook keeps no state between calls, and finding out whether an agent was written already means reading the whole records file on every event", "Writing only the last stop: a hook cannot know that a stop is the last", "A counter of the stops as the end of the id: it needs the same state as the first", "A hash of the last message as the end of the id: it puts something made from the content of a message into the records, and two stops with the same message would share an id", "Giving each stop a unit of its own: one piece of work would be counted as many, and a rate over sub-agents would count the messages sent to them"]
serves: ["REQ-33"]
title: "The example hook: a sub-agent is the unit, and each stop is a trial whose id is the agent's id with the time of the stop"
---
On the event of a sub-agent that stopped, `records_of` takes the agent's id (a fresh UUID when it is missing) as the unit and writes a trial whose id is `<unit>@<time>`, the time in UTC to the microsecond (`stamp`). `trial` takes the unit apart from the id for this; for the other events the two stay equal. The judgement of the lens `review` names the trial by this id.

A unit with several trials is what the records form has for work that was run again: a rate counts the unit once, and its conditions and period are those of its latest trial. The header of the hook states this, and why the agent's id alone was not an id of the trial.

An event delivered twice now gives two trials of the unit and not a line that is ignored as the same trial again; the unit is still counted once.
