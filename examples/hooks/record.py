#!/usr/bin/env python3
"""Append runchart records (JSON Lines, version 1) from the hooks of an agent runtime.

An example to copy and change, not a finished tool. The agent runtime calls it
as a hook with one JSON object on standard input; it appends trials and
judgements to the file named by RUNCHART_RECORDS (default
`runchart-records.jsonl` in the hook's `cwd`, else in the current directory).
It never blocks the agent: it prints nothing, exits 0 whatever happens, and
appends what went wrong (time, event, the error; never the input) to
`<records file>.errors`. Python 3, standard library only.

Registering it, shown as an example (the shape of the settings differs between
runtimes): the same command for each event below.

    {"hooks": {
      "PostToolUse":        [{"hooks": [{"type": "command", "command": "python3 /path/to/runchart/examples/hooks/record.py"}]}],
      "PostToolUseFailure": [{"hooks": [{"type": "command", "command": "python3 /path/to/runchart/examples/hooks/record.py"}]}],
      "SubagentStop":       [{"hooks": [{"type": "command", "command": "python3 /path/to/runchart/examples/hooks/record.py"}]}],
      "UserPromptSubmit":   [{"hooks": [{"type": "command", "command": "python3 /path/to/runchart/examples/hooks/record.py"}]}],
      "Interrupt":          [{"hooks": [{"type": "command", "command": "python3 /path/to/runchart/examples/hooks/record.py"}]}]
    }}

What each event writes (`hook_event_name`); any other event, `Stop` included,
writes nothing:

    event               record                      from the hook input
    PostToolUse         trial, cell "tool"          id, unit <- tool_use_id; duration <- duration_ms / 1000
                        judgement "tool-ok" good    unit <- tool_use_id
    PostToolUseFailure  the same trial              as above
                        judgement "tool-ok" bad     reason <- "interrupted" if is_interrupt, else a label of error
    SubagentStop        trial, cell <- agent_type   unit <- agent_id (a fresh UUID when missing);
                                                    id <- the unit, "@", the time to the microsecond;
                                                    cell "agent" when agent_type is missing
                        judgement "review"          of that trial, when last_assistant_message holds a line
                                                    "verdict: pass" (good) or "verdict: reject" (bad, reason "reject")
    UserPromptSubmit    trial, cell "prompt"        id, unit <- prompt_id
    Interrupt           judgement "uninterrupted"   unit <- prompt_id, bad, reason <- a label of reason
                                                    ("interrupted" when missing)

Every trial: run <- session_id; at <- now (UTC); conditions tool <- tool_name
(an MCP tool `mcp__server__tool` as `mcp:server`), session <- session_id,
prompt <- prompt_id, agent <- agent_id, agent_type <- agent_type. A field that
is missing or empty leaves its condition out and nothing else; a record whose
id or unit would be empty is not written. Texts are stripped of control
characters and white space at the ends and cut to 120 characters. A judgement
counts only for a unit that has a trial: the interrupted prompt is counted
through its `prompt` trial, so register UserPromptSubmit too.

What it does not record: the content of prompts, of tool input and of tool
output; the stage of a workflow; the attempt number; the cost. The cost is
joined later from a usage export by the run key (`--usage` with `--prices`, or
`--costs`).

The ids follow the rules of the records form (the module doc of the records
reader states them): a trial id is unique over all the files given to one
command. A trial written twice (a hook registered twice, an event delivered
again) is ignored with a notice; another trial under a used id is not read,
and runchart exits with 3 to say that some lines were not read. The ids here
are the runtime's own ids of the call and the prompt, not a counter that
starts again.

A sub-agent is one unit of work with a trial for each time it stops. It stops
once when its task ends, and once more after every further message sent to
it; the runtime gives the agent an id and the stop none. So the unit is the
agent's id, and the id of the trial is that id with the time of the stop. One
trial under the agent's id alone was written again at every later stop, and
each of those lines was another trial under a used id: not read, with exit 3
on every command. A unit with several trials is counted once: a rate takes
the one judgement of the unit that stands by the rule of its metric, and the
conditions and the period of the unit are those of its latest trial. A stop
delivered twice, or a hook registered twice, is for a sub-agent a second
trial of the unit and is not ignored: a rate does not change, and a count of
the trials or of the judgements of the unit does.

Seeing the records:

    runchart report runchart-records.jsonl
    runchart report --by tool --cell tool runchart-records.jsonl
    runchart report --where tool=Bash runchart-records.jsonl
    runchart analyse --method by-reason --metric tool-ok runchart-records.jsonl
    runchart report --by @day --utc-offset +09:00 runchart-records.jsonl

The field names of the hook input differ between runtimes and versions; every
name above is an assumption to check. Run it once with RUNCHART_HOOK_DUMP=1:
the KEYS (not the values) of each event's input are appended to
`<records file>.keys`, one line an event. Then adjust the table and the code.
"""

import json
import math
import os
import re
import sys
import unicodedata
import uuid
from datetime import datetime, timezone

DEFAULT_FILE = "runchart-records.jsonl"
VERDICT_LINE = re.compile(r"^[ \t]*verdict:[ \t]*(pass|reject)\b", re.IGNORECASE | re.MULTILINE)


