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
      "SubagentStart":      [{"hooks": [{"type": "command", "command": "python3 /path/to/runchart/examples/hooks/record.py"}]}],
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
                        judgement "tool-ok" bad     reason <- "interrupted" if is_interrupt, else the kind
                                                    of the failure (the list below)
    SubagentStart       no record                   the time of the start is noted for agent_id in
                                                    `<records file>.starts`
    SubagentStop        trial, cell <- agent_type   unit <- agent_id (a fresh UUID when missing);
                                                    id <- the unit, "@", the time to the microsecond;
                                                    cell "agent" when agent_type is missing;
                                                    duration <- duration_ms / 1000 when the stop has
                                                    one, else the time since the start noted
                        judgement "review"          of that trial, when last_assistant_message holds a line
                                                    "verdict: pass" (good) or "verdict: reject" (bad, reason "reject")
    UserPromptSubmit    trial, cell "prompt"        id, unit <- prompt_id
    Interrupt           judgement "uninterrupted"   unit <- prompt_id, bad, reason "interrupted"

Every trial: run <- session_id; at <- now (UTC); conditions tool <- tool_name
(an MCP tool `mcp__server__tool` as `mcp:server`), session <- session_id,
prompt <- prompt_id, agent <- agent_id, agent_type <- agent_type. A field that
is missing or empty leaves its condition out and nothing else; a record whose
id or unit would be empty is not written. Texts are stripped of control
characters and white space at the ends and cut to 120 characters. A judgement
counts only for a unit that has a trial: the interrupted prompt is counted
through its `prompt` trial, so register UserPromptSubmit too.

The reason of a bad judgement is one of a fixed list, never a part of a text
of the runtime. For a tool call that failed (`tool-ok`) it is `interrupted`,
or the kind of the failure, the first of these whose words the first line of
the error holds, in this order:

    timeout        timed out, time out, timeout, deadline
    rate-limit     rate limit, too many requests, quota
    network        connection, socket, network, dns, unreachable, too many redirects, and the
                   codes ECONN…, ENOTFOUND, ETIMEDOUT
    denied         denied, not permitted, not allowed, forbidden, unauthorized, blocked,
                   rejected, not owned
    too-large      too large, too long, exceeds, exceeded, maximum
    not-found      not found, no such, does not exist, not installed, cannot find
    invalid-input  invalid, validation, deserialize, malformed, missing, unexpected, expected
    exit-code      exit code, exit status, exited with code, non-zero
    error          none of the above

Each is a whole word of the line, in any case (`rate limit` also as `rate
limited`, and the codes of `network` also inside a longer word); `KINDS` in
the code is the list itself.

For a sub-agent (`review`) it is `reject`, and for a prompt (`uninterrupted`)
`interrupted`. The error text decides the kind and is not written: it often
begins with a path or a name of the machine it ran on, and a label made of
its words would carry that wherever a report of the records goes. Two errors
of one kind are one row of `by-reason`; the tool is a condition of the trial,
so `--param 'keys=["tool"]'` tells them apart by tool. The words of the list
are a start: change `KINDS` to the failures your tools have, and keep each
reason a word you chose.

What it does not record: the content of prompts, of tool input and of tool
output, and the text of the error of a tool call; the stage of a workflow;
the attempt number; the cost. The cost is joined later from a usage export
by the run key (`--usage` with `--prices`, or `--costs`).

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
the trials or of the judgements of the unit does. So does its duration: the
second trial has none, the start being used up by the first, and the unit is
then left out of `duration`; two deliveries at the same moment can both read
the start, and the unit then counts its duration twice.

How long a sub-agent ran. A tool call comes with its duration; the stop of a
sub-agent, in the runtime this example was tried with, does not. So the hook
notes the time of each SubagentStart beside the records, in
`<records file>.starts` (a line holds the agent's id and a time, nothing
else), and
the trial of the stop carries the seconds since the start of that agent,
when the start is the last thing noted of it. The stop is noted too, so a
stop that follows a stop with no start between them has no duration: the
hook cannot know when the further message reached the agent, and the time
since the last stop would count the wait. Whether the runtime sends a start
again when an agent is sent a further message is an assumption to check; if
it does not, only the first stop of an agent has a duration. runchart reads
the value of a unit over all of its trials and leaves a unit out of a value
when one of them lacks it, so `duration` then counts the agents that stopped
once. Where the stop carries no `duration_ms`, as in the runtime this was
tried with, a sub-agent has a duration only when SubagentStart is registered
too. The side file grows by one short line for each start and one for each
stop that follows a start; delete it when no agent is running.

What a stop says of the outcome: nothing. In the runtime this was tried with
the stop names no error and no result, and the last message is missing from
many stops that ended in the ordinary way, so its absence is not read as a
failure. The one verdict the hook writes for a sub-agent is the one the
agent states itself, on a line `verdict: pass` or `verdict: reject` of its
last message: a judgement of the lens `review`. It means that the agent said
so, in that form; an agent whose last message holds no such line has no
judgement, and no rate counts it. The cell of the sub-agents is then read by
`duration` and by the count of the trials (`--where-value '@trials>=2'`
selects the agents that stopped more than once: a further message, or a stop
delivered twice).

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
import time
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


