---
id: "01a27a1f-b20b-72ac-a167-8a23d39da73f"
key: "REQ-33"
grounds: ["F-33"]
title: "Every line the example hook writes is read, also when a sub-agent stops more than once"
---
- The records the example hook writes for a sub-agent that stops several times are read whole: no line is unread and the exit code is 0.
- Such an agent is counted as one unit of work, not as one unit a stop.
- The header of the hook says what the unit and the trial of a sub-agent are.
