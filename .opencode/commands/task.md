---
description: Implement a specific task by id, e.g. /task T32
agent: builder
---

Implement task **$1** of the myshared v2 plan.

1. Find the block `### $1 — ...` in `docs/TASKS.md`. If it does not exist,
   list the valid task ids and stop.
2. Check its **Depends on** tasks are ticked in `docs/PROGRESS.md`. If not,
   STOP and tell the user which tasks must be done first (do not do them
   unless the user confirms).
3. Execute the task exactly as described, following "How to execute a task"
   at the top of `docs/TASKS.md`, every step.
4. Finish with the report format from `AGENTS.md` §7.
