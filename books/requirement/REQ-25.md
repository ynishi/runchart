---
id: "01a27421-3522-73c6-a3c5-6087cdbe0970"
key: "REQ-25"
grounds: ["F-25"]
title: "The views and the use cases are one file a command, with what they share apart, and nothing a user sees changes"
---
- `infra::view` and `app::usecase` are each a directory with one file a command and one file for what the commands share.
- The tests and their fixtures are in one place for each.
- No behaviour changes: the output of every command, the public paths of both modules and the tests are as they were.
