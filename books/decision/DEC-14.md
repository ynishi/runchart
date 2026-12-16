---
id: "01a26e10-2670-734b-9b04-ece615f15b84"
key: "DEC-14"
rejected: ["A subcommand of runchart that is the hook: the field names of a hook input differ between runtimes and versions, and an example is easier to change than a release", "A crate of its own: nothing here needs to be compiled", "Recording the content of prompts and tool calls: records are shared more widely than a session log", "Reading the records file back to avoid a repeated id: the reader reports a repeated trial and reads the rest"]
serves: ["REQ-14"]
title: "One Python file under examples/hooks, with sample inputs, read back by a test of the command"
---
`examples/hooks/record.py` reads one JSON object on standard input and dispatches on `hook_event_name`. A tool call that ended gives a trial of the cell `tool` and a judgement of the lens `tool-ok`, bad with a short label of the error as its reason; a sub-agent that ended gives a trial of the cell named by its type and, when its last message holds a line `verdict: pass` or `verdict: reject`, a judgement of the lens `review` on that trial; a prompt gives a trial of the cell `prompt`; an interrupt gives a bad judgement of the lens `uninterrupted` on the prompt. The session id is the run key, so costs can be joined later; the tool, the session, the prompt, the agent and its type are conditions. The ids are the runtime's own ids, by the rules of an id of the records form. (DEC-35 then makes the sub-agent the unit and gives each of its stops a trial id of its own: an agent stops more than once, and the runtime names the agent and not the stop. DEC-45 adds the duration of a sub-agent, from a start the hook notes. DEC-46 makes the reason of a bad judgement a word of a fixed list in place of a label made from the error text.)

The file is named by `RUNCHART_RECORDS`. Every exception is caught and written as one line to `<file>.errors`; with `RUNCHART_HOOK_DUMP=1` the keys of each event's input, not the values, are written to `<file>.keys`, so that the field names assumed in the header can be checked.

`examples/hooks/samples/` holds invented inputs. `crates/runchart/tests/hook_example.rs` feeds them to the script and runs `runchart report` on what it wrote; it is skipped with a note when `python3` is not found.
