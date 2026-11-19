# The Connector computes the next occurrence of a Linked Task that repeats

Amends ADR 0046.

## Context

- A task at a Connector can repeat. A Task has no such notion: it is done or not, with at most one due day.
- Task managers differ on completion. Todoist and Vikunja keep the same task, move its due day and never mark it
  done. Things and Notion mark the task done and create a new task with a new id. Some CalDAV clients keep one
  master task with a record for each occurrence.
- They differ on the rule. Todoist gives text only ("every day"). CalDAV, TickTick, Microsoft To Do and EventKit
  give a structured rule. Vikunja and Taskwarrior give an interval. Google Tasks, Things, Notion and Asana give
  nothing.
- They differ on a late completion. Some skip the missed occurrences, some do not, and some count from the day of
  completion.
- Checked on a Todoist account on 2026-11-18: completing a task that repeats leaves it not done and moves its due
  day by one occurrence. Setting its due day from a plain date removes the rule.
- Some Connectors report the changes since a point. Others only list everything, so a task that is gone can be
  deleted or completed.

## Decision

A Linked Task can repeat. It carries the rule as text, as the Connector gives it, and the client shows that text. A
Task that is not linked cannot repeat.

The Connector computes the next occurrence. The assistant computes none. To complete a Linked Task that repeats, the
assistant sends the completion and stores what the Extension returns: the task as it now is, and the next task when
the Connector created one. The returned task can be not done with a later due day.

The contract for Tasks (ADR 0046) changes in three places:

- The write that completes a task returns the task and, when there is one, the next task.
- The read names each removed task with a reason: deleted, completed or unknown. A Task removed for an unknown
  reason is neither marked done nor deleted before the Extension has asked for that one task. The read can also
  answer that its point is no longer valid, and the Sync then reads everything.
- Moving the due day of one occurrence and changing the rule are two writes. The assistant sends neither for a
  Linked Task that repeats, at first.

An Extension states what its Connector can do: report the changes since a point, give the reason for a removed
task, and list the tasks completed since a day.

The recurrence in the contract has the rule text, an optional structured rule and an optional mark that the repeat
counts from the day of completion. The assistant stores and shows the text only.

## Why

- The Connector already computes the next occurrence, and the user's other devices follow it. A second computation
  on this machine could give another day.
- The rule text is the one form every Connector that exposes a rule can give.
- A completion that returns the task covers all three behaviours with one call. The caller never assumes the task
  is now done.
- A reason on each removed task keeps a Connector that only lists everything from deleting the user's completed
  tasks.
- The optional structured rule lets a later local repeat use the same contract.

## Considered options

- **The assistant computes the next occurrence from a structured rule.** Rejected for now. Todoist gives no
  structured rule, and four task managers give no rule.
- **A mark "repeats" with no text.** Rejected. The user could not see when the task comes back.
- **Mark a repeating Linked Task done locally until the next Sync.** Rejected. The Task would flip back to not done
  with no visible cause.
- **Local Tasks repeat too.** Left out. It needs a rule the user can enter and a computation on this machine.

## Consequences

- A Task in the contract with the client says whether it repeats and gives the rule text.
- After the user ticks a repeating Linked Task, the client shows the returned Task: not done, with its new due day.
- Where the Connector creates a new task for the next occurrence, that task is a new Linked Task and goes last in
  the Rank. The Rank of the completed one is not carried over.
- The user changes the rule and moves an occurrence at the Connector, not in the assistant.
- On a Connector that exposes no rule, a repeating task looks like any other task.
- Completing a Linked Task that repeats does not complete its Subtasks, here or at the Connector.
- A Connector with no key for a repeated write completes a repeating task twice when a write is sent twice (seen on
  Vikunja). The write must then also carry the due day that is completed. This is not built.
- Open this again when a local Task must repeat.
