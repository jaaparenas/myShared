---
description: Diagnose and fix a failing command with minimal changes, e.g. /fix cargo test -p myshared-core --test room_files
agent: debugger
subagent: true
---

The following command fails:

$ARGUMENTS

(If empty, run the full verification script and fix the first failure.)

Follow your procedure: reproduce, find the root cause, apply the minimal
fix, re-run the command and the full verification, then report.