# The kinds of a failed tool call, in the order they are tried: the reason of
# a bad judgement of `tool-ok` is the first whose words the first line of the
# error holds, or OTHER. A kind is a fixed word: nothing of the error text is
# written, so no path, host or name of the machine reaches the records.
KINDS = (
    ("timeout", r"\btimed?[ -]?out\b|\bdeadline\b"),
    ("rate-limit", r"\brate[ -]?limit|\btoo many requests\b|\bquota\b"),
    (
        "network",
        r"econn|enotfound|etimedout|\bsocket\b|\bconnection\b|\bnetwork\b|\bdns\b|\btoo many redirects\b|\bunreachable\b",
    ),
    (
        "denied",
        r"\bdenied\b|\bnot permitted\b|\bnot allowed\b|\bforbidden\b|\bunauthori[sz]ed\b|\bblocked\b|\brejected\b|\bnot owned\b",
    ),
    ("too-large", r"\btoo large\b|\btoo long\b|\bexceed(?:s|ed)\b|\bmaximum\b"),
    ("not-found", r"\bnot found\b|\bno such\b|\bdoes not exist\b|\bnot installed\b|\bcannot find\b"),
    (
        "invalid-input",
        r"\binvalid\b|\bvalidation\b|\bdeserialize\b|\bmalformed\b|\bmissing\b|\bunexpected\b|\bexpected\b",
    ),
    ("exit-code", r"\bexit(?:ed)?(?: with)? (?:code|status)\b|\bnon-zero\b"),
)
KINDS = tuple((kind, re.compile(words)) for kind, words in KINDS)
OTHER = "error"


def kind_of(text):
    """The kind of a failure, one of KINDS or OTHER, from the first line of its error text.

    Only the first line is read: the rest of an error is often the output of
    the tool, which holds words of any kind. The text decides the kind and no
    part of it is returned.
    """
    if not isinstance(text, str):
        return OTHER
    head = text.strip().split("\n", 1)[0][:400].lower()
    for kind, words in KINDS:
        if words.search(head):
            return kind
    return OTHER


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


def note(path, agent, what):
    """Appends the time of a start or a stop of an agent to the side file of the starts."""
    line = json.dumps({"agent": agent, what: time.time()}, ensure_ascii=False, separators=(",", ":"))
    append(path + ".starts", [line])


def since_start(path, agent):
    """Seconds since the start of the agent, when a start is the last thing noted of it; else None.

    A stop is noted after each stop of an agent whose start was noted, so the
    start of one run is never read for the stop of the next.
    """
    last = None
    try:
        with open(path + ".starts", encoding="utf-8") as lines:
            for line in lines:
                try:
                    row = json.loads(line)
                except ValueError:
                    continue
                if isinstance(row, dict) and row.get("agent") == agent:
                    last = row
    except (OSError, ValueError):
        # No side file, or one that cannot be read (bytes that are no text).
        return None
    start = last.get("start") if last else None
    if isinstance(start, bool) or not isinstance(start, (int, float)):
        return None
    note(path, agent, "stop")
    elapsed = time.time() - start
    return elapsed if math.isfinite(elapsed) and elapsed >= 0 else None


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


def records_of(hook, path):
    event = hook.get("hook_event_name")
    if event == "SubagentStart":
        agent = clean(hook.get("agent_id"))
        if agent:
            note(path, agent, "start")
        return []
    if event in ("PostToolUse", "PostToolUseFailure"):
        ident = clean(hook.get("tool_use_id"))
        if not ident:
            return []
        if event == "PostToolUse":
            reason = None
        elif hook.get("is_interrupt") is True:
            reason = "interrupted"
        else:
            reason = kind_of(hook.get("error"))
        return [trial(hook, ident, "tool"), judgement("tool-ok", "unit", ident, reason)]
    if event == "SubagentStop":
        # A sub-agent stops again after each further message to it, and the
        # runtime names no stop: the agent is the unit, and each stop is a
        # trial of it under an id of its own, made from the agent and the time.
        known = clean(hook.get("agent_id"))
        agent = known or str(uuid.uuid4())
        ident = agent + "@" + stamp()
        record = trial(hook, ident, clean(hook.get("agent_type")) or "agent", unit=agent)
        # The stop carries no duration in the runtime this was tried with:
        # the time since the start noted for the agent stands in for it.
        # The side file is a help: whatever goes wrong with it, the trial
        # of the stop is written, without a duration.
        try:
            elapsed = since_start(path, known) if known else None
        except Exception:
            elapsed = None
        if elapsed is not None and "duration" not in record:
            record["duration"] = round(elapsed, 3)
        found = [record]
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
        # The reason the runtime gives is a text of its own; none of it is kept.
        return [judgement("uninterrupted", "unit", ident, "interrupted")] if ident else []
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
        lines = [json.dumps(r, ensure_ascii=False, separators=(",", ":")) for r in records_of(hook, path)]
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
