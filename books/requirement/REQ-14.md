---
id: "01a26e10-2670-734b-9b04-ece5a575b81c"
key: "REQ-14"
grounds: ["F-14"]
title: "A small example that writes records while an agent works"
---
- The repository holds one small script, with no dependency beyond its language's standard library, that an agent runtime can call as a hook and that appends records of version 1.
- It never blocks the agent: it exits 0 whatever happens and writes what went wrong to a side file, never the input.
- It records no content of a prompt or of a tool's input and output.
- Its header says how to register it, which field of the hook input becomes which field of a record, what it does not record, and how to check the field names against a real input.
- A test reads what it writes with the command.
- It names no product and no private path.
