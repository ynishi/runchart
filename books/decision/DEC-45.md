---
id: "01a27c6b-1cb4-736c-a44f-302d065df8e7"
key: "DEC-45"
rejected: ["A bad verdict for a stop with no last message: the message is missing from many stops that ended in the ordinary way, so the rate would count ordinary work as failed", "A duration read from the transcript of the agent: the hook would open the content of the work, which it says it never records, and the form of that file is the runtime's own", "The time since the last stop as the duration of a later stop: it counts the wait until the further message was sent, which is not the work of the agent", "The start written as a record of its own (a trial of the start): one unit would have a trial that is not a piece of work, and every count of trials would be off by it", "The starts kept in memory: the runtime starts the hook anew for every event, so nothing is held between two calls"]
serves: ["REQ-43"]
title: "The example hook notes the start of a sub-agent beside the records and gives the stop that follows it a duration; it makes no verdict from the stop"
---
`examples/hooks/record.py` takes the event `SubagentStart`. It writes no record for it; `note` appends one line to `<records file>.starts` with the id of the agent and the time (`{"agent": …, "start": <seconds>}`).

On the stop of an agent whose id is known, `since_start` reads that file for the last line of the agent. When that line is a start, the trial of the stop carries the seconds from it to now as `duration`, to the millisecond, and a line of the stop is appended (`{"agent": …, "stop": <seconds>}`). When the last line is a stop, or there is none, the trial has no duration: a stop that follows a stop came after a further message to the agent, and the hook cannot know when that message reached it. A `duration_ms` on the stop itself, should a runtime give one, is taken first, as for a tool call. A runtime that sends a start again for each further message gives every stop a duration by the same rule.

The side file holds ids and times and nothing of the work. It grows by one short line for each start and one for each stop that follows a start, and is the reader's to delete. Whatever goes wrong with it (a file that cannot be read or written), the trial of the stop is written, without a duration.

No verdict is made from the stop. The judgement of the lens `review`, from a line the agent writes itself (DEC-14), stays the only one for a sub-agent, and the doc of the hook says that it means the agent said so in that form, that an agent without the line has no judgement, and that the stop names no error and no result in the runtime the example was tried with.

runchart reads the value of a unit over all of its trials and leaves the unit out of a value when one of them lacks it. So where only the first stop of an agent has a duration, `duration` counts the agents that stopped once; the doc says so.

The sample `subagent-start.json` is the invented input of the new event.