def now():
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def stamp():
    """The time to the microsecond, as a part of an id: two stops of one agent are not expected to share it."""
    return datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S.%fZ")


def clean(value, limit=120):
    """A text fit for a checked field: no control characters, no white space at the ends."""
    if isinstance(value, bool) or not isinstance(value, (str, int, float)):
        return ""
    text = "".join(ch for ch in str(value) if unicodedata.category(ch) != "Cc").strip()
    return text[:limit].strip()


def label(text, default):
    """A short reason: the first words of a text, in [a-z0-9-], at most 40 characters."""
    head = re.split(r"[:\n]", text[:400].lower(), maxsplit=1)[0] if isinstance(text, str) else ""
    words = re.findall(r"[a-z0-9]+", head)[:4]
    return "-".join(words)[:40].strip("-") or default


def tool_label(name):
    parts = clean(name).split("__")
    if len(parts) >= 3 and parts[0] == "mcp" and parts[1]:
        return "mcp:" + parts[1]
    return clean(name)


def records_path(hook):
    named = os.environ.get("RUNCHART_RECORDS", "")
    if named:
        return named
    cwd = hook.get("cwd") if isinstance(hook, dict) else None
    if isinstance(cwd, str) and cwd:
        return os.path.join(cwd, DEFAULT_FILE)
    return DEFAULT_FILE


def append(path, lines):
    with open(path, "a", encoding="utf-8") as out:
        for line in lines:
            out.write(line + "\n")


def trial(hook, ident, cell, unit=None):
    record = {"v": 1, "kind": "trial", "id": ident, "unit": unit or ident, "cell": cell, "at": now()}
    run = clean(hook.get("session_id"))
    if run:
        record["run"] = run
    conditions = {
        "tool": tool_label(hook.get("tool_name")),
        "session": run,
        "prompt": clean(hook.get("prompt_id")),
        "agent": clean(hook.get("agent_id")),
        "agent_type": clean(hook.get("agent_type")),
    }
    conditions = {key: value for key, value in conditions.items() if value}
    if conditions:
        record["conditions"] = conditions
    millis = hook.get("duration_ms")
    if isinstance(millis, (int, float)) and not isinstance(millis, bool):
        if math.isfinite(millis) and millis >= 0:
            record["duration"] = millis / 1000
    return record


def judgement(lens, subject, ident, reason=None):
    record = {"v": 1, "kind": "judgement", "lens": lens, subject: ident}
    record["verdict"] = "good" if reason is None else "bad"
    if reason is not None:
        record["reason"] = reason
    record["at"] = now()
    return record


def records_of(hook):
    event = hook.get("hook_event_name")
    if event in ("PostToolUse", "PostToolUseFailure"):
        ident = clean(hook.get("tool_use_id"))
        if not ident:
            return []
        if event == "PostToolUse":
            reason = None
        elif hook.get("is_interrupt") is True:
            reason = "interrupted"
        else:
            reason = label(hook.get("error"), "error")
        return [trial(hook, ident, "tool"), judgement("tool-ok", "unit", ident, reason)]
    if event == "SubagentStop":
        # A sub-agent stops again after each further message to it, and the
        # runtime names no stop: the agent is the unit, and each stop is a
        # trial of it under an id of its own, made from the agent and the time.
        agent = clean(hook.get("agent_id")) or str(uuid.uuid4())
        ident = agent + "@" + stamp()
        found = [trial(hook, ident, clean(hook.get("agent_type")) or "agent", unit=agent)]
        message = hook.get("last_assistant_message")
        verdict = VERDICT_LINE.search(message) if isinstance(message, str) else None
        if verdict:
            reason = None if verdict.group(1).lower() == "pass" else "reject"
            found.append(judgement("review", "trial", ident, reason))
        return found
    if event == "UserPromptSubmit":
        ident = clean(hook.get("prompt_id"))
        return [trial(hook, ident, "prompt")] if ident else []
    if event == "Interrupt":
        ident = clean(hook.get("prompt_id"))
        reason = label(hook.get("reason"), "interrupted")
        return [judgement("uninterrupted", "unit", ident, reason)] if ident else []
    return []


def main():
    hook = None
    try:
        hook = json.loads(sys.stdin.read())
        if not isinstance(hook, dict):
            raise TypeError("the hook input is not a JSON object")
        path = records_path(hook)
        if os.environ.get("RUNCHART_HOOK_DUMP") == "1":
            keys = {"event": clean(hook.get("hook_event_name")) or "-", "keys": sorted(hook)}
            append(path + ".keys", [json.dumps(keys, ensure_ascii=False)])
        lines = [json.dumps(r, ensure_ascii=False, separators=(",", ":")) for r in records_of(hook)]
        if lines:
            append(path, lines)
    except Exception as error:  # never block the agent
        try:
            event = clean(hook.get("hook_event_name")) if isinstance(hook, dict) else ""
            line = "\t".join([now(), event or "-", type(error).__name__ + ": " + clean(str(error), 200)])
            append(records_path(hook) + ".errors", [line])
        except Exception:
            pass


if __name__ == "__main__":
    main()
    sys.exit(0)
